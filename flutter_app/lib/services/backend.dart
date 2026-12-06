import 'dart:convert';
import 'dart:io';

import '../ffi/inkflow_ffi.dart';
import '../models/models.dart';

/// Common contract for every way the UI can reach the Rust core.
///
/// Implementations, in preference order (see [InkflowService]):
///   1. [FfiBackend]  — cdylib via dart:ffi (fast, in-process).
///   2. [CliBackend]  — the `inkflow` CLI binary as a subprocess.
///   3. [MockBackend] — clearly-labelled demo data, UI only.
abstract class InkflowBackend {
  Future<HardwareInfo> getHardware();

  Future<String> handwrite({
    required String text,
    required NotebookStyle style,
    required PenColor pen,
    required int fontStyle,
    required bool cleanWhite,
    required String outPath,
  });

  /// Runs one tool of the agent pipeline. [args] are CLI-style key/value
  /// pairs (e.g. {'input': '...', 'pages': '14..18'}).
  /// Returns a short human-readable result line.
  Future<String> runTool(String toolId, Map<String, String> args);
}

/// Where the data the UI shows actually comes from. Shown in the UI so the
/// user always knows whether they see real hardware data or demo data.
enum BackendSource { ffi, cli, mock }

extension BackendSourceLabel on BackendSource {
  String get label {
    switch (this) {
      case BackendSource.ffi:
        return 'Rust FFI';
      case BackendSource.cli:
        return 'Rust CLI';
      case BackendSource.mock:
        return 'Demo data';
    }
  }
}

/// Detects the best available backend. Never throws: on any failure it
/// degrades to [MockBackend] so the UI stays usable and testable.
class InkflowService {
  InkflowService({required this.backend, required this.source});

  static Future<InkflowService> detect() async {
    if (InkflowFfi.isAvailable) {
      try {
        final ffi = InkflowFfi.tryLoad();
        return InkflowService(
          backend: FfiBackend(ffi),
          source: BackendSource.ffi,
        );
      } catch (_) {
        // Fall through to CLI, then demo.
      }
    }
    final cli = await CliBackend.tryDetect();
    if (cli != null) {
      return InkflowService(backend: cli, source: BackendSource.cli);
    }
    return InkflowService(backend: MockBackend(), source: BackendSource.mock);
  }

  /// Test / widget-test constructor.
  factory InkflowService.forTest(InkflowBackend backend) =>
      InkflowService(backend: backend, source: BackendSource.mock);

  final InkflowBackend backend;
  final BackendSource source;

  bool get isDemo => source == BackendSource.mock;
}

/// In-process backend: the Rust core compiled as a cdylib, called through
/// dart:ffi. Only constructed after [InkflowFfi.isAvailable] is true.
class FfiBackend implements InkflowBackend {
  FfiBackend(this._ffi);

  final InkflowFfi _ffi;

  @override
  Future<HardwareInfo> getHardware() async =>
      HardwareInfo.fromJson(_ffi.hardwareJson());

  @override
  Future<String> handwrite({
    required String text,
    required NotebookStyle style,
    required PenColor pen,
    required int fontStyle,
    required bool cleanWhite,
    required String outPath,
  }) async {
    _ffi.handwrite(
      text: text,
      style: style.cliArg,
      pen: pen.cliArg,
      fontStyle: fontStyle == 0 ? 'random' : fontStyle.toString(),
      cleanWhite: cleanWhite,
      outPath: outPath,
    );
    return outPath;
  }

  @override
  Future<String> runTool(String toolId, Map<String, String> args) async {
    // The cdylib exposes hardware + handwriting today; the remaining tools
    // go through the CLI binary. Report that honestly instead of faking it.
    throw UnsupportedError(
      'Tool $toolId is not exposed over FFI yet — use the CLI backend.',
    );
  }
}

/// Process-based backend: invokes the `inkflow` CLI binary.
///
/// CLI contract (Rust core):
///   inkflow hardware --json
///   inkflow handwrite --text ... --style lined|grid|plain
///           --pen blue|black --font-style 1|...|10|random [--clean-white]
///           --out `<path>`
///   inkflow pdf-split --input `<pdf>` --pages 14..18 --out `<pdf>`
///   inkflow pdf-merge --inputs `<a,b>` --out `<pdf>`
///   inkflow pdf-compress --input `<pdf>` --out `<pdf>`
///   inkflow scan --input `<img>` --out `<img>`
///   inkflow docx --title ... --author ... --sections "H:body;H:body" --out `<docx>`
///   inkflow pptx --title ... --slides "T|body;T|body" --out `<pptx>`
///   inkflow agent --mode verbatim|grounded --pages-text `<file>` --prompt ...
///           --backend local|cloud --local-url http://127.0.0.1:8080
///   inkflow quiz --text `<text-file>` --count 5 --out `<json>`
class CliBackend implements InkflowBackend {
  CliBackend({this.executable = 'inkflow'});

  /// Returns a working CLI backend, or null when the binary is absent or
  /// `hardware --json` does not produce parseable output.
  static Future<CliBackend?> tryDetect() async {
    try {
      final backend = CliBackend();
      await backend.getHardware().timeout(const Duration(seconds: 10));
      return backend;
    } catch (_) {
      return null;
    }
  }

  final String executable;

  Future<ProcessResult> _run(List<String> args) =>
      Process.run(executable, args).timeout(const Duration(seconds: 120));

  @override
  Future<HardwareInfo> getHardware() async {
    final result = await _run(<String>['hardware', '--json']);
    if (result.exitCode != 0) {
      throw StateError('inkflow hardware failed: ${result.stderr}');
    }
    final json = jsonDecode(result.stdout as String) as Map<String, dynamic>;
    return HardwareInfo.fromJson(json);
  }

  @override
  Future<String> handwrite({
    required String text,
    required NotebookStyle style,
    required PenColor pen,
    required int fontStyle,
    required bool cleanWhite,
    required String outPath,
  }) async {
    final args = <String>[
      'handwrite',
      '--text',
      text,
      '--style',
      style.cliArg,
      '--pen',
      pen.cliArg,
      '--font-style',
      fontStyle == 0 ? 'random' : fontStyle.toString(),
      '--out',
      outPath,
    ];
    if (cleanWhite) {
      args.add('--clean-white');
    }
    final result = await _run(args);
    if (result.exitCode != 0) {
      throw StateError('inkflow handwrite failed: ${result.stderr}');
    }
    return outPath;
  }

  @override
  Future<String> runTool(String toolId, Map<String, String> args) async {
    final cliArgs = _toolToCliArgs(toolId, args);
    final result = await _run(cliArgs);
    if (result.exitCode != 0) {
      throw StateError('inkflow $toolId failed: ${result.stderr}');
    }
    final out = (result.stdout as String).trim();
    return out.isEmpty ? 'OK' : out.split('\n').last;
  }

  static List<String> _toolToCliArgs(String toolId, Map<String, String> args) {
    switch (toolId) {
      case 'extract_pages':
        return <String>[
          'pdf-split',
          '--input',
          args['input'] ?? '',
          '--pages',
          args['pages'] ?? '1..1',
          '--out',
          args['out'] ?? 'pages.pdf',
        ];
      case 'render_handwriting':
        return <String>[
          'handwrite',
          '--text',
          args['text'] ?? '',
          '--style',
          args['style'] ?? 'lined',
          '--pen',
          args['pen'] ?? 'blue',
          '--out',
          args['out'] ?? 'notebook.png',
        ];
      case 'build_docx':
        return <String>[
          'docx',
          '--title',
          args['title'] ?? 'Referat',
          '--author',
          args['author'] ?? '',
          '--sections',
          args['sections'] ?? 'Kirish:Matn;Xulosa:Xulosa',
          '--out',
          args['out'] ?? 'referat.docx',
        ];
      case 'build_pptx':
        return <String>[
          'pptx',
          '--title',
          args['title'] ?? 'Taqdimot',
          '--slides',
          args['slides'] ?? 'Kirish|Taqdimot mavzusi;Xulosa|Xulosa',
          '--out',
          args['out'] ?? 'taqdimot.pptx',
        ];
      case 'compress_pdf':
        return <String>[
          'pdf-compress',
          '--input',
          args['input'] ?? '',
          '--out',
          args['out'] ?? 'compressed.pdf',
        ];
      case 'generate_quiz':
        // Real CLI: quiz --text <text-file> --count <n> --out <json>.
        return <String>[
          'quiz',
          '--text',
          args['text'] ?? args['input'] ?? '',
          '--count',
          args['count'] ?? '5',
          '--out',
          args['out'] ?? 'quiz.json',
        ];
      case 'agent':
        return <String>[
          'agent',
          '--mode',
          args['mode'] ?? 'verbatim',
          '--pages-text',
          args['pages-text'] ?? '',
          '--prompt',
          args['prompt'] ?? '',
          '--backend',
          args['backend'] ?? 'local',
          '--local-url',
          args['local-url'] ?? 'http://127.0.0.1:8080',
          '--out-dir',
          args['out-dir'] ?? 'agent-out',
        ];
      case 'pdf_split':
        return <String>[
          'pdf-split',
          '--input',
          args['input'] ?? '',
          '--pages',
          args['pages'] ?? '1..1',
          '--out',
          args['out'] ?? 'pages.pdf',
        ];
      case 'pdf_merge':
        return <String>[
          'pdf-merge',
          '--inputs',
          args['inputs'] ?? '',
          '--out',
          args['out'] ?? 'merged.pdf',
        ];
      case 'pdf_compress':
        return <String>[
          'pdf-compress',
          '--input',
          args['input'] ?? '',
          '--out',
          args['out'] ?? 'compressed.pdf',
        ];
      case 'scan':
        return <String>[
          'scan',
          '--input',
          args['input'] ?? '',
          '--out',
          args['out'] ?? 'scan.png',
        ];
      case 'pdf_from_images':
        return <String>[
          'pdf-from-images',
          '--inputs',
          args['inputs'] ?? '',
          '--out',
          args['out'] ?? 'notebook.pdf',
        ];
      default:
        throw ArgumentError('Unknown tool: $toolId');
    }
  }
}

/// Demo backend: deterministic fake data so the UI is fully usable and
/// testable when neither the cdylib nor the CLI binary is available.
/// The UI always labels this source as "Demo data".
class MockBackend implements InkflowBackend {
  MockBackend({this.demoRamGb = 8.0, this.demoCpuCores = 8});

  /// 8 GB by default: Tier Light, so the 3B model shows its lock state.
  final double demoRamGb;
  final int demoCpuCores;

  @override
  Future<HardwareInfo> getHardware() async => HardwareInfo(
    ramTotalGb: demoRamGb,
    ramAvailableGb: demoRamGb * 0.4,
    cpuCores: demoCpuCores,
    cpuModel: 'Demo CPU (8 cores)',
  );

  @override
  Future<String> handwrite({
    required String text,
    required NotebookStyle style,
    required PenColor pen,
    required int fontStyle,
    required bool cleanWhite,
    required String outPath,
  }) async {
    // No real render in demo mode; the live preview is drawn by the UI.
    await Future<void>.delayed(const Duration(milliseconds: 300));
    return outPath;
  }

  @override
  Future<String> runTool(String toolId, Map<String, String> args) async {
    await Future<void>.delayed(const Duration(milliseconds: 400));
    return 'OK (demo) — $toolId';
  }
}
