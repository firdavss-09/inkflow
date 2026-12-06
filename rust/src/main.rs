//! inkflow — Rust core CLI.
//!
//! Subcommands (the Flutter app calls these over FFI / process bridge):
//!   hardware, handwrite, pdf-split, pdf-merge, pdf-compress,
//!   pdf-from-images, scan, docx, pptx, agent, quiz

mod agent;
mod docs;
mod handwriting;
mod hardware;
mod llama;

use anyhow::{anyhow, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "inkflow", version, about = "inkflow Rust core: student AI agent engine")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Detect device RAM/CPU and print the model tier + llama.cpp flags.
    Hardware {
        /// Print machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Render text as handwriting on notebook paper (PNG).
    Handwrite {
        /// Text to write.
        #[arg(long)]
        text: String,
        /// Output PNG path.
        #[arg(long)]
        out: PathBuf,
        /// Notebook paper: lined, grid (real 5x5 mm math grid), plain.
        #[arg(long, value_enum, default_value = "lined")]
        style: StyleArg,
        /// Handwriting style: 1-10 (Caveat, Kalam, Bad Script, Marck Script,
        /// Neucha, Pangolin, Patrick Hand, Handlee, Bellota, Shantell Sans)
        /// or "random".
        #[arg(long, default_value = "1")]
        font_style: String,
        /// Clean white page: no ruled lines, no desk effect — ink only,
        /// for printing on real notebook paper.
        #[arg(long)]
        clean_white: bool,
        /// Pen colour: blue, black.
        #[arg(long, value_enum, default_value = "blue")]
        pen: PenArg,
        /// RNG seed (same input + seed = same PNG).
        #[arg(long, default_value = "42")]
        seed: u64,
        /// Directory with personal handwriting samples (per-char PNGs or an alphabet sheet).
        #[arg(long)]
        font_sample: Option<PathBuf>,
        /// Characters in the alphabet sheet, in reading order.
        #[arg(long, default_value = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789")]
        sample_chars: String,
    },
    /// Split pages out of a PDF: --pages 14..18 | 14-18 | 14,15,18
    PdfSplit {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        pages: String,
        #[arg(long)]
        out: PathBuf,
    },
    /// Merge several PDFs into one.
    PdfMerge {
        /// Comma-separated input PDFs.
        #[arg(long, value_delimiter = ',')]
        inputs: Vec<PathBuf>,
        #[arg(long)]
        out: PathBuf,
    },
    /// Re-save a PDF with stream compression.
    PdfCompress {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// Build a multi-page PDF from images (one image per page).
    PdfFromImages {
        /// Comma-separated image paths.
        #[arg(long, value_delimiter = ',')]
        inputs: Vec<PathBuf>,
        #[arg(long)]
        out: PathBuf,
    },
    /// Smart scanner filter: deskew + clean black-and-white scan.
    Scan {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// Build an academic .docx referat (title page, TOC, footer page numbers).
    Docx {
        #[arg(long)]
        title: String,
        #[arg(long)]
        author: String,
        /// Sections as "Heading:body text;Heading:more text".
        #[arg(long)]
        sections: String,
        #[arg(long)]
        out: PathBuf,
    },
    /// Build a .pptx presentation (title slide + content slides).
    Pptx {
        #[arg(long)]
        title: String,
        /// Slides as "Title|body text;Title|body text".
        #[arg(long)]
        slides: String,
        #[arg(long)]
        out: PathBuf,
    },
    /// Anti-hallucination agent loop.
    Agent {
        /// verbatim (0% invention) or grounded (LLM only on selected pages).
        #[arg(long, value_enum)]
        mode: ModeArg,
        /// Text file with the selected pages' text.
        #[arg(long)]
        pages_text: PathBuf,
        /// User instruction; tool names in it select the tools to run.
        #[arg(long)]
        prompt: String,
        /// Backend: local (llama.cpp) or cloud.
        #[arg(long, default_value = "local")]
        backend: String,
        /// Cloud API key (used for this one call only, never stored).
        #[arg(long)]
        api_key: Option<String>,
        /// Cloud provider: gemini, openai, openrouter.
        #[arg(long, default_value = "gemini")]
        provider: String,
        /// Local llama.cpp server URL.
        #[arg(long, default_value = "http://127.0.0.1:8080")]
        local_url: String,
        /// Optional PDF input for the compress_pdf tool.
        #[arg(long)]
        pdf: Option<PathBuf>,
        /// Output directory for agent artifacts.
        #[arg(long, default_value = "agent-out")]
        out_dir: PathBuf,
        /// Number of quiz questions when generate_quiz runs.
        #[arg(long, default_value = "5")]
        count: usize,
    },
    /// Generate an extractive quiz (grounded only in the text).
    Quiz {
        /// Text file to quiz on.
        #[arg(long)]
        text: PathBuf,
        #[arg(long, default_value = "5")]
        count: usize,
        #[arg(long)]
        out: PathBuf,
    },
}

#[derive(Clone, ValueEnum)]
enum StyleArg {
    Lined,
    Grid,
    Plain,
}

#[derive(Clone, ValueEnum)]
enum PenArg {
    Blue,
    Black,
}

#[derive(Clone, ValueEnum)]
enum ModeArg {
    Verbatim,
    Grounded,
}

/// Parse a handwriting style choice: "1".."10" or "random".
fn parse_style_choice(s: &str) -> Result<handwriting::StyleChoice> {
    let s = s.trim().to_lowercase();
    if s == "random" {
        return Ok(handwriting::StyleChoice::Random);
    }
    match s.parse::<u8>() {
        Ok(n) if (1..=10).contains(&n) => Ok(handwriting::StyleChoice::Style(n)),
        _ => Err(anyhow!(
            "invalid --font-style {:?}: use 1-10 or \"random\"",
            s
        )),
    }
}

/// Parse a page spec: "14..18", "14-18" or "14,15,18" (also mixed "1,3..5").
fn parse_pages(spec: &str) -> Result<Vec<u32>> {
    let mut pages = Vec::new();
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (a, b) = if let Some((a, b)) = part.split_once("..") {
            (a, Some(b))
        } else if let Some((a, b)) = part.split_once('-') {
            (a, Some(b))
        } else {
            (part, None)
        };
        let start: u32 = a
            .trim()
            .parse()
            .with_context(|| format!("invalid page number '{}'", a))?;
        match b {
            Some(end_s) => {
                let end: u32 = end_s
                    .trim()
                    .parse()
                    .with_context(|| format!("invalid page number '{}'", end_s))?;
                if end < start {
                    return Err(anyhow!("invalid page range {}..{} (end < start)", start, end));
                }
                pages.extend(start..=end);
            }
            None => pages.push(start),
        }
    }
    if pages.is_empty() {
        return Err(anyhow!("empty page spec"));
    }
    pages.sort_unstable();
    pages.dedup();
    Ok(pages)
}

/// Parse "Heading:body;Heading:body" into sections.
fn parse_sections(spec: &str) -> Vec<(String, String)> {
    spec.split(';')
        .filter(|s| !s.trim().is_empty())
        .map(|s| match s.split_once(':') {
            Some((h, b)) => (h.trim().to_string(), b.trim().to_string()),
            None => (s.trim().to_string(), String::new()),
        })
        .collect()
}

/// Parse "Title|body;Title|body" into slides.
fn parse_slides(spec: &str) -> Vec<(String, String)> {
    spec.split(';')
        .filter(|s| !s.trim().is_empty())
        .map(|s| match s.split_once('|') {
            Some((t, b)) => (t.trim().to_string(), b.trim().to_string()),
            None => (s.trim().to_string(), String::new()),
        })
        .collect()
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Hardware { json } => {
            let profile = hardware::detect();
            if json {
                println!("{}", serde_json::to_string_pretty(&profile)?);
            } else {
                println!("Tier: {}", profile.tier.as_str());
                println!("RAM: {:.2} GB", profile.total_ram_gb);
                println!("CPU cores: {}", profile.cpu_cores);
                if profile.allowed_models.is_empty() {
                    println!("Local models: BLOCKED");
                } else {
                    for m in &profile.allowed_models {
                        println!(
                            "Allowed model: {} ({:.1} GB, -c {})",
                            m.name, m.size_gb, m.context
                        );
                        println!("  llama.cpp flags: {}", m.llama_flags);
                    }
                }
                for b in &profile.blocked_models {
                    println!("Blocked model: {}", b);
                }
                if !profile.note.is_empty() {
                    println!("Note: {}", profile.note);
                }
            }
        }
        Commands::Handwrite {
            text,
            out,
            style,
            font_style,
            clean_white,
            pen,
            seed,
            font_sample,
            sample_chars,
        } => {
            let paper = match style {
                StyleArg::Lined => handwriting::PaperType::Lined,
                StyleArg::Grid => handwriting::PaperType::MathGrid,
                StyleArg::Plain => handwriting::PaperType::Print,
            };
            let handwriting_style = parse_style_choice(&font_style)?;
            let pen = match pen {
                PenArg::Blue => handwriting::Pen::Blue,
                PenArg::Black => handwriting::Pen::Black,
            };
            let sample = match &font_sample {
                Some(dir) => Some(
                    handwriting::load_font_sample(dir, &sample_chars)
                        .with_context(|| "failed to load font sample")?,
                ),
                None => None,
            };
            let opts = handwriting::HandwriteOptions {
                text,
                paper,
                pen,
                seed,
                font_sample: sample,
                handwriting_style,
                clean_white,
            };
            handwriting::render_to_file(&opts, &out)?;
            println!("Wrote {} ({} bytes)", out.display(), std::fs::metadata(&out)?.len());
        }
        Commands::PdfSplit { input, pages, out } => {
            let pages = parse_pages(&pages)?;
            let kept = docs::pdf_split(&input, &pages, &out)?;
            println!(
                "Split {} page(s) from {} -> {}",
                kept,
                input.display(),
                out.display()
            );
        }
        Commands::PdfMerge { inputs, out } => {
            let refs: Vec<&std::path::Path> = inputs.iter().map(|p| p.as_path()).collect();
            let total = docs::pdf_merge(&refs, &out)?;
            println!("Merged {} input(s), {} page(s) -> {}", inputs.len(), total, out.display());
        }
        Commands::PdfCompress { input, out } => {
            let (before, after) = docs::pdf_compress(&input, &out)?;
            println!(
                "Compressed {} -> {} bytes (was {} bytes)",
                out.display(),
                after,
                before
            );
        }
        Commands::PdfFromImages { inputs, out } => {
            let refs: Vec<&std::path::Path> = inputs.iter().map(|p| p.as_path()).collect();
            let n = docs::pdf_from_images(&refs, &out)?;
            println!("Created {} with {} page(s)", out.display(), n);
        }
        Commands::Scan { input, out } => {
            let (skew, thresh) = docs::scan_image(&input, &out)?;
            println!(
                "Scanned {} -> {} (deskew {:.1} deg, Otsu threshold {})",
                input.display(),
                out.display(),
                skew,
                thresh
            );
        }
        Commands::Docx {
            title,
            author,
            sections,
            out,
        } => {
            let sections = parse_sections(&sections);
            docs::build_docx(&title, &author, &sections, &out)?;
            println!(
                "Wrote {} ({} sections, {} bytes)",
                out.display(),
                sections.len(),
                std::fs::metadata(&out)?.len()
            );
        }
        Commands::Pptx { title, slides, out } => {
            let slides = parse_slides(&slides);
            docs::build_pptx(&title, &slides, &out)?;
            println!(
                "Wrote {} ({} content slide(s) + title slide, {} bytes)",
                out.display(),
                slides.len(),
                std::fs::metadata(&out)?.len()
            );
        }
        Commands::Agent {
            mode,
            pages_text,
            prompt,
            backend,
            api_key,
            provider,
            local_url,
            pdf,
            out_dir,
            count,
        } => {
            let mode = match mode {
                ModeArg::Verbatim => agent::Mode::Verbatim,
                ModeArg::Grounded => agent::Mode::GroundedSummary,
            };
            let opts = agent::AgentOptions {
                mode,
                pages_text_path: pages_text,
                prompt,
                backend,
                api_key,
                cloud_provider: provider,
                local_url,
                pdf_path: pdf,
                out_dir,
                quiz_count: count,
            };
            let report = agent::run_agent(&opts)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Commands::Quiz { text, count, out } => {
            let raw = std::fs::read_to_string(&text)
                .with_context(|| format!("cannot read {}", text.display()))?;
            let quiz = agent::generate_quiz(&raw, count);
            std::fs::write(&out, serde_json::to_string_pretty(&quiz)?)
                .with_context(|| format!("cannot write {}", out.display()))?;
            println!(
                "Wrote {} with {} question(s) (grounded in source text only)",
                out.display(),
                quiz.questions.len()
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_range_dots() {
        assert_eq!(parse_pages("14..18").unwrap(), vec![14, 15, 16, 17, 18]);
    }

    #[test]
    fn pages_range_dash() {
        assert_eq!(parse_pages("14-18").unwrap(), vec![14, 15, 16, 17, 18]);
    }

    #[test]
    fn pages_list() {
        assert_eq!(parse_pages("14,15,18").unwrap(), vec![14, 15, 18]);
    }

    #[test]
    fn pages_mixed() {
        assert_eq!(parse_pages("1,3..5").unwrap(), vec![1, 3, 4, 5]);
    }

    #[test]
    fn pages_invalid() {
        assert!(parse_pages("18..14").is_err());
        assert!(parse_pages("abc").is_err());
    }

    #[test]
    fn sections_parse() {
        let s = parse_sections("Intro:hello world;Body:more text");
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].0, "Intro");
        assert_eq!(s[0].1, "hello world");
    }

    #[test]
    fn slides_parse() {
        let s = parse_slides("T1|body one;T2|body two");
        assert_eq!(s.len(), 2);
        assert_eq!(s[1].0, "T2");
        assert_eq!(s[1].1, "body two");
    }
}
