import 'package:flutter/material.dart';

import '../models/models.dart';
import '../services/backend.dart';
import '../state/app_state.dart';
import '../widgets/common.dart';
import '../widgets/notebook_preview.dart';

/// Screen 3 — Handwriting Studio.
///
/// Text input, lined/grid/plain picker, blue/black pen, LIVE notebook
/// preview, and the honest warning banner on every generation.
class HandwritingScreen extends StatefulWidget {
  const HandwritingScreen({super.key, required this.state});

  final AppState state;

  @override
  State<HandwritingScreen> createState() => _HandwritingScreenState();
}

class _HandwritingScreenState extends State<HandwritingScreen> {
  final TextEditingController _textController = TextEditingController();

  @override
  void initState() {
    super.initState();
    _textController.text = widget.state.hwText;
  }

  @override
  void dispose() {
    _textController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final state = widget.state;
    return ListenableBuilder(
      listenable: state,
      builder: (context, _) {
        return ListView(
          padding: const EdgeInsets.all(16),
          children: <Widget>[
            const WarningBanner(),
            const SizedBox(height: 16),
            SectionCard(
              icon: Icons.edit_outlined,
              title: 'Matn',
              child: TextField(
                controller: _textController,
                minLines: 5,
                maxLines: 10,
                decoration: const InputDecoration(
                  hintText: 'Daftarga yoziladigan matn...',
                ),
                onChanged: state.setHwText,
              ),
            ),
            const SizedBox(height: 16),
            SectionCard(
              icon: Icons.grid_on_outlined,
              title: 'Daftar turi',
              child: SegmentedButton<NotebookStyle>(
                segments: NotebookStyle.values
                    .map(
                      (s) => ButtonSegment<NotebookStyle>(
                        value: s,
                        label: Text(s.label),
                      ),
                    )
                    .toList(),
                selected: <NotebookStyle>{state.hwStyle},
                onSelectionChanged: (selection) {
                  state.setHwStyle(selection.first);
                },
              ),
            ),
            const SizedBox(height: 16),
            SectionCard(
              icon: Icons.style_outlined,
              title: 'Xusnixat uslubi',
              child: Wrap(
                spacing: 8,
                runSpacing: 8,
                children: <Widget>[
                  for (var i = 0; i <= 10; i++)
                    ChoiceChip(
                      label: Text(
                        i == 0
                            ? 'Tasodifiy'
                            : '${handwritingStyleNames[i - 1]} ($i)',
                      ),
                      selected: state.hwFontStyle == i,
                      onSelected: (_) => state.setHwFontStyle(i),
                    ),
                ],
              ),
            ),
            const SizedBox(height: 16),
            SectionCard(
              icon: Icons.language_outlined,
              title: 'Til / Namuna',
              child: Wrap(
                spacing: 8,
                runSpacing: 8,
                children: <Widget>[
                  for (final sample in handwritingSamples)
                    OutlinedButton(
                      onPressed: () {
                        state.setHwText(sample.$2);
                        _textController.text = sample.$2;
                        _textController.selection = TextSelection.collapsed(
                          offset: sample.$2.length,
                        );
                      },
                      child: Text(sample.$1),
                    ),
                ],
              ),
            ),
            const SizedBox(height: 16),
            SectionCard(
              icon: Icons.create_outlined,
              title: 'Ruchka',
              child: SegmentedButton<PenColor>(
                segments: PenColor.values
                    .map(
                      (p) => ButtonSegment<PenColor>(
                        value: p,
                        label: Text(p.label),
                      ),
                    )
                    .toList(),
                selected: <PenColor>{state.hwPen},
                onSelectionChanged: (selection) {
                  state.setHwPen(selection.first);
                },
              ),
            ),
            const SizedBox(height: 16),
            SectionCard(
              icon: Icons.print_outlined,
              title: 'Printer uchun',
              child: SwitchListTile(
                title: const Text('Oq (toza) rejim'),
                subtitle: const Text(
                  'Chiziqsiz, soya va gradyentsiz — haqiqiy daftarga bosish uchun.',
                ),
                value: state.hwCleanWhite,
                onChanged: state.setHwCleanWhite,
              ),
            ),
            const SizedBox(height: 16),
            SectionCard(
              icon: Icons.visibility_outlined,
              title: 'Jonli oldindan ko‘rish',
              trailing: SourceBadge(
                label: state.service.source.label,
                isDemo: state.service.isDemo,
              ),
              child: NotebookPreview(
                text: state.hwText,
                style: state.hwStyle,
                pen: state.hwPen,
              ),
            ),
            const SizedBox(height: 16),
            FilledButton.icon(
              onPressed: state.hwGenerating ? null : state.generateHandwriting,
              icon: const Icon(Icons.image_outlined, size: 18),
              label: Text(
                state.hwGenerating ? 'Yozilmoqda...' : 'PNG generatsiya qilish',
              ),
            ),
            if (state.hwStatus != null) ...<Widget>[
              const SizedBox(height: 12),
              MonoText(state.hwStatus!),
            ],
            if (state.hwOutputPath != null) ...<Widget>[
              const SizedBox(height: 4),
              MonoText('Chiqish: ${state.hwOutputPath!}'),
            ],
            const SizedBox(height: 16),
            const WarningBanner(),
          ],
        );
      },
    );
  }
}
