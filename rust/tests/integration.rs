//! End-to-end CLI tests for the inkflow Rust core.
//! Each test drives the real `inkflow` binary via std::process::Command.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_inkflow"))
}

/// Returns (success, stdout, stderr).
fn run(dir: &Path, args: &[&str]) -> (bool, String, String) {
    let out = Command::new(bin())
        .args(args)
        .current_dir(dir)
        .output()
        .expect("failed to run inkflow");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    (out.status.success(), stdout, stderr)
}

fn combined(stdout: &str, stderr: &str) -> String {
    format!("{}\n{}", stdout, stderr)
}

fn png_text_chunks(png: &[u8]) -> Vec<(String, String)> {
    let mut map = Vec::new();
    let mut i = 8usize;
    while i + 8 <= png.len() {
        let len = u32::from_be_bytes([png[i], png[i + 1], png[i + 2], png[i + 3]]) as usize;
        let ty = &png[i + 4..i + 8];
        if ty == b"tEXt" && i + 8 + len <= png.len() {
            let data = &png[i + 8..i + 8 + len];
            if let Some(nul) = data.iter().position(|&b| b == 0) {
                map.push((
                    String::from_utf8_lossy(&data[..nul]).to_string(),
                    String::from_utf8_lossy(&data[nul + 1..]).to_string(),
                ));
            }
        }
        if ty == b"IEND" {
            break;
        }
        i += 12 + len;
    }
    map
}

fn zip_names(path: &Path) -> Vec<String> {
    let f = std::fs::File::open(path).unwrap();
    let mut zip = zip::ZipArchive::new(f).unwrap();
    (0..zip.len())
        .map(|i| zip.by_index(i).unwrap().name().to_string())
        .collect()
}

fn zip_read(path: &Path, name: &str) -> String {
    let f = std::fs::File::open(path).unwrap();
    let mut zip = zip::ZipArchive::new(f).unwrap();
    let mut s = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

fn make_plain_png(path: &Path, w: u32, h: u32) {
    image::RgbImage::new(w, h).save(path).unwrap();
}

const QUIZ_TEXT: &str = "Photosynthesis is the process by which plants convert sunlight into chemical energy. \
Photosynthesis takes place in the chloroplast of plant cells. \
Chlorophyll is the green pigment that captures sunlight during photosynthesis. \
The process of photosynthesis releases oxygen as a byproduct. \
Plants use the chemical energy from photosynthesis to grow and produce glucose. \
Glucose is stored by plants as starch for later use. \
The chloroplast contains chlorophyll and the enzymes needed for photosynthesis.";

#[test]
fn hardware_json_parses() {
    let dir = tempfile::tempdir().unwrap();
    let (ok, out, err) = run(dir.path(), &["hardware", "--json"]);
    assert!(ok, "hardware failed: {}", combined(&out, &err));
    let v: serde_json::Value = serde_json::from_str(&out).expect("hardware --json is valid JSON");
    assert!(v["tier"].is_string());
    assert!(v["total_ram_gb"].as_f64().unwrap() > 0.0);
    assert!(v["cpu_cores"].as_u64().unwrap() >= 1);
    let tier = v["tier"].as_str().unwrap();
    match tier {
        "CloudOnly" => assert!(v["allowed_models"].as_array().unwrap().is_empty()),
        "Light" => {
            assert_eq!(v["allowed_models"].as_array().unwrap().len(), 1);
            assert!(v["blocked_models"]
                .as_array()
                .unwrap()
                .iter()
                .any(|m| m.as_str().unwrap().contains("3B")));
        }
        "Pro" => assert_eq!(v["allowed_models"].as_array().unwrap().len(), 2),
        other => panic!("unknown tier {}", other),
    }
    for flags in v["llama_flags"].as_array().unwrap() {
        let f = flags.as_str().unwrap();
        assert!(f.contains("-ctk q8_0"), "flags: {}", f);
        assert!(f.contains("-ctv q8_0"), "flags: {}", f);
        assert!(f.contains("--mmap"), "flags: {}", f);
    }
}

#[test]
fn handwrite_png_valid_with_warning_and_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("note.png");
    let (ok, stdout, stderr) = run(
        dir.path(),
        &[
            "handwrite",
            "--text",
            "The mitochondria is the powerhouse of the cell.",
            "--out",
            out.to_str().unwrap(),
            "--style",
            "lined",
            "--pen",
            "blue",
        ],
    );
    let all = combined(&stdout, &stderr);
    assert!(ok, "handwrite failed: {}", all);
    assert!(
        all.contains("Diqqat! Bu tasvir faqat raqamli yuborish"),
        "warning must be printed, got: {}",
        all
    );
    let bytes = std::fs::read(&out).unwrap();
    assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G']));
    let chunks = png_text_chunks(&bytes);
    assert!(
        chunks
            .iter()
            .any(|(k, v)| k == "Warning" && v.contains("Telegram/LMS")),
        "PNG tEXt warning metadata missing: {:?}",
        chunks
    );
    // Same input + seed renders the same bytes.
    let out2 = dir.path().join("note2.png");
    let (ok2, _, _) = run(
        dir.path(),
        &[
            "handwrite",
            "--text",
            "The mitochondria is the powerhouse of the cell.",
            "--out",
            out2.to_str().unwrap(),
        ],
    );
    assert!(ok2);
    assert_eq!(std::fs::read(&out).unwrap(), std::fs::read(&out2).unwrap());
}

#[test]
fn handwrite_font_sample_fallback_note() {
    let dir = tempfile::tempdir().unwrap();
    let sample = dir.path().join("sample");
    std::fs::create_dir(&sample).unwrap();
    // Only 3 glyphs: too few, must fall back with a printed note.
    for ch in ['a', 'b', 'c'] {
        let mut img = image::GrayImage::from_pixel(40, 40, image::Luma([255]));
        for y in 10..30 {
            for x in 10..25 {
                img.put_pixel(x, y, image::Luma([0]));
            }
        }
        img.save(sample.join(format!("{}.png", ch))).unwrap();
    }
    let out = dir.path().join("note.png");
    let (ok, stdout, stderr) = run(
        dir.path(),
        &[
            "handwrite",
            "--text",
            "abc test",
            "--out",
            out.to_str().unwrap(),
            "--font-sample",
            sample.to_str().unwrap(),
        ],
    );
    let all = combined(&stdout, &stderr);
    assert!(ok, "handwrite with sample failed: {}", all);
    assert!(all.contains("only 3 glyphs"), "fallback note missing: {}", all);
    assert!(out.exists());
}

#[test]
fn pdf_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    // 20 plain pages -> exact 14..18 split range from the spec.
    let mut imgs: Vec<PathBuf> = Vec::new();
    for i in 0..20 {
        let p = dir.path().join(format!("p{:02}.png", i));
        make_plain_png(&p, 200, 300);
        imgs.push(p);
    }
    let joined = imgs
        .iter()
        .map(|p| p.to_str().unwrap())
        .collect::<Vec<_>>()
        .join(",");
    let src = dir.path().join("book.pdf");
    let (ok, out, err) = run(
        dir.path(),
        &["pdf-from-images", "--inputs", &joined, "--out", src.to_str().unwrap()],
    );
    assert!(ok, "pdf-from-images failed: {}", combined(&out, &err));
    // Split with the .. syntax.
    let split = dir.path().join("split.pdf");
    let (ok, out, err) = run(
        dir.path(),
        &[
            "pdf-split",
            "--input",
            src.to_str().unwrap(),
            "--pages",
            "14..18",
            "--out",
            split.to_str().unwrap(),
        ],
    );
    assert!(ok, "pdf-split 14..18 failed: {}", combined(&out, &err));
    // - syntax and list syntax must agree.
    for spec in ["14-18", "14,15,16,17,18"] {
        let s2 = dir.path().join(format!("split-{}.pdf", spec.replace(['.', '-', ','], "_")));
        let (ok, out, err) = run(
            dir.path(),
            &[
                "pdf-split",
                "--input",
                src.to_str().unwrap(),
                "--pages",
                spec,
                "--out",
                s2.to_str().unwrap(),
            ],
        );
        assert!(ok, "pdf-split {} failed: {}", spec, combined(&out, &err));
        assert_eq!(
            std::fs::metadata(&s2).unwrap().len(),
            std::fs::metadata(&split).unwrap().len(),
            "split outputs for {} differ",
            spec
        );
    }
    // Out-of-range page must fail cleanly.
    let (ok, out, err) = run(
        dir.path(),
        &[
            "pdf-split",
            "--input",
            src.to_str().unwrap(),
            "--pages",
            "21..25",
            "--out",
            dir.path().join("bad.pdf").to_str().unwrap(),
        ],
    );
    let all = combined(&out, &err);
    assert!(!ok, "out-of-range split should fail");
    assert!(all.contains("out of range"), "error message: {}", all);
    // Merge: 20 + 5 = 25 pages.
    let merged = dir.path().join("merged.pdf");
    let (ok, out, err) = run(
        dir.path(),
        &[
            "pdf-merge",
            "--inputs",
            &format!("{},{}", src.to_str().unwrap(), split.to_str().unwrap()),
            "--out",
            merged.to_str().unwrap(),
        ],
    );
    assert!(ok, "pdf-merge failed: {}", combined(&out, &err));
    // Compress: smaller-or-equal and still valid (checked by re-splitting it).
    let comp = dir.path().join("comp.pdf");
    let before = std::fs::metadata(&src).unwrap().len();
    let (ok, out, err) = run(
        dir.path(),
        &["pdf-compress", "--input", src.to_str().unwrap(), "--out", comp.to_str().unwrap()],
    );
    assert!(ok, "pdf-compress failed: {}", combined(&out, &err));
    let after = std::fs::metadata(&comp).unwrap().len();
    assert!(after <= before, "compressed {} > original {}", after, before);
    let (ok, _, _) = run(
        dir.path(),
        &[
            "pdf-split",
            "--input",
            comp.to_str().unwrap(),
            "--pages",
            "1..3",
            "--out",
            dir.path().join("from-comp.pdf").to_str().unwrap(),
        ],
    );
    assert!(ok, "compressed PDF is not valid");
    // Page counts via a fresh split of the merged file (25 -> 1..25 works).
    let (ok, _, _) = run(
        dir.path(),
        &[
            "pdf-split",
            "--input",
            merged.to_str().unwrap(),
            "--pages",
            "1..25",
            "--out",
            dir.path().join("all.pdf").to_str().unwrap(),
        ],
    );
    assert!(ok, "merged PDF should have 25 pages");
}

#[test]
fn scan_output_is_binary_grayscale() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("note.png");
    let (ok, _, _) = run(
        dir.path(),
        &[
            "handwrite",
            "--text",
            "Scan this notebook page please.",
            "--out",
            src.to_str().unwrap(),
        ],
    );
    assert!(ok);
    let out = dir.path().join("scanned.png");
    let (ok, stdout, stderr) = run(
        dir.path(),
        &["scan", "--input", src.to_str().unwrap(), "--out", out.to_str().unwrap()],
    );
    assert!(ok, "scan failed: {}", combined(&stdout, &stderr));
    let img = image::open(&out).unwrap();
    assert_eq!(img.color(), image::ColorType::L8, "scan must be grayscale");
    let gray = img.to_luma8();
    assert!(gray.pixels().all(|p| p.0[0] == 0 || p.0[0] == 255));
}

#[test]
fn docx_and_pptx_are_valid_ooxml() {
    let dir = tempfile::tempdir().unwrap();
    let docx = dir.path().join("referat.docx");
    let (ok, out, err) = run(
        dir.path(),
        &[
            "docx",
            "--title",
            "Fotosintez",
            "--author",
            "Test Talaba",
            "--sections",
            "Kirish:Fotosintez haqida kirish matni.;Xulosa:Xulosa matni.",
            "--out",
            docx.to_str().unwrap(),
        ],
    );
    assert!(ok, "docx failed: {}", combined(&out, &err));
    let names = zip_names(&docx);
    assert!(names.contains(&"[Content_Types].xml".to_string()));
    assert!(names.contains(&"word/document.xml".to_string()));
    let doc = zip_read(&docx, "word/document.xml");
    assert!(doc.contains("Fotosintez"));
    assert!(doc.contains("TOC"));
    assert!(doc.contains("Kirish"));
    let footer = zip_read(&docx, "word/footer1.xml");
    assert!(footer.contains("PAGE"));

    let pptx = dir.path().join("taqdimot.pptx");
    let (ok, out, err) = run(
        dir.path(),
        &[
            "pptx",
            "--title",
            "Fotosintez taqdimoti",
            "--slides",
            "Kirish|Birinchi nuqta;Xulosa|Yakuniy nuqta",
            "--out",
            pptx.to_str().unwrap(),
        ],
    );
    assert!(ok, "pptx failed: {}", combined(&out, &err));
    let names = zip_names(&pptx);
    assert!(names.contains(&"[Content_Types].xml".to_string()));
    assert!(names.contains(&"ppt/slides/slide1.xml".to_string()));
    assert!(names.contains(&"ppt/slides/slide2.xml".to_string()));
    assert!(names.contains(&"ppt/slides/slide3.xml".to_string()));
    let slide2 = zip_read(&pptx, "ppt/slides/slide2.xml");
    assert!(slide2.contains("Kirish"));
    assert!(slide2.contains("1D4ED8"));
    assert!(!slide2.contains("8B5CF6"), "no purple in slides");
    let theme = zip_read(&pptx, "ppt/theme/theme1.xml");
    assert!(theme.contains("1D4ED8"));
}

#[test]
fn agent_verbatim_and_grounded() {
    let dir = tempfile::tempdir().unwrap();
    let pages = dir.path().join("pages.txt");
    std::fs::write(&pages, QUIZ_TEXT).unwrap();
    // Verbatim: no LLM, no fallback, handwriting rendered.
    let out_dir = dir.path().join("agent-verbatim");
    let (ok, stdout, stderr) = run(
        dir.path(),
        &[
            "agent",
            "--mode",
            "verbatim",
            "--pages-text",
            pages.to_str().unwrap(),
            "--prompt",
            "write it in my notebook and make a quiz",
            "--out-dir",
            out_dir.to_str().unwrap(),
            "--count",
            "3",
        ],
    );
    assert!(ok, "agent verbatim failed: {}", combined(&stdout, &stderr));
    let report: serde_json::Value = serde_json::from_str(&stdout).expect("agent prints JSON");
    assert_eq!(report["mode"], "verbatim");
    assert_eq!(report["fallback_used"], false);
    assert!(out_dir.join("handwriting.png").exists());
    assert!(out_dir.join("quiz.json").exists());
    // Grounded, offline: honest fallback, extractive summary only.
    let out_dir2 = dir.path().join("agent-grounded");
    let (ok, stdout, stderr) = run(
        dir.path(),
        &[
            "agent",
            "--mode",
            "grounded",
            "--pages-text",
            pages.to_str().unwrap(),
            "--prompt",
            "summarize and build a docx and pptx",
            "--local-url",
            "http://127.0.0.1:1",
            "--out-dir",
            out_dir2.to_str().unwrap(),
        ],
    );
    assert!(ok, "agent grounded failed: {}", combined(&stdout, &stderr));
    let report: serde_json::Value = serde_json::from_str(&stdout).expect("agent prints JSON");
    assert_eq!(report["mode"], "grounded");
    assert_eq!(report["fallback_used"], true);
    assert!(report["fallback_note"].as_str().unwrap().contains("Extractive summary"));
    let summary = report["summary"].as_str().unwrap();
    for sentence in summary.split(". ") {
        let s = sentence.trim();
        if !s.is_empty() {
            assert!(
                QUIZ_TEXT.contains(s.trim_end_matches('.')),
                "summary sentence not from source: {}",
                s
            );
        }
    }
    assert!(out_dir2.join("document.docx").exists());
    assert!(out_dir2.join("presentation.pptx").exists());
}

#[test]
fn quiz_has_requested_count_and_is_grounded() {
    let dir = tempfile::tempdir().unwrap();
    let text = dir.path().join("text.txt");
    std::fs::write(&text, QUIZ_TEXT).unwrap();
    let out = dir.path().join("quiz.json");
    let (ok, stdout, stderr) = run(
        dir.path(),
        &[
            "quiz",
            "--text",
            text.to_str().unwrap(),
            "--count",
            "5",
            "--out",
            out.to_str().unwrap(),
        ],
    );
    assert!(ok, "quiz failed: {}", combined(&stdout, &stderr));
    let quiz: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    let qs = quiz["questions"].as_array().unwrap();
    assert_eq!(qs.len(), 5, "expected 5 questions, got {}", qs.len());
    assert_eq!(quiz["grounded"], true);
    for q in qs {
        let question = q["question"].as_str().unwrap();
        let answer = q["answer"].as_str().unwrap();
        let source = q["source_sentence"].as_str().unwrap();
        assert!(question.contains("______"));
        assert!(QUIZ_TEXT.contains(source), "source not in text");
        assert!(QUIZ_TEXT.contains(answer), "answer not in text");
    }
}
