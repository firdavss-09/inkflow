import 'package:flutter/material.dart';

import '../state/app_state.dart';
import '../widgets/common.dart';

/// Screen 4 — PDF / Docx / Pptx Tools.
///
/// Split pages, merge, compress, scan filter, build a real .docx referat
/// and a .pptx presentation, generate a quiz — all through the Rust core.
class ToolsScreen extends StatefulWidget {
  const ToolsScreen({super.key, required this.state});

  final AppState state;

  @override
  State<ToolsScreen> createState() => _ToolsScreenState();
}

class _ToolsScreenState extends State<ToolsScreen> {
  final TextEditingController _inputController = TextEditingController();
  final TextEditingController _pagesController = TextEditingController();
  final TextEditingController _docxTitleController = TextEditingController();
  final TextEditingController _docxAuthorController = TextEditingController();
  final TextEditingController _docxSectionsController = TextEditingController();
  final TextEditingController _pptxTitleController = TextEditingController();
  final TextEditingController _pptxSlidesController = TextEditingController();

  @override
  void initState() {
    super.initState();
    final state = widget.state;
    _inputController.text = state.toolInput;
    _pagesController.text = state.toolPages;
    _docxTitleController.text = state.docxTitle;
    _docxAuthorController.text = state.docxAuthor;
    _docxSectionsController.text = state.docxSections;
    _pptxTitleController.text = state.pptxTitle;
    _pptxSlidesController.text = state.pptxSlides;
  }

  @override
  void dispose() {
    _inputController.dispose();
    _pagesController.dispose();
    _docxTitleController.dispose();
    _docxAuthorController.dispose();
    _docxSectionsController.dispose();
    _pptxTitleController.dispose();
    _pptxSlidesController.dispose();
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
            SectionCard(
              icon: Icons.picture_as_pdf_outlined,
              title: 'PDF vositalari',
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  TextField(
                    controller: _inputController,
                    decoration: const InputDecoration(
                      labelText: 'Kirish fayl',
                      hintText: 'input.pdf',
                    ),
                    onChanged: state.setToolInput,
                  ),
                  const SizedBox(height: 12),
                  TextField(
                    controller: _pagesController,
                    decoration: const InputDecoration(
                      labelText: 'Sahifalar (masalan, 14..18)',
                      hintText: '14..18',
                    ),
                    onChanged: state.setToolPages,
                  ),
                  const SizedBox(height: 16),
                  _toolRow(
                    state: state,
                    toolId: 'pdf_split',
                    icon: Icons.call_split_outlined,
                    title: 'PDF Split — sahifalarni ajratish',
                    description: 'Tanlangan sahifalarni alohida PDF qiladi.',
                  ),
                  _toolRow(
                    state: state,
                    toolId: 'pdf_merge',
                    icon: Icons.merge_type_outlined,
                    title: 'PDF Merge — birlashtirish',
                    description: 'Bir nechta PDF ni bitta faylga qo‘shadi.',
                  ),
                  _toolRow(
                    state: state,
                    toolId: 'pdf_compress',
                    icon: Icons.compress_outlined,
                    title: 'PDF Compress — siqish',
                    description: 'PDF hajmini kichraytiradi.',
                  ),
                  _toolRow(
                    state: state,
                    toolId: 'scan',
                    icon: Icons.scanner_outlined,
                    title: 'Scan Filter — skaner',
                    description: 'Qiyshiq/qorong‘i rasmni oq-qora tiniq skanerga aylantiradi.',
                  ),
                  _toolRow(
                    state: state,
                    toolId: 'pdf_from_images',
                    icon: Icons.collections_outlined,
                    title: 'PDF from Images — rasmlardan PDF',
                    description: 'Daftar rasmlaridan ko‘p sahifali PDF yasaydi (vergul bilan ajratilgan rasmlar).',
                  ),
                ],
              ),
            ),
            const SizedBox(height: 16),
            SectionCard(
              icon: Icons.description_outlined,
              title: 'Akademik hujjatlar',
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  TextField(
                    controller: _docxTitleController,
                    decoration: const InputDecoration(
                      labelText: 'Referat mavzusi',
                    ),
                    onChanged: state.setDocxTitle,
                  ),
                  const SizedBox(height: 12),
                  TextField(
                    controller: _docxAuthorController,
                    decoration: const InputDecoration(labelText: 'Muallif'),
                    onChanged: state.setDocxAuthor,
                  ),
                  const SizedBox(height: 12),
                  TextField(
                    controller: _docxSectionsController,
                    minLines: 2,
                    maxLines: 5,
                    decoration: const InputDecoration(
                      labelText: 'Bo‘limlar ("Sarlavha:matn;Sarlavha:matn")',
                      hintText: 'Kirish:matn;Asosiy qism:matn;Xulosa:matn',
                    ),
                    onChanged: state.setDocxSections,
                  ),
                  const SizedBox(height: 16),
                  _toolRow(
                    state: state,
                    toolId: 'build_docx',
                    icon: Icons.article_outlined,
                    title: 'Build .docx — Referat',
                    description: 'Titul varaq, mundarija va standart formatlash bilan haqiqiy Word hujjat.',
                  ),
                  const SizedBox(height: 12),
                  TextField(
                    controller: _pptxTitleController,
                    decoration: const InputDecoration(
                      labelText: 'Taqdimot mavzusi',
                    ),
                    onChanged: state.setPptxTitle,
                  ),
                  const SizedBox(height: 12),
                  TextField(
                    controller: _pptxSlidesController,
                    minLines: 2,
                    maxLines: 5,
                    decoration: const InputDecoration(
                      labelText: 'Slaydlar ("Sarlavha|matn;Sarlavha|matn")',
                      hintText: 'Kirish|matn;Asosiy qism|matn;Xulosa|matn',
                    ),
                    onChanged: state.setPptxSlides,
                  ),
                  const SizedBox(height: 16),
                  _toolRow(
                    state: state,
                    toolId: 'build_pptx',
                    icon: Icons.slideshow_outlined,
                    title: 'Build .pptx — Taqdimot',
                    description: 'PowerPoint slaydlar to‘plamini yaratadi.',
                  ),
                  _toolRow(
                    state: state,
                    toolId: 'generate_quiz',
                    icon: Icons.quiz_outlined,
                    title: 'Generate Quiz — Test',
                    description: 'Tanlangan materialdan test savollari tuzadi.',
                  ),
                ],
              ),
            ),
          ],
        );
      },
    );
  }

  Widget _toolRow({
    required AppState state,
    required String toolId,
    required IconData icon,
    required String title,
    required String description,
  }) {
    final running = state.toolsRunning.contains(toolId);
    final result = state.toolResults[toolId];
    return Padding(
      padding: const EdgeInsets.only(bottom: 12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Row(
            children: <Widget>[
              Icon(icon, size: 18),
              const SizedBox(width: 8),
              Expanded(
                child: Text(
                  title,
                  style: Theme.of(context).textTheme.titleMedium,
                ),
              ),
              OutlinedButton(
                onPressed: running ? null : () => state.runTool(toolId),
                child: Text(running ? 'Ishlamoqda...' : 'Ishga tushirish'),
              ),
            ],
          ),
          const SizedBox(height: 4),
          Padding(
            padding: const EdgeInsets.only(left: 26),
            child: Text(
              description,
              style: Theme.of(context).textTheme.bodySmall,
            ),
          ),
          if (result != null)
            Padding(
              padding: const EdgeInsets.only(left: 26, top: 6),
              child: MonoText(result),
            ),
        ],
      ),
    );
  }
}
