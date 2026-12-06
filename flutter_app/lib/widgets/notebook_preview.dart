import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../models/models.dart';

/// Live notebook preview: draws the user's text on lined / grid / plain
/// paper with handwriting realism cues — per-word slant jitter, a baseline
/// wave, varying ink pressure, and a subtle phone-photo light gradient.
///
/// This is a PREVIEW only. The real .png is rendered by the Rust core
/// (tiny-skia) through the FFI/CLI backend.
class NotebookPreview extends StatelessWidget {
  const NotebookPreview({
    super.key,
    required this.text,
    required this.style,
    required this.pen,
  });

  final String text;
  final NotebookStyle style;
  final PenColor pen;

  @override
  Widget build(BuildContext context) {
    return AspectRatio(
      aspectRatio: 3 / 4,
      child: Container(
        decoration: BoxDecoration(
          color: Colors.white,
          border: Border.all(color: Theme.of(context).dividerColor),
          borderRadius: BorderRadius.circular(8),
        ),
        clipBehavior: Clip.antiAlias,
        child: CustomPaint(
          painter: _NotebookPainter(text: text, style: style, pen: pen),
        ),
      ),
    );
  }
}

class _NotebookPainter extends CustomPainter {
  _NotebookPainter({
    required this.text,
    required this.style,
    required this.pen,
  });

  final String text;
  final NotebookStyle style;
  final PenColor pen;

  Color get _ink {
    switch (pen) {
      case PenColor.blue:
        return const Color(0xFF1E40AF);
      case PenColor.black:
        return const Color(0xFF111111);
    }
  }

  @override
  void paint(Canvas canvas, Size size) {
    // Paper base.
    canvas.drawRect(Offset.zero & size, Paint()..color = Colors.white);

    // Ruled lines / grid.
    final linePaint = Paint()
      ..color = const Color(0xFF93C5FD).withValues(alpha: 0.55)
      ..strokeWidth = 1;
    const lineGap = 36.0;
    const cellGap = 28.0;
    // Math grid: 5x5 mm cells both ways; lined: one row per line.
    final rowGap = style == NotebookStyle.grid ? cellGap : lineGap;
    if (style == NotebookStyle.lined || style == NotebookStyle.grid) {
      for (var y = rowGap; y < size.height; y += rowGap) {
        canvas.drawLine(Offset(0, y), Offset(size.width, y), linePaint);
      }
    }
    if (style == NotebookStyle.grid) {
      for (var x = cellGap; x < size.width; x += cellGap) {
        canvas.drawLine(Offset(x, 0), Offset(x, size.height), linePaint);
      }
      // Red margin line on the right side (real math notebook).
      canvas.drawLine(
        Offset(size.width - 28, 0),
        Offset(size.width - 28, size.height),
        Paint()
          ..color = const Color(0xFFFCA5A5).withValues(alpha: 0.7)
          ..strokeWidth = 1,
      );
    }
    // Left margin line for lined paper.
    if (style == NotebookStyle.lined) {
      canvas.drawLine(
        const Offset(36, 0),
        Offset(36, size.height),
        Paint()
          ..color = const Color(0xFFFCA5A5).withValues(alpha: 0.6)
          ..strokeWidth = 1,
      );
    }

    // Text with per-word slant jitter, baseline wave and ink pressure.
    final random = math.Random(text.hashCode);
    const fontSize = 17.0;
    const startX = 48.0;
    var y = 30.0;
    final words = text.split(RegExp(r'\s+')).where((w) => w.isNotEmpty);
    var x = startX;
    var wordIndex = 0;
    for (final word in words) {
      final pressure = 0.78 + random.nextDouble() * 0.22;
      final slant = (random.nextDouble() - 0.5) * 0.05;
      final wave = math.sin(wordIndex * 0.9) * 1.6;
      final tp = TextPainter(
        text: TextSpan(
          text: word,
          style: TextStyle(
            fontSize: fontSize,
            color: _ink.withValues(alpha: pressure),
            fontFamily: 'monospace',
          ),
        ),
        textDirection: TextDirection.ltr,
      )..layout();
      if (x + tp.width > size.width - 16 && x > startX) {
        x = startX;
        y += lineGap;
        if (y > size.height - 20) {
          break;
        }
      }
      canvas.save();
      canvas.translate(x, y + wave);
      canvas.rotate(slant);
      tp.paint(canvas, Offset.zero);
      canvas.restore();
      x += tp.width + 7 + random.nextDouble() * 3;
      wordIndex++;
      if (wordIndex > 400) {
        break;
      }
    }
    // Subtle phone-photo light: a soft diagonal light falloff, as if the
    // page was photographed on a desk. Kept inside the preview image only.
    final light = Paint()
      ..shader = LinearGradient(
        begin: Alignment.topLeft,
        end: Alignment.bottomRight,
        colors: <Color>[
          Colors.white.withValues(alpha: 0.10),
          Colors.transparent,
          Colors.black.withValues(alpha: 0.05),
        ],
        stops: const <double>[0, 0.55, 1],
      ).createShader(Offset.zero & size);
    canvas.drawRect(Offset.zero & size, light);
  }

  @override
  bool shouldRepaint(_NotebookPainter oldDelegate) =>
      oldDelegate.text != text ||
      oldDelegate.style != style ||
      oldDelegate.pen != pen;
}
