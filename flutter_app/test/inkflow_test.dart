import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:inkflow/ffi/inkflow_ffi.dart';
import 'package:inkflow/main.dart';
import 'package:inkflow/models/models.dart';
import 'package:inkflow/services/backend.dart';
import 'package:inkflow/state/app_state.dart';

Future<AppState> _pumpableState({double demoRamGb = 8.0}) async {
  final state = AppState(
    service: InkflowService.forTest(MockBackend(demoRamGb: demoRamGb)),
  );
  await state.loadHardware();
  return state;
}

void main() {
  group('tierForRamGb', () {
    test('below 6 GB is CloudOnly', () {
      expect(tierForRamGb(4.0), Tier.cloudOnly);
      expect(tierForRamGb(5.9), Tier.cloudOnly);
    });

    test('6 GB is Light', () {
      expect(tierForRamGb(6.0), Tier.light);
    });

    test('8 GB is Light', () {
      expect(tierForRamGb(8.0), Tier.light);
    });

    test('12 GB is Pro', () {
      expect(tierForRamGb(12.0), Tier.pro);
      expect(tierForRamGb(16.0), Tier.pro);
    });
  });

  group('model locks', () {
    test('1.5B unlocked on Light, 3B locked on Light', () {
      const oneFive = ModelInfo(
        id: 'qwen2.5-1.5b',
        fileName: 'Qwen2.5-1.5B-Instruct-Q4_K_M.gguf',
        sizeGb: 1.0,
        context: 2048,
        minTier: Tier.light,
      );
      const three = ModelInfo(
        id: 'qwen2.5-3b',
        fileName: 'Qwen2.5-3B-Instruct-Q4_K_M.gguf',
        sizeGb: 1.9,
        context: 4096,
        minTier: Tier.pro,
      );
      expect(oneFive.unlockedFor(Tier.light), isTrue);
      expect(three.unlockedFor(Tier.light), isFalse);
      expect(three.unlockedFor(Tier.pro), isTrue);
      expect(oneFive.unlockedFor(Tier.cloudOnly), isFalse);
    });

    test('llama flags use q8_0 KV cache and mmap', () {
      expect(
        localModels.first.llamaFlags,
        '-c 2048 -ctk q8_0 -ctv q8_0 --mmap',
      );
      expect(localModels.last.llamaFlags, '-c 4096 -ctk q8_0 -ctv q8_0 --mmap');
    });
  });

  group('hardware JSON (real Rust core shape)', () {
    test('parses total_ram_gb / tier / cpu_cores', () {
      final hw = HardwareInfo.fromJson(<String, dynamic>{
        'tier': 'Light',
        'total_ram_gb': 7.75,
        'total_ram_bytes': 8319602688,
        'cpu_cores': 4,
        'allowed_models': <dynamic>[],
        'blocked_models': <dynamic>['Qwen2.5-3B-Instruct-Q4_K_M.gguf'],
      });
      expect(hw.tier, Tier.light);
      expect(hw.ramTotalGb, 7.75);
      expect(hw.cpuCores, 4);
      expect(hw.ramAvailableGb, isNull);
      expect(hw.cpuModel, isNull);
    });

    test('tier string wins over RAM when present', () {
      final hw = HardwareInfo.fromJson(<String, dynamic>{
        'tier': 'Pro',
        'total_ram_gb': 7.75,
        'cpu_cores': 4,
      });
      expect(hw.tier, Tier.pro);
    });
  });

  group('mock backend', () {
    test('8 GB demo hardware reports Tier Light', () async {
      final hw = await MockBackend(demoRamGb: 8.0).getHardware();
      expect(hw.tier, Tier.light);
      expect(hw.ramTotalGb, 8.0);
      expect(hw.cpuCores, 8);
    });
  });

  group('FFI', () {
    test('cdylib is not available in the test env (no fake claim)', () {
      // No libinkflow.so exists here; isAvailable must be false, not throw.
      expect(InkflowFfi.isAvailable, isFalse);
    });
  });

  group('widget: hardware screen', () {
    testWidgets('3B model is locked on a Light (8 GB) device', (tester) async {
      final state = await _pumpableState(demoRamGb: 8.0);
      await tester.pumpWidget(InkflowApp(state: state));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Models'));
      await tester.pumpAndSettle();

      // ListView builds lazily: scroll each card into view before asserting.
      await tester.scrollUntilVisible(
        find.text('Qwen2.5-3B-Instruct-Q4_K_M.gguf'),
        300,
      );
      expect(find.text('Qwen2.5-3B-Instruct-Q4_K_M.gguf'), findsOneWidget);
      expect(find.text('Qwen2.5-1.5B-Instruct-Q4_K_M.gguf'), findsOneWidget);
      // The 3B card shows its lock state; the 1.5B card offers selection.
      expect(find.byIcon(Icons.lock_outlined), findsWidgets);
      expect(find.text('Tanlash'), findsOneWidget);
      expect(find.text('8.0 GB'), findsWidgets);
    });

    testWidgets('CloudOnly device shows the exact lock message', (
      tester,
    ) async {
      final state = await _pumpableState(demoRamGb: 4.0);
      await tester.pumpWidget(InkflowApp(state: state));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Models'));
      await tester.pumpAndSettle();

      expect(find.text(cloudOnlyMessage), findsWidgets);
      expect(find.text('Tanlash'), findsNothing);
    });
  });

  group('widget: handwriting screen', () {
    testWidgets('warning banner is present on every generation', (
      tester,
    ) async {
      final state = await _pumpableState();
      await tester.pumpWidget(InkflowApp(state: state));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Handwriting'));
      await tester.pumpAndSettle();

      expect(find.text(handwritingWarning), findsWidgets);
      // v0.2.0 controls: style picker, language samples, clean-white.
      // ListView builds lazily: scroll each card into view before asserting.
      await tester.scrollUntilVisible(
        find.text('Xusnixat uslubi'),
        300,
        scrollable: find.byType(Scrollable).first,
      );
      expect(find.text('Xusnixat uslubi'), findsOneWidget);
      expect(find.text('Tasodifiy'), findsOneWidget);
      expect(find.text('Caveat (1)'), findsOneWidget);
      expect(find.text('Shantell Sans (10)'), findsOneWidget);
      await tester.scrollUntilVisible(
        find.text('Til / Namuna'),
        300,
        scrollable: find.byType(Scrollable).first,
      );
      expect(find.text('Til / Namuna'), findsOneWidget);
      expect(find.text('O‘zbek'), findsOneWidget);
      expect(find.text('日本語'), findsOneWidget);
      // Tapping a language sample fills the text field.
      await tester.tap(find.text('Қазақша'));
      await tester.pumpAndSettle();
      await tester.scrollUntilVisible(
        find.text('Matn'),
        -300,
        scrollable: find.byType(Scrollable).first,
      );
      final field = tester.widget<TextField>(find.byType(TextField).first);
      expect(field.controller?.text, contains('Қазақ тілі'));
      await tester.scrollUntilVisible(
        find.text('Oq (toza) rejim'),
        300,
        scrollable: find.byType(Scrollable).first,
      );
      expect(find.text('Oq (toza) rejim'), findsOneWidget);
      await tester.scrollUntilVisible(
        find.text('Jonli oldindan ko‘rish'),
        300,
        scrollable: find.byType(Scrollable).first,
      );
      expect(find.text('Jonli oldindan ko‘rish'), findsOneWidget);
      await tester.scrollUntilVisible(
        find.text('Chiziqli'),
        -300,
        scrollable: find.byType(Scrollable).first,
      );
      expect(find.text('Chiziqli'), findsOneWidget);
      await tester.scrollUntilVisible(
        find.text('Ko‘k ruchka'),
        300,
        scrollable: find.byType(Scrollable).first,
      );
      expect(find.text('Ko‘k ruchka'), findsOneWidget);
    });
  });

  group('widget: chat screen', () {
    testWidgets('mode switch Verbatim / Grounded Summary works', (
      tester,
    ) async {
      final state = await _pumpableState();
      await tester.pumpWidget(InkflowApp(state: state));
      await tester.pumpAndSettle();

      expect(state.mode, AgentMode.verbatim);
      await tester.tap(find.text('Grounded Summary'));
      await tester.pumpAndSettle();
      expect(state.mode, AgentMode.groundedSummary);

      expect(find.text('Local (llama.cpp)'), findsOneWidget);
      expect(find.text('Cloud API'), findsOneWidget);
      await tester.tap(find.text('Cloud API'));
      await tester.pumpAndSettle();
      expect(state.backendKind, BackendKind.cloud);
      expect(find.textContaining('Cloud API kaliti'), findsOneWidget);
    });
  });

  group('widget: tools screen', () {
    testWidgets('all eight document tools are listed', (tester) async {
      final state = await _pumpableState();
      await tester.pumpWidget(InkflowApp(state: state));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Tools'));
      await tester.pumpAndSettle();

      const toolTitles = <String>[
        'PDF Split — sahifalarni ajratish',
        'PDF Merge — birlashtirish',
        'PDF Compress — siqish',
        'Scan Filter — skaner',
        'PDF from Images — rasmlardan PDF',
        'Build .docx — Referat',
        'Build .pptx — Taqdimot',
        'Generate Quiz — Test',
      ];
      for (final title in toolTitles) {
        await tester.scrollUntilVisible(
          find.text(title),
          300,
          scrollable: find.byType(Scrollable).first,
        );
        expect(find.text(title), findsOneWidget);
      }
    });
  });
}
