# inkflow — Rust Core

Rust core engine for **inkflow**, a multi-function AI Agent mobile app for
students (Flutter + Rust via `flutter_rust_bridge` / FFI). Single binary,
pure Rust, no system dependencies beyond what Cargo fetches.

```
inkflow/rust/
├── Cargo.toml
├── src/
│   ├── main.rs         # CLI (the Flutter app calls these subcommands)
│   ├── hardware.rs     # Mobile Anti-Crash Hardware Profiler
│   ├── handwriting.rs  # 99% realistic handwriting + personal font cloning
│   ├── docs.rs         # PDF tools, scanner, .docx / .pptx builders
│   ├── agent.rs        # Anti-Hallucination Agent Loop + quiz
│   └── llama.rs        # llama.cpp HTTP/CLI client + Cloud API client
└── tests/
    └── integration.rs  # end-to-end CLI tests
```

## Build & test

```bash
cargo build --release
cargo test            # 31 unit + 8 integration tests
../smoke-test.sh      # end-to-end smoke test (release binary, temp dir)
```

## CLI

| Command | What it does |
|---|---|
| `inkflow hardware [--json]` | RAM/CPU detection, tier, allowed models, llama.cpp flags |
| `inkflow handwrite --text T --out out.png [--style lined\|grid\|plain] [--font-style 1..10\|random] [--pen blue\|black] [--seed N] [--clean-white] [--font-sample DIR]` | Notebook handwriting PNG |
| `inkflow pdf-split --input in.pdf --pages 14..18 --out out.pdf` | Keep pages 14–18 (`14-18` and `14,15,18` also work) |
| `inkflow pdf-merge --inputs a.pdf,b.pdf --out out.pdf` | Merge PDFs |
| `inkflow pdf-compress --input in.pdf --out out.pdf` | Stream compression (output never larger than input) |
| `inkflow pdf-from-images --inputs a.png,b.png --out out.pdf` | Multi-page PDF from images |
| `inkflow scan --input img.png --out out.png` | Deskew + clean black-and-white scan |
| `inkflow docx --title T --author A --sections "H:body;H:body" --out out.docx` | Academic .docx referat |
| `inkflow pptx --title T --slides "T\|body;T\|body" --out out.pptx` | .pptx presentation |
| `inkflow agent --mode verbatim\|grounded --pages-text f.txt --prompt P [--backend local\|cloud] [--api-key KEY] [--pdf in.pdf] [--out-dir dir] [--count N]` | Agent loop (JSON plan + results) |
| `inkflow quiz --text f.txt --count 5 --out quiz.json` | Extractive quiz, grounded only in the text |

## Hardware tiers & the llama.cpp golden standard

Local models run only as **GGUF Q4_K_M + KV-Cache q8_0
(`-ctk q8_0 -ctv q8_0`) + `--mmap`** — the most stable combination on
mobile. No other quantisation or cache format is used.

| RAM | Tier | Allowed local models |
|---|---|---|
| < 6 GB | `CloudOnly` | none — local models blocked: "Qurilmangiz lokal modellarni ko‘tara olmaydi. Iltimos, Cloud API kaliti kiriting." |
| 6–8 GB | `Light` | `Qwen2.5-1.5B-Instruct-Q4_K_M.gguf` (~1.0 GB, `-c 2048 -ctk q8_0 -ctv q8_0 --mmap`) |
| 8–12 GB | `Light` | same as above; note that Pro unlocks at 12 GB |
| 12+ GB | `Pro` | also `Qwen2.5-3B-Instruct-Q4_K_M.gguf` (~1.9 GB, `-c 4096 -ctk q8_0 -ctv q8_0 --mmap`) |

`hardware --json` returns `tier`, `total_ram_gb`, `cpu_cores`,
`allowed_models`, `blocked_models`, `llama_flags`, `note`.

The local backend talks to `llama-server` at `http://127.0.0.1:8080`
(OpenAI-compatible `/v1/chat/completions`). The cloud backend supports
Gemini, OpenAI and OpenRouter; the API key is used for one request only
and is never stored or logged.

## Handwriting — honest warning

Every generation prints this warning and embeds it in the PNG `tEXt`
metadata:

> Diqqat! Bu tasvir faqat raqamli yuborish (Telegram/LMS) uchun.
> Printerdan chiqarsangiz yoki kserokopiya qilsangiz, qog‘oz soyasi
> sababli darrov bilinib qoladi.

Realism comes from per-letter slant jitter, a baseline wave, ink-pressure
variation, natural word spacing and a light/shadow gradient like a phone
photo of paper on a desk. Rendering is deterministic: same text + `--seed`
gives the same PNG.

### Embedded handwriting fonts (no system-font dependency)

The renderer embeds **13 handwriting fonts** from Google Fonts
(`assets/fonts/`, ~11 MB) with `include_bytes!`, so output is real
cursive handwriting on any device — no installed handwriting font needed:

- **10 styles** (`--font-style 1..10` or `random`): Caveat, Kalam,
  Bad Script, Marck Script, Neucha, Pangolin, Patrick Hand, Handlee,
  Bellota, Shantell Sans.
- **Script fallbacks** (used automatically when the chosen style lacks a
  script): Cyrillic → Caveat, Arabic/Persian (RTL) → Marhey, Devanagari
  → Kalam, Korean → Nanum Pen Script, Japanese → Yomogi. Text is shaped
  with `rustybuzz`, so Arabic joins and flows right-to-left and
  Devanagari forms conjuncts. A Latin-only style still renders Russian
  or Kazakh correctly, in the fallback face for those runs.

Papers: `--style lined` writes on every ruled line with the baseline
touching the line; `--style grid` is a real 5×5 mm math grid with a red
margin line on the right; `--style plain` is blank. Every render gets a
micro-tilt (0.5–1.2°), drop shadow, paper texture and phone-photo light
gradient — `--clean-white` turns all of that off (ink only) for printing
on real notebook paper.

All fonts are licensed under the **SIL Open Font License 1.1** —
`assets/fonts/OFL.txt`. `INKFLOW_FONT` overrides the style font with a
.ttf from disk. A unit test proves the embedded Caveat 'A' is genuinely
narrower than DejaVu Sans (i.e. the embedded face, not a fallback, is
loaded).

### Personal font cloning (`--font-sample DIR`)

Two layouts are supported:

- **One PNG per character**, named `<char>.png` (e.g. `a.png`, `A.png`) or
  `U+0061.png` — each file is cropped to its ink bounding box.
- **One alphabet sheet** (`alphabet.png` / `sheet.png` / `sample.png`) with
  the characters in reading order; glyphs are segmented by connected
  components and mapped to `--sample-chars`
  (default `abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789`).

If fewer than 10 glyphs are found, the renderer falls back to the system
font for missing glyphs and prints a note saying so.

## Agent loop (anti-hallucination)

- **Verbatim** — the selected pages are copied unchanged into handwriting.
  No LLM is called at all (0% invention).
- **GroundedSummary** — the LLM receives *only* the selected pages' text,
  with a system prompt that strictly forbids adding outside facts. If no
  backend is reachable, the agent falls back to an honest extractive
  summary and says so in the output (`fallback_used: true`,
  `fallback_note: "...Extractive summary used instead; no new facts added."`).
  It never silently invents.

Tool-calling: the agent plans tools from the prompt keywords and runs them
in sequence — `extract_pages`, `render_handwriting`, `build_docx`,
`build_pptx`, `compress_pdf` (needs `--pdf`), `generate_quiz` — and prints
a JSON report with `plan`, per-step `status`/`output`/`detail`, `summary`
and `fallback_used`.

The quiz generator is extractive: every question is a fill-in-the-blank
sentence from the source text and every answer is quoted verbatim from it.

## Design rules

- No purple/neon gradients, no emoji anywhere in output.
- Numbers (RAM GB, page numbers, token counts, file sizes) are plain text;
  tabular/monospace formatting is the Flutter side's job.
- Strict light design in generated .pptx: white background, `#1D4ED8`
  accent only.
