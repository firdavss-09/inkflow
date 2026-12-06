# inkflow

A multi-function **AI Agent mobile app for students** — Flutter + Rust.

inkflow turns lecture pages into handwritten notebook pages, builds real
`.docx` referats and `.pptx` presentations, splits/merges/compresses PDFs,
and runs an anti-hallucination AI agent loop — with the heavy work done
locally in Rust, and the UI in Flutter.

> **Status:** v0.2.0 — Rust core + Flutter app + CI + Android APK release.
> CI and Release are green on GitHub Actions.
> [Latest release](https://github.com/firdavss-09/inkflow/releases/tag/v0.2.0)

## Features

### Mobile anti-crash hardware profiler

The Rust core measures the device (RAM + CPU cores) and picks what the
phone can actually run — so a weak phone never crashes with an out-of-memory
kill:

| RAM | Tier | Local models |
| --- | --- | --- |
| < 6 GB | `CloudOnly` | Blocked — "Qurilmangiz lokal modellarni ko‘tara olmaydi. Iltimos, Cloud API kaliti kiriting." |
| 6–8 GB | `Light` | Qwen2.5-1.5B-Instruct-Q4_K_M (~1.0 GB) |
| 12+ GB | `Pro` | Also Qwen2.5-3B-Instruct-Q4_K_M (~1.9 GB) |

Local inference uses the mobile gold standard only:
**llama.cpp + GGUF Q4_K_M + KV-Cache q8_0 (`-ctk q8_0 -ctv q8_0`) + `--mmap`**.
Context: `-c 2048` (Light) / `-c 4096` (Pro).

### Handwriting — 99% realistic, honestly labelled

Pure Rust (`tiny-skia` + `image`) renders text as blue/black pen on lined or
grid notebook paper: per-letter slant jitter, baseline wave, ink-pressure
variation, natural word spacing, and a phone-photo light/shadow gradient.
**10 handwriting styles** (all SIL OFL, embedded in the binary):
Caveat, Kalam, Bad Script, Marck Script, Neucha, Pangolin, Patrick Hand,
Handlee, Bellota, Shantell Sans — pick Style 1–10 or Random per document.
**Multi-script, with automatic font fallback** (shaped by `rustybuzz`):
Cyrillic → Caveat, Arabic/Persian (RTL, letters join) → Marhey, Hindi
(Devanagari) → Kalam, Korean → Nanum Pen Script, Japanese → Yomogi — so
10 students sharing one app each get different handwriting, in their own
language. **Papers:** Lined (every ruled line gets text, baseline touches
the line), Math Grid (real 5×5 mm light-blue cells, red margin line on the
right), Print (blank). A micro-tilt (0.5–1.2°), drop shadow, paper texture
and light gradient make it look photographed on a desk; `--clean-white`
turns all of that off (ink only) for printing on real notebook paper.
Personal font cloning: give it a photo of your own alphabet sample and it
writes in your handwriting.

![Handwriting sample](sample-note.png)

> **Honest warning, printed on every generation and embedded in the PNG
> metadata:** "Diqqat! Bu tasvir faqat raqamli yuborish (Telegram/LMS)
> uchun. Printerdan chiqarsangiz yoki kserokopiya qilsangiz, qog‘oz soyasi
> sababli darrov bilinib qoladi."

### Full Document Studio

- **PDF tools:** split pages (`--pages 14..18`), merge, compress, build a
  multi-page PDF from notebook photos.
- **Smart scanner filter:** de-skews and cleans a dark/crooked photo into a
  crisp black-and-white scan.
- **Academic `.docx` builder:** real Word referat with title page, table of
  contents and standard formatting.
- **`.pptx` builder:** real PowerPoint slides (title + content slides).

### Anti-hallucination AI agent loop

Two writing modes, no exceptions:

- `Verbatim` — pages from the PDF are copied to the notebook unchanged.
  0% AI invention, no LLM call at all.
- `GroundedSummary` — the LLM sees **only** the selected pages' text.
  Adding facts from outside is strictly forbidden in the system prompt; when
  no backend is reachable it falls back to an honest extractive summary and
  says so (`fallback_used: true`).

Dual backend: local llama.cpp HTTP/CLI endpoint, or Cloud API
(Gemini / OpenAI / OpenRouter key). The agent plans and runs tools in
sequence: `extract_pages`, `render_handwriting`, `build_docx`,
`build_pptx`, `compress_pdf`, `generate_quiz` — every quiz answer is quoted
verbatim from the source text.

## Design rules (strict)

- Light: paper white `#FFFFFF` / `#F8FAFC`, 1px `#E2E8F0` borders, text
  `#0F172A`, one serious ink-blue accent `#1D4ED8`.
- Dark: deep zinc `#09090B` / `#111113`, 1px `#27272A` borders.
- No purple/neon gradients, no glassmorphism, no heavy shadows.
- **Zero emoji** — outlined vector icons only.
- Numbers (RAM, pages, tokens, file sizes) in monospace / tabular figures.
- Calm, dense, Linear / iA Writer / Notion style interface.

## Project structure

```text
inkflow/
├── rust/                 # Rust core engine (single binary: `inkflow`)
│   ├── src/hardware.rs   # RAM/CPU profiler + model tiers
│   ├── src/handwriting.rs# notebook renderer + font cloning
│   ├── src/docs.rs       # PDF / scanner / .docx / .pptx
│   ├── src/agent.rs      # Verbatim/Grounded agent loop + tool calling
│   ├── src/llama.rs      # llama.cpp + Cloud HTTP client
│   └── assets/fonts/     # 13 OFL handwriting fonts (10 styles + 3 fallbacks) + OFL.txt
├── flutter_app/          # Flutter (Dart) app — Android, iOS, Desktop
│   └── lib/              # Chat, Hardware, Handwriting Studio, Tools
├── smoke-test.sh         # End-to-end checks for the Rust core
└── .github/workflows/    # ci.yml (Rust + Flutter) / release.yml (APK)
```

## Build & test

```bash
# Rust core
cd rust
cargo test            # 40/40
./smoke-test.sh       # 38/38 (from the repo root)

# Flutter app
cd flutter_app
flutter pub get
flutter analyze       # no issues
flutter test          # 15/15

# Android APK (release)
cd flutter_app
flutter build apk --release
```

Local models (download once, place next to the binary or point the app at
them):

- Qwen2.5-1.5B-Instruct-Q4_K_M.gguf (~1.0 GB) — Tier Light
- Qwen2.5-3B-Instruct-Q4_K_M.gguf (~1.9 GB) — Tier Pro

Run llama.cpp, e.g.:

```bash
llama-server -m Qwen2.5-1.5B-Instruct-Q4_K_M.gguf \
  -c 2048 -ctk q8_0 -ctv q8_0 --mmap
```

## Notes & limits

- This VM is Tier Light (7 GB RAM): the 3B model path is code-verified,
  not run on a 12 GB device.
- The embedded handwriting fonts cover every script the app renders; no
  system font is needed on any device. Release binary is ~19 MB (11 MB of
  it is the 13 embedded fonts).
- Local llama.cpp and Cloud backends are real code, tested for graceful
  offline fallback; they were not tested live against a running server.
- `.docx` / `.pptx` are validated as OOXML (zip + well-formed XML +
  required parts), not opened in Word/PowerPoint.
- The Flutter app talks to the Rust core over a `dart:ffi` contract with a
  CLI fallback; when neither is available it clearly shows a Demo data
  badge instead of pretending.

## License

Code is open source. All 13 embedded handwriting fonts
(Caveat, Kalam, Bad Script, Marck Script, Neucha, Pangolin, Patrick Hand,
Handlee, Bellota, Shantell Sans, Marhey, Nanum Pen Script, Yomogi) are
from [Google Fonts](https://github.com/google/fonts), licensed under the
[SIL Open Font License 1.1](rust/assets/fonts/OFL.txt).
