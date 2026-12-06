# Inkflow — Flutter App

AI agent for students: Flutter (Dart) mobile UI + Rust core
(`flutter_rust_bridge` / FFI). Android + iOS + desktop structure.
No React Native, no Expo, no Electron — Dart only.

## Run

```bash
flutter pub get
flutter run                 # device / emulator / desktop
flutter run -d chrome       # web preview (FFI unavailable, CLI/demo only)
```

Requires the Flutter SDK (stable). Rust core lives in `../rust/`
and is built by the sibling agent as the `inkflow` CLI binary.

## Screens

| Tab | Content |
| --- | --- |
| Agent | Chat UI, mode switch Verbatim / Grounded Summary, backend switch Local (llama.cpp) / Cloud (API key), live tool-call progress: `extract_pages → render_handwriting → build_docx → build_pptx → compress_pdf → generate_quiz` |
| Models | Hardware & Model Manager: RAM/CPU/tier from the Rust core; Qwen2.5-1.5B (Light) and Qwen2.5-3B (Pro) with sizes and llama.cpp flags. Heavy models are locked on weak devices. |
| Handwriting | Handwriting Studio: text input, lined/grid/plain picker, blue/black pen, live notebook preview, honest warning banner on every generation. |
| Tools | PDF split / merge / compress, scan filter, build `.docx` referat, build `.pptx` presentation, generate quiz. |

## Design rules (NO AI SLOP)

- Light: paper white `#FFFFFF`, very light grey `#F8FAFC`, 1px borders
  `#E2E8F0`, text `#0F172A`, ONE ink-blue accent `#1D4ED8`.
- Dark: deep zinc `#09090B` / `#111113`, 1px borders `#27272A`.
  No blue-purple background tints.
- No purple/neon gradients, no glassmorphism, no heavy shadows.
- Zero emoji anywhere in the UI — outlined vector icons only
  (`Icons.*_outlined`).
- All RAM sizes, page numbers, tokens and file sizes in monospace /
  tabular figures (`monoStyle` in `lib/theme/app_theme.dart`).
- Calm, strict, information-dense — Linear / iA Writer / Notion.

## Rust wiring (FFI / CLI / demo)

`lib/services/backend.dart` — `InkflowService.detect()` picks the best
available backend, in order:

1. **FFI** (`lib/ffi/inkflow_ffi.dart`, dart:ffi) — loads the Rust cdylib
   (`libinkflow.so` / `libinkflow.dylib` / `inkflow.dll`) when present.
   Expected C exports: `inkflow_hardware_json()`,
   `inkflow_free_string(char*)`, `inkflow_handwrite(text, style, pen,
   out_path)`. Status: **NOT VERIFIED** — the cdylib has not been built
   yet, so `InkflowFfi.isAvailable` is false and the app falls through.
2. **CLI** (`CliBackend`) — invokes the `inkflow` binary (verified against
   the real Rust core, `rust/target/debug/inkflow`):
   `hardware --json`, `handwrite --text ... --style ... --pen ... --out ...`,
   `pdf-split --input ... --pages 14..18 --out ...` / `pdf-merge --inputs ...`
   / `pdf-compress` / `pdf-from-images --inputs ...` / `scan`, `docx --title
   ... --author ... --sections "H:body;H:body" --out ...`, `pptx --title ...
   --slides "T|body;T|body" --out ...`, `agent --mode verbatim|grounded
   --pages-text <file> --prompt ... --backend local|cloud --local-url
   http://127.0.0.1:8080`, `quiz --text <text-file> --count 5 --out ...`.
   `hardware --json` returns `{"tier": "Light", "total_ram_gb": 7.75,
   "total_ram_bytes": ..., "cpu_cores": 4, "allowed_models": [...],
   "blocked_models": [...]}` — parsed by `HardwareInfo.fromJson`.
3. **Demo** (`MockBackend`) — deterministic fake data (8 GB, Tier Light)
   so the UI is fully usable and testable. The app bar always shows the
   source badge: `Rust FFI` / `Rust CLI` / `Demo data`.

The UI never claims FFI works when it does not.

## Mobile AI standard

Only the mobile gold standard, nothing else:

- llama.cpp + GGUF `Q4_K_M` + KV-Cache `q8_0`
  (`-ctk q8_0 -ctv q8_0`) + `--mmap`.
- Qwen2.5-1.5B-Instruct-Q4_K_M.gguf (~1.0 GB, `-c 2048`) — Tier Light.
- Qwen2.5-3B-Instruct-Q4_K_M.gguf (~1.9 GB, `-c 4096`) — Tier Pro.
- < 6 GB RAM (Tier CloudOnly): local models blocked —
  "Qurilmangiz lokal modellarni ko‘tara olmaydi. Iltimos, Cloud API kaliti
  kiriting."

## State

Dependency-light: one `ChangeNotifier` (`lib/state/app_state.dart`),
no state-management framework.

## Tests

```bash
flutter analyze
flutter test
```

`test/inkflow_test.dart` covers: tier boundaries, model lock logic,
llama.cpp flags, mock hardware, FFI unavailability (honest false),
and widget tests for all four screens (tier lock, exact CloudOnly
message, warning banner, mode switch, tools list).

## Known gaps

- The Rust cdylib (`libinkflow.so`) is not built yet — FFI is a
  contract, verified only as "unavailable, falls back cleanly".
- `flutter build apk` has not been run in this VM (no Android SDK);
  the APK is built by GitHub Actions (see `../.github/workflows/`).
- App icons are the default Flutter placeholders; replace
  `android/app/src/main/res/` and `ios/Runner/Assets.xcassets/` icons
  before release.
