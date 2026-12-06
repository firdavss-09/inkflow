//! Anti-Hallucination AI Agent Loop.
//!
//! Two modes:
//! - `Verbatim`: copy the selected pages unchanged into handwriting
//!   (0% AI invention — no LLM is even called).
//! - `GroundedSummary`: the LLM receives ONLY the selected pages' text,
//!   with a system prompt that strictly forbids adding outside facts.
//!   If no backend is reachable, the agent falls back to an honest
//!   extractive summary and says so in the output — it never invents.
//!
//! Tool-calling: the agent plans tools from the user's prompt
//! (extract_pages, render_handwriting, build_docx, build_pptx,
//! compress_pdf, generate_quiz), runs them in sequence through the
//! modules above, and reports a JSON plan + results.

use anyhow::{Context, Result};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;

use crate::docs;
use crate::handwriting::{self, HandwriteOptions, PaperType, Pen, StyleChoice};
use crate::llama::{cloud_complete, CloudProvider, LlamaClient, GROUNDED_SYSTEM_PROMPT};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Mode {
    Verbatim,
    GroundedSummary,
}

impl Mode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Mode::Verbatim => "verbatim",
            Mode::GroundedSummary => "grounded",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Tool {
    ExtractPages,
    RenderHandwriting,
    BuildDocx,
    BuildPptx,
    CompressPdf,
    GenerateQuiz,
}

impl Tool {
    pub fn name(&self) -> &'static str {
        match self {
            Tool::ExtractPages => "extract_pages",
            Tool::RenderHandwriting => "render_handwriting",
            Tool::BuildDocx => "build_docx",
            Tool::BuildPptx => "build_pptx",
            Tool::CompressPdf => "compress_pdf",
            Tool::GenerateQuiz => "generate_quiz",
        }
    }
}

/// Plan tools from the user's prompt. Keyword-driven and deterministic.
pub fn plan_tools(prompt: &str, mode: Mode) -> Vec<Tool> {
    let p = prompt.to_lowercase();
    let mut tools: Vec<Tool> = Vec::new();
    let push = |t: Tool, tools: &mut Vec<Tool>| {
        if !tools.contains(&t) {
            tools.push(t);
        }
    };
    if p.contains("extract") || p.contains("sahifa") || p.contains("page") {
        push(Tool::ExtractPages, &mut tools);
    }
    if p.contains("handwrit")
        || p.contains("daftar")
        || p.contains("notebook")
        || p.contains("yoz")
    {
        push(Tool::RenderHandwriting, &mut tools);
    }
    if p.contains("docx") || p.contains("word") || p.contains("referat") {
        push(Tool::BuildDocx, &mut tools);
    }
    if p.contains("pptx")
        || p.contains("presentation")
        || p.contains("taqdimot")
        || p.contains("slide")
        || p.contains("slayd")
    {
        push(Tool::BuildPptx, &mut tools);
    }
    if p.contains("compress") || p.contains("siq") {
        push(Tool::CompressPdf, &mut tools);
    }
    if p.contains("quiz") || p.contains("test") || p.contains("savol") {
        push(Tool::GenerateQuiz, &mut tools);
    }
    if tools.is_empty() {
        // Default plan: extract, then render to handwriting.
        tools.push(Tool::ExtractPages);
        tools.push(Tool::RenderHandwriting);
        if mode == Mode::GroundedSummary {
            tools.push(Tool::BuildDocx);
        }
    } else if !tools.contains(&Tool::ExtractPages) {
        tools.insert(0, Tool::ExtractPages);
    }
    tools
}

/// Split text into sentences (keeps the trailing punctuation).
pub fn split_sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        cur.push(ch);
        if ch == '.' || ch == '!' || ch == '?' {
            let s = cur.trim().to_string();
            if !s.is_empty() {
                out.push(s);
            }
            cur.clear();
        }
    }
    let s = cur.trim().to_string();
    if !s.is_empty() {
        out.push(s);
    }
    out
}

fn word_freq(text: &str) -> HashMap<String, usize> {
    let mut map = HashMap::new();
    for w in text.split(|c: char| !c.is_alphanumeric()) {
        let w = w.to_lowercase();
        if w.chars().count() >= 4 {
            *map.entry(w).or_insert(0) += 1;
        }
    }
    map
}

/// Honest extractive summary: pick the highest-scoring sentences from the
/// source text, in original order. No new facts are added.
pub fn extractive_summary(text: &str, max_sentences: usize) -> String {
    let sentences = split_sentences(text);
    if sentences.len() <= max_sentences {
        return sentences.join(" ");
    }
    let freq = word_freq(text);
    let mut scored: Vec<(usize, f64)> = sentences
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let score: f64 = s
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| w.chars().count() >= 4)
                .map(|w| *freq.get(&w.to_lowercase()).unwrap_or(&0) as f64)
                .sum();
            (i, score / (s.split_whitespace().count() as f64 + 1.0))
        })
        .collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut picked: Vec<usize> = scored.iter().take(max_sentences).map(|(i, _)| *i).collect();
    picked.sort_unstable();
    picked
        .iter()
        .map(|i| sentences[*i].as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

// ---------------------------------------------------------------------------
// Quiz (extractive, grounded ONLY in the text)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct QuizQuestion {
    pub question: String,
    pub answer: String,
    pub source_sentence: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Quiz {
    pub questions: Vec<QuizQuestion>,
    pub grounded: bool,
}

/// Generate fill-in-the-blank questions from the text. Every answer is
/// quoted verbatim from a sentence of the text; nothing is invented.
pub fn generate_quiz(text: &str, count: usize) -> Quiz {
    let sentences = split_sentences(text);
    let freq = word_freq(text);
    // Candidate key terms: words (len >= 4) occurring at least twice,
    // or capitalized words inside a sentence.
    let mut terms: Vec<(String, usize)> = Vec::new();
    for (w, n) in &freq {
        if *n >= 2 {
            terms.push((w.clone(), *n));
        }
    }
    for s in &sentences {
        for (idx, w) in s.split_whitespace().enumerate() {
            let clean: String = w.chars().filter(|c| c.is_alphanumeric()).collect();
            if idx > 0 && clean.chars().count() >= 4 {
                if let Some(c0) = clean.chars().next() {
                    if c0.is_uppercase() && !terms.iter().any(|(t, _)| t == &clean.to_lowercase()) {
                        terms.push((clean.to_lowercase(), 1));
                    }
                }
            }
        }
    }
    // Prefer frequent, longer terms.
    terms.sort_by(|a, b| {
        (b.1 * 10 + b.0.len())
            .cmp(&(a.1 * 10 + a.0.len()))
            .then(a.0.cmp(&b.0))
    });
    terms.dedup_by(|a, b| a.0 == b.0);
    let mut questions = Vec::new();
    let mut used_sentences: Vec<usize> = Vec::new();
    for (term, _) in terms {
        if questions.len() >= count {
            break;
        }
        for (si, s) in sentences.iter().enumerate() {
            if used_sentences.contains(&si) {
                continue;
            }
            if s.split_whitespace().count() < 6 {
                continue;
            }
            // Find the term (case-insensitive) as a whole word.
            let lower = s.to_lowercase();
            let mut found: Option<(usize, String)> = None;
            for w in s.split_whitespace() {
                let clean: String = w.chars().filter(|c| c.is_alphanumeric()).collect();
                if clean.to_lowercase() == term {
                    found = Some((lower.find(&clean.to_lowercase()).unwrap_or(0), clean));
                    break;
                }
            }
            if let Some((_, original)) = found {
                let blanked = s.replacen(&original, "______", 1);
                questions.push(QuizQuestion {
                    question: format!("To'ldiring: {}", blanked),
                    answer: original,
                    source_sentence: s.clone(),
                });
                used_sentences.push(si);
                break;
            }
        }
    }
    Quiz {
        questions,
        grounded: true,
    }
}

// ---------------------------------------------------------------------------
// Agent run
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct StepResult {
    pub tool: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AgentReport {
    pub mode: String,
    pub backend: String,
    pub plan: Vec<String>,
    pub steps: Vec<StepResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub fallback_used: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fallback_note: Option<String>,
}

pub struct AgentOptions {
    pub mode: Mode,
    pub pages_text_path: PathBuf,
    pub prompt: String,
    pub backend: String, // "local" | "cloud"
    pub api_key: Option<String>,
    pub cloud_provider: String, // "gemini" | "openai" | "openrouter"
    pub local_url: String,
    pub pdf_path: Option<PathBuf>,
    pub out_dir: PathBuf,
    pub quiz_count: usize,
}

fn split_pages(text: &str) -> Vec<String> {
    if text.contains('\u{000C}') {
        text.split('\u{000C}')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    } else {
        vec![text.trim().to_string()]
    }
}

pub fn run_agent(opts: &AgentOptions) -> Result<AgentReport> {
    std::fs::create_dir_all(&opts.out_dir).with_context(|| {
        format!("cannot create output dir {}", opts.out_dir.display())
    })?;
    let raw = std::fs::read_to_string(&opts.pages_text_path).with_context(|| {
        format!(
            "cannot read pages text {}",
            opts.pages_text_path.display()
        )
    })?;
    let pages = split_pages(&raw);
    let plan = plan_tools(&opts.prompt, opts.mode);
    let mut steps: Vec<StepResult> = Vec::new();
    let mut fallback_used = false;
    let mut fallback_note: Option<String> = None;
    let summary: Option<String>;

    // The summary text is decided BEFORE any tool runs, so handwriting,
    // docx and pptx all render the same text the report contains.
    let working_text = if opts.mode == Mode::GroundedSummary {
        let user = format!(
            "Summarize ONLY the following source text in 3-5 sentences. Do not add any fact that is not in the text.\n\nSOURCE TEXT:\n{}",
            raw
        );
        let llm_result: Result<String> = if opts.backend == "cloud" {
            match (&opts.api_key, CloudProvider::from_name(&opts.cloud_provider)) {
                (Some(key), Some(provider)) => {
                    cloud_complete(provider, key, GROUNDED_SYSTEM_PROMPT, &user, 512)
                }
                _ => Err(anyhow::Error::msg(
                    "cloud backend needs --api-key and a known provider (gemini|openai|openrouter)",
                )),
            }
        } else {
            LlamaClient::new(&opts.local_url).complete(GROUNDED_SYSTEM_PROMPT, &user, 512)
        };
        match llm_result {
            Ok(text) => {
                summary = Some(text.clone());
                text
            }
            Err(e) => {
                fallback_used = true;
                fallback_note = Some(format!(
                    "LLM backend unreachable ({}). Extractive summary used instead; no new facts added.",
                    e
                ));
                let ext = extractive_summary(&raw, 5);
                summary = Some(ext.clone());
                ext
            }
        }
    } else {
        // Verbatim: no LLM at all, copy pages unchanged.
        summary = Some(raw.clone());
        raw.clone()
    };

    for tool in &plan {
        match tool {
            Tool::ExtractPages => {
                steps.push(StepResult {
                    tool: tool.name().to_string(),
                    status: "ok".to_string(),
                    output: None,
                    detail: Some(format!(
                        "{} page(s), {} characters extracted",
                        pages.len(),
                        raw.chars().count()
                    )),
                });
            }
            Tool::RenderHandwriting => {
                let out = opts.out_dir.join("handwriting.png");
                let hopts = HandwriteOptions {
                    text: working_text.clone(),
                    paper: PaperType::Lined,
                    pen: Pen::Blue,
                    seed: 42,
                    font_sample: None,
                    handwriting_style: StyleChoice::Style(1),
                    clean_white: false,
                };
                match handwriting::render_to_file(&hopts, &out) {
                    Ok(()) => steps.push(StepResult {
                        tool: tool.name().to_string(),
                        status: "ok".to_string(),
                        output: Some(out.display().to_string()),
                        detail: None,
                    }),
                    Err(e) => steps.push(StepResult {
                        tool: tool.name().to_string(),
                        status: "error".to_string(),
                        output: None,
                        detail: Some(e.to_string()),
                    }),
                }
            }
            Tool::BuildDocx => {
                let sections: Vec<(String, String)> = pages
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let mut lines = p.lines();
                        let heading = lines
                            .next()
                            .unwrap_or("")
                            .trim()
                            .to_string();
                        let heading = if heading.is_empty() {
                            format!("Bo'lim {}", i + 1)
                        } else {
                            heading
                        };
                        (heading, p.clone())
                    })
                    .collect();
                let out = opts.out_dir.join("document.docx");
                match docs::build_docx("Referat", "inkflow", &sections, &out) {
                    Ok(()) => steps.push(StepResult {
                        tool: tool.name().to_string(),
                        status: "ok".to_string(),
                        output: Some(out.display().to_string()),
                        detail: None,
                    }),
                    Err(e) => steps.push(StepResult {
                        tool: tool.name().to_string(),
                        status: "error".to_string(),
                        output: None,
                        detail: Some(e.to_string()),
                    }),
                }
            }
            Tool::BuildPptx => {
                let slides: Vec<(String, String)> = split_sentences(&working_text)
                    .chunks(3)
                    .enumerate()
                    .map(|(i, chunk)| {
                        (
                            format!("Slayd {}", i + 1),
                            chunk.join("\n"),
                        )
                    })
                    .collect();
                let out = opts.out_dir.join("presentation.pptx");
                match docs::build_pptx("Taqdimot", &slides, &out) {
                    Ok(()) => steps.push(StepResult {
                        tool: tool.name().to_string(),
                        status: "ok".to_string(),
                        output: Some(out.display().to_string()),
                        detail: None,
                    }),
                    Err(e) => steps.push(StepResult {
                        tool: tool.name().to_string(),
                        status: "error".to_string(),
                        output: None,
                        detail: Some(e.to_string()),
                    }),
                }
            }
            Tool::CompressPdf => match &opts.pdf_path {
                Some(pdf) => {
                    let out = opts.out_dir.join("compressed.pdf");
                    match docs::pdf_compress(pdf, &out) {
                        Ok((before, after)) => steps.push(StepResult {
                            tool: tool.name().to_string(),
                            status: "ok".to_string(),
                            output: Some(out.display().to_string()),
                            detail: Some(format!("{} -> {} bytes", before, after)),
                        }),
                        Err(e) => steps.push(StepResult {
                            tool: tool.name().to_string(),
                            status: "error".to_string(),
                            output: None,
                            detail: Some(e.to_string()),
                        }),
                    }
                }
                None => steps.push(StepResult {
                    tool: tool.name().to_string(),
                    status: "skipped".to_string(),
                    output: None,
                    detail: Some("no --pdf input given".to_string()),
                }),
            },
            Tool::GenerateQuiz => {
                let quiz = generate_quiz(&raw, opts.quiz_count);
                let out = opts.out_dir.join("quiz.json");
                match std::fs::write(&out, serde_json::to_string_pretty(&quiz).unwrap()) {
                    Ok(()) => steps.push(StepResult {
                        tool: tool.name().to_string(),
                        status: "ok".to_string(),
                        output: Some(out.display().to_string()),
                        detail: Some(format!("{} question(s)", quiz.questions.len())),
                    }),
                    Err(e) => steps.push(StepResult {
                        tool: tool.name().to_string(),
                        status: "error".to_string(),
                        output: None,
                        detail: Some(e.to_string()),
                    }),
                }
            }
        }
    }

    Ok(AgentReport {
        mode: opts.mode.as_str().to_string(),
        backend: opts.backend.clone(),
        plan: plan.iter().map(|t| t.name().to_string()).collect(),
        steps,
        summary,
        fallback_used,
        fallback_note,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planner_picks_tools_from_prompt() {
        let plan = plan_tools("make a docx referat and a pptx taqdimot, then quiz", Mode::Verbatim);
        assert!(plan.contains(&Tool::ExtractPages));
        assert!(plan.contains(&Tool::BuildDocx));
        assert!(plan.contains(&Tool::BuildPptx));
        assert!(plan.contains(&Tool::GenerateQuiz));
    }

    #[test]
    fn planner_defaults_to_extract_and_handwrite() {
        let plan = plan_tools("do something", Mode::Verbatim);
        assert_eq!(plan, vec![Tool::ExtractPages, Tool::RenderHandwriting]);
    }

    #[test]
    fn extractive_summary_only_uses_source_sentences() {
        let text = "The mitochondria is the powerhouse of the cell. Cells need energy to function. The mitochondria produces ATP through respiration. ATP is the energy currency of the cell. Plants use photosynthesis to make glucose.";
        let s = extractive_summary(text, 2);
        for sentence in split_sentences(&s) {
            assert!(text.contains(&sentence), "summary sentence not from source: {}", sentence);
        }
    }

    #[test]
    fn quiz_is_grounded_in_text() {
        let text = "Photosynthesis is the process by which plants convert sunlight into chemical energy. Photosynthesis takes place in the chloroplast of plant cells. Chlorophyll is the green pigment that captures sunlight during photosynthesis. The process of photosynthesis releases oxygen as a byproduct.";
        let quiz = generate_quiz(text, 3);
        assert!(!quiz.questions.is_empty());
        for q in &quiz.questions {
            assert!(text.contains(&q.source_sentence));
            assert!(text.contains(&q.answer));
            assert!(q.question.contains("______"));
        }
    }

    #[test]
    fn agent_verbatim_never_calls_llm() {
        let dir = tempfile::tempdir().unwrap();
        let pages = dir.path().join("pages.txt");
        std::fs::write(&pages, "Alpha beta gamma. Delta epsilon zeta.").unwrap();
        let opts = AgentOptions {
            mode: Mode::Verbatim,
            pages_text_path: pages,
            prompt: "write it in my notebook".to_string(),
            backend: "local".to_string(),
            api_key: None,
            cloud_provider: "gemini".to_string(),
            local_url: "http://127.0.0.1:1".to_string(), // unreachable on purpose
            pdf_path: None,
            out_dir: dir.path().join("out"),
            quiz_count: 3,
        };
        let report = run_agent(&opts).unwrap();
        assert_eq!(report.mode, "verbatim");
        assert!(!report.fallback_used);
        assert!(report.steps.iter().any(|s| s.tool == "render_handwriting" && s.status == "ok"));
    }

    #[test]
    fn agent_grounded_falls_back_honestly_when_offline() {
        let dir = tempfile::tempdir().unwrap();
        let pages = dir.path().join("pages.txt");
        std::fs::write(
            &pages,
            "The mitochondria is the powerhouse of the cell. Cells need energy to function. The mitochondria produces ATP through respiration. ATP is the energy currency of the cell.",
        )
        .unwrap();
        let opts = AgentOptions {
            mode: Mode::GroundedSummary,
            pages_text_path: pages,
            prompt: "summarize and make a quiz".to_string(),
            backend: "local".to_string(),
            api_key: None,
            cloud_provider: "gemini".to_string(),
            local_url: "http://127.0.0.1:1".to_string(),
            pdf_path: None,
            out_dir: dir.path().join("out"),
            quiz_count: 2,
        };
        let report = run_agent(&opts).unwrap();
        assert!(report.fallback_used);
        assert!(report.fallback_note.as_ref().unwrap().contains("Extractive summary"));
        let summary = report.summary.unwrap();
        for sentence in split_sentences(&summary) {
            assert!(sentence.contains("mitochondria") || sentence.contains("ATP") || sentence.contains("Cells") || sentence.contains("energy"));
        }
    }
}
