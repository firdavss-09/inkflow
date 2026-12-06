/// Domain models for Inkflow. Pure Dart — no Flutter dependency, so the
/// tier/lock logic is unit-testable without pumping widgets.
library;

/// Device capability tier, decided by the Rust hardware profiler
/// (`inkflow hardware --json`) from total RAM.
enum Tier {
  /// < 6 GB RAM: local models are blocked, Cloud API only.
  cloudOnly,

  /// 6–12 GB RAM: only the 1.5B model.
  light,

  /// 12+ GB RAM: 1.5B and 3B models.
  pro,
}

extension TierLabel on Tier {
  String get label {
    switch (this) {
      case Tier.cloudOnly:
        return 'CloudOnly';
      case Tier.light:
        return 'Light';
      case Tier.pro:
        return 'Pro';
    }
  }

  String get description {
    switch (this) {
      case Tier.cloudOnly:
        return 'Qurilmangiz lokal modellarni ko‘tara olmaydi. '
            'Iltimos, Cloud API kaliti kiriting.';
      case Tier.light:
        return 'Faqat yengil lokal model (Qwen2.5-1.5B) ochiq. '
            'Og‘ir modellar qulflangan.';
      case Tier.pro:
        return 'Barcha lokal modellar ochiq (Qwen2.5-1.5B va 3B).';
    }
  }
}

/// RAM (GB) -> tier. Boundaries per spec: <6 CloudOnly, 6–12 Light, 12+ Pro.
/// (The 8–12 GB band is not named in the spec; it is Light — only the 1.5B
/// model is safe there.)
Tier tierForRamGb(double ramGb) {
  if (ramGb < 6) {
    return Tier.cloudOnly;
  }
  if (ramGb < 12) {
    return Tier.light;
  }
  return Tier.pro;
}

class HardwareInfo {
  HardwareInfo({
    required this.ramTotalGb,
    this.ramAvailableGb,
    required this.cpuCores,
    this.cpuModel,
    Tier? tierOverride,
  }) : tier = tierOverride ?? tierForRamGb(ramTotalGb);

  factory HardwareInfo.fromJson(Map<String, dynamic> json) {
    // Real Rust core shape (inkflow hardware --json):
    // {"tier": "Light", "total_ram_gb": 7.75, "total_ram_bytes": ...,
    //  "cpu_cores": 4, "allowed_models": [...], "blocked_models": [...]}
    // Older contract keys (ram_total_gb / ram_total_bytes) are also accepted.
    final ramGb =
        (json['total_ram_gb'] as num?)?.toDouble() ??
        (json['ram_total_gb'] as num?)?.toDouble();
    final ramBytes =
        (json['total_ram_bytes'] as num?)?.toDouble() ??
        (json['ram_total_bytes'] as num?)?.toDouble();
    final total = ramGb ?? (ramBytes != null ? ramBytes / 1073741824.0 : 0);
    final tierRaw = (json['tier'] as String?)?.toLowerCase();
    final tier = tierRaw == null
        ? null
        : tierRaw.contains('cloud')
        ? Tier.cloudOnly
        : tierRaw.contains('pro')
        ? Tier.pro
        : Tier.light;
    return HardwareInfo(
      ramTotalGb: total,
      ramAvailableGb:
          (json['ram_available_gb'] as num?)?.toDouble() ??
          (json['available_ram_gb'] as num?)?.toDouble(),
      cpuCores: (json['cpu_cores'] as num?)?.toInt() ?? 0,
      cpuModel: json['cpu_model'] as String?,
      tierOverride: tier,
    );
  }

  final double ramTotalGb;
  final double? ramAvailableGb;
  final int cpuCores;
  final String? cpuModel;
  final Tier tier;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'ram_total_gb': ramTotalGb,
    'ram_available_gb': ramAvailableGb,
    'cpu_cores': cpuCores,
    'cpu_model': cpuModel,
    'tier': tier.label,
  };
}

/// One local GGUF model. Mobile gold standard only:
/// llama.cpp + GGUF Q4_K_M + KV-Cache q8_0 (-ctk q8_0 -ctv q8_0) + mmap.
class ModelInfo {
  const ModelInfo({
    required this.id,
    required this.fileName,
    required this.sizeGb,
    required this.context,
    required this.minTier,
  });

  final String id;
  final String fileName;
  final double sizeGb;
  final int context;
  final Tier minTier;

  String get sizeLabel => '${sizeGb.toStringAsFixed(1)} GB';

  /// Exact llama.cpp launch flags for this model.
  String get llamaFlags => '-c $context -ctk q8_0 -ctv q8_0 --mmap';

  bool unlockedFor(Tier tier) => tier.index >= minTier.index;
}

const List<ModelInfo> localModels = <ModelInfo>[
  ModelInfo(
    id: 'qwen2.5-1.5b',
    fileName: 'Qwen2.5-1.5B-Instruct-Q4_K_M.gguf',
    sizeGb: 1.0,
    context: 2048,
    minTier: Tier.light,
  ),
  ModelInfo(
    id: 'qwen2.5-3b',
    fileName: 'Qwen2.5-3B-Instruct-Q4_K_M.gguf',
    sizeGb: 1.9,
    context: 4096,
    minTier: Tier.pro,
  ),
];

enum AgentMode { verbatim, groundedSummary }

extension AgentModeLabel on AgentMode {
  String get label {
    switch (this) {
      case AgentMode.verbatim:
        return 'Verbatim';
      case AgentMode.groundedSummary:
        return 'Grounded Summary';
    }
  }

  String get description {
    switch (this) {
      case AgentMode.verbatim:
        return '0% AI to‘qima — PDF sahifalari o‘zgartirmay daftarga yoziladi.';
      case AgentMode.groundedSummary:
        return 'AI faqat tanlangan sahifalar matnini oladi. '
            'Tashqaridan fakt qo‘shish taqiqlanadi.';
    }
  }

  String get cliArg {
    switch (this) {
      case AgentMode.verbatim:
        return 'verbatim';
      case AgentMode.groundedSummary:
        return 'grounded';
    }
  }
}

enum BackendKind { local, cloud }

extension BackendKindLabel on BackendKind {
  String get label {
    switch (this) {
      case BackendKind.local:
        return 'Local (llama.cpp)';
      case BackendKind.cloud:
        return 'Cloud API';
    }
  }
}

enum ToolStepStatus { pending, running, done, failed }

class ToolStep {
  ToolStep({required this.id, required this.label})
    : status = ToolStepStatus.pending;

  final String id;
  final String label;
  ToolStepStatus status;
}

/// The six tools the agent can call, in pipeline order.
const List<({String id, String label})> agentToolPipeline = [
  (id: 'extract_pages', label: 'extract_pages'),
  (id: 'render_handwriting', label: 'render_handwriting'),
  (id: 'build_docx', label: 'build_docx'),
  (id: 'build_pptx', label: 'build_pptx'),
  (id: 'compress_pdf', label: 'compress_pdf'),
  (id: 'generate_quiz', label: 'generate_quiz'),
];

class ChatMessage {
  const ChatMessage({required this.text, required this.isUser});

  final String text;
  final bool isUser;
}

enum NotebookStyle { lined, grid, plain }

extension NotebookStyleLabel on NotebookStyle {
  String get label {
    switch (this) {
      case NotebookStyle.lined:
        return 'Chiziqli';
      case NotebookStyle.grid:
        return 'Katakli';
      case NotebookStyle.plain:
        return 'Oq';
    }
  }

  String get cliArg {
    switch (this) {
      case NotebookStyle.lined:
        return 'lined';
      case NotebookStyle.grid:
        return 'grid';
      case NotebookStyle.plain:
        return 'plain';
    }
  }
}

enum PenColor { blue, black }

extension PenColorLabel on PenColor {
  String get label {
    switch (this) {
      case PenColor.blue:
        return 'Ko‘k ruchka';
      case PenColor.black:
        return 'Qora ruchka';
    }
  }

  String get cliArg {
    switch (this) {
      case PenColor.blue:
        return 'blue';
      case PenColor.black:
        return 'black';
    }
  }
}

/// The 10 handwriting styles (v0.2.0), in the same order as the Rust core
/// registry: 1 Caveat, 2 Kalam, 3 Bad Script, 4 Marck Script, 5 Neucha,
/// 6 Pangolin, 7 Patrick Hand, 8 Handlee, 9 Bellota, 10 Shantell Sans.
/// Style 0 means Random (seeded in the Rust core).
const List<String> handwritingStyleNames = <String>[
  'Caveat',
  'Kalam',
  'Bad Script',
  'Marck Script',
  'Neucha',
  'Pangolin',
  'Patrick Hand',
  'Handlee',
  'Bellota',
  'Shantell Sans',
];

/// Quick language / script check samples for the Handwriting Studio.
/// Each fills the text field so the user can see that script render.
const List<(String, String)> handwritingSamples = <(String, String)>[
  ('O‘zbek', 'Assalomu alaykum! O‘zbek tili g‘alaba qozonadi.'),
  ('Русский', 'Привет, мир! Это тестовая запись на русском языке.'),
  ('Қазақша', 'Сәлем, әлем! Қазақ тілі: ә, ғ, қ, ң, ө, ұ, ү, һ, і.'),
  ('العربية', 'السلام عليكم، هذا اختبار للخط العربي.'),
  ('हिन्दी', 'नमस्ते दुनिया, यह हिंदी में एक परीक्षण है।'),
  ('한국어', '안녕하세요, 이것은 한국어 테스트입니다.'),
  ('日本語', 'こんにちは、これは日本語のテストです。漢字も書けます。'),
];

/// The honest warning shown on EVERY handwriting generation, in the UI and
/// in the image metadata (Rust core).
const String handwritingWarning =
    'Diqqat! Bu tasvir faqat raqamli yuborish (Telegram/LMS) uchun. '
    'Printerdan chiqarsangiz yoki kserokopiya qilsangiz, qog‘oz soyasi '
    'sababli darrov bilinib qoladi.';

/// Exact lock message for weak devices (spec wording).
const String cloudOnlyMessage =
    'Qurilmangiz lokal modellarni ko‘tara olmaydi. '
    'Iltimos, Cloud API kaliti kiriting.';
