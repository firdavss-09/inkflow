import 'package:flutter/material.dart';

import '../models/models.dart';
import '../services/backend.dart';

/// App state. Dependency-light: a single [ChangeNotifier], no framework.
class AppState extends ChangeNotifier {
  AppState({required this.service});

  final InkflowService service;

  // --- Theme ---------------------------------------------------------------
  ThemeMode themeMode = ThemeMode.system;

  void toggleTheme() {
    themeMode = themeMode == ThemeMode.dark ? ThemeMode.light : ThemeMode.dark;
    notifyListeners();
  }

  // --- Hardware ------------------------------------------------------------
  HardwareInfo? hardware;
  bool hardwareLoading = false;
  String? hardwareError;
  String? selectedModelId;

  Future<void> loadHardware() async {
    hardwareLoading = true;
    hardwareError = null;
    notifyListeners();
    try {
      hardware = await service.backend.getHardware();
    } catch (e) {
      hardwareError = e.toString();
    } finally {
      hardwareLoading = false;
      notifyListeners();
    }
  }

  void selectModel(String id) {
    selectedModelId = id;
    notifyListeners();
  }

  // --- Agent chat ----------------------------------------------------------
  AgentMode mode = AgentMode.verbatim;
  BackendKind backendKind = BackendKind.local;
  String localEndpoint = 'http://127.0.0.1:8080';
  String apiKey = '';
  final List<ChatMessage> messages = <ChatMessage>[
    const ChatMessage(
      text:
          'Salom. PDF sahifalarini tanlang, men ularni daftarga yozaman, '
          'referat (.docx) va taqdimot (.pptx) tayyorlayman.',
      isUser: false,
    ),
  ];
  List<ToolStep> steps = agentToolPipeline
      .map((t) => ToolStep(id: t.id, label: t.label))
      .toList();
  bool agentRunning = false;

  void setMode(AgentMode value) {
    mode = value;
    notifyListeners();
  }

  void setBackendKind(BackendKind value) {
    backendKind = value;
    notifyListeners();
  }

  void setLocalEndpoint(String value) {
    localEndpoint = value;
    notifyListeners();
  }

  void setApiKey(String value) {
    apiKey = value;
    notifyListeners();
  }

  /// Runs the agent pipeline step by step, updating [steps] live.
  /// In demo mode each tool is a fast stub; with the CLI backend each tool
  /// really runs the Rust core.
  Future<void> sendPrompt(String prompt) async {
    final text = prompt.trim();
    if (text.isEmpty || agentRunning) {
      return;
    }
    messages.add(ChatMessage(text: text, isUser: true));
    agentRunning = true;
    steps = agentToolPipeline
        .map((t) => ToolStep(id: t.id, label: t.label))
        .toList();
    notifyListeners();
    try {
      for (final step in steps) {
        step.status = ToolStepStatus.running;
        notifyListeners();
        try {
          await service.backend.runTool(step.id, <String, String>{
            'text': text,
            'title': text,
            'input': 'input.pdf',
            'pages': '1..1',
          });
          step.status = ToolStepStatus.done;
        } catch (_) {
          step.status = ToolStepStatus.failed;
        }
        notifyListeners();
      }
      final failed = steps
          .where((s) => s.status == ToolStepStatus.failed)
          .length;
      messages.add(
        ChatMessage(
          text: failed == 0
              ? 'Tayyor. Rejim: ${mode.label}. '
                    '6 ta vosita ketma-ket bajarildi — daftar rasmi, '
                    '.docx referat, .pptx taqdimot, siqilgan PDF va test '
                    'tayyorlandi.'
              : 'Tugadi, lekin $failed ta qadam xato berdi. '
                    'Qaytadan urinib ko‘ring.',
          isUser: false,
        ),
      );
    } finally {
      agentRunning = false;
      notifyListeners();
    }
  }

  // --- Handwriting ---------------------------------------------------------
  String hwText = 'Assalomu alaykum.\nBu mening daftarim.';
  NotebookStyle hwStyle = NotebookStyle.lined;
  PenColor hwPen = PenColor.blue;
  /// 0 = Random style, 1-10 = the style in [handwritingStyleNames].
  int hwFontStyle = 1;
  /// Clean white page: ink only, for printing on real notebook paper.
  bool hwCleanWhite = false;
  String? hwOutputPath;
  String? hwStatus;
  bool hwGenerating = false;

  void setHwText(String value) {
    hwText = value;
    notifyListeners();
  }

  void setHwStyle(NotebookStyle value) {
    hwStyle = value;
    notifyListeners();
  }

  void setHwPen(PenColor value) {
    hwPen = value;
    notifyListeners();
  }

  void setHwFontStyle(int value) {
    hwFontStyle = value.clamp(0, 10);
    notifyListeners();
  }

  void setHwCleanWhite(bool value) {
    hwCleanWhite = value;
    notifyListeners();
  }

  Future<void> generateHandwriting() async {
    if (hwGenerating || hwText.trim().isEmpty) {
      return;
    }
    hwGenerating = true;
    hwStatus = null;
    notifyListeners();
    try {
      final out = await service.backend.handwrite(
        text: hwText,
        style: hwStyle,
        pen: hwPen,
        fontStyle: hwFontStyle,
        cleanWhite: hwCleanWhite,
        outPath: 'notebook.png',
      );
      hwOutputPath = out;
      hwStatus = service.isDemo
          ? 'Demo rejim: rasm chizilmadi, faqat jonli oldindan ko‘rish '
                'mavjud. Haqiqiy PNG uchun Rust core kerak.'
          : 'Saqlandi: $out';
    } catch (e) {
      hwStatus = 'Xato: $e';
    } finally {
      hwGenerating = false;
      notifyListeners();
    }
  }

  // --- Document tools ------------------------------------------------------
  String toolInput = 'input.pdf';
  String toolPages = '14..18';
  String docxTitle = 'Referat mavzusi';
  String docxAuthor = '';
  String docxSections =
      'Kirish:Bu referatning kirish qismi.;'
      'Asosiy qism:Referatning asosiy mazmuni.;'
      'Xulosa:Xulosa va natijalar.';
  String pptxTitle = 'Taqdimot mavzusi';
  String pptxSlides =
      'Kirish|Taqdimot mavzusi va maqsadi;'
      'Asosiy qism|Asosiy mazmun va dalillar;'
      'Xulosa|Xulosa va savollar';
  final Map<String, String> toolResults = <String, String>{};
  final Set<String> toolsRunning = <String>{};

  void setToolInput(String value) {
    toolInput = value;
    notifyListeners();
  }

  void setToolPages(String value) {
    toolPages = value;
    notifyListeners();
  }

  void setDocxTitle(String value) {
    docxTitle = value;
    notifyListeners();
  }

  void setDocxAuthor(String value) {
    docxAuthor = value;
    notifyListeners();
  }

  void setDocxSections(String value) {
    docxSections = value;
    notifyListeners();
  }

  void setPptxTitle(String value) {
    pptxTitle = value;
    notifyListeners();
  }

  void setPptxSlides(String value) {
    pptxSlides = value;
    notifyListeners();
  }

  Future<void> runTool(String toolId) async {
    if (toolsRunning.contains(toolId)) {
      return;
    }
    toolsRunning.add(toolId);
    toolResults.remove(toolId);
    notifyListeners();
    try {
      final result = await service.backend.runTool(toolId, <String, String>{
        'input': toolInput,
        'pages': toolPages,
        'title': toolId == 'build_pptx' ? pptxTitle : docxTitle,
        'author': docxAuthor,
        'sections': docxSections,
        'slides': pptxSlides,
        'text': toolInput,
        'inputs': toolInput,
        'out': _defaultOut(toolId),
      });
      toolResults[toolId] = result;
    } catch (e) {
      toolResults[toolId] = 'Xato: $e';
    } finally {
      toolsRunning.remove(toolId);
      notifyListeners();
    }
  }

  static String _defaultOut(String toolId) {
    switch (toolId) {
      case 'pdf_split':
        return 'pages.pdf';
      case 'pdf_merge':
        return 'merged.pdf';
      case 'pdf_compress':
        return 'compressed.pdf';
      case 'scan':
        return 'scan.png';
      case 'build_docx':
        return 'referat.docx';
      case 'build_pptx':
        return 'taqdimot.pptx';
      case 'generate_quiz':
        return 'quiz.json';
      case 'pdf_from_images':
        return 'notebook.pdf';
      default:
        return 'output.bin';
    }
  }
}
