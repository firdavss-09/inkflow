import 'package:flutter/material.dart';

import '../models/models.dart';
import '../theme/app_theme.dart';

/// Shared strict UI pieces: 1px borders, 8px radius, no shadows,
/// no gradients, no emoji.

class SectionCard extends StatelessWidget {
  const SectionCard({
    super.key,
    required this.icon,
    required this.title,
    this.trailing,
    required this.child,
  });

  final IconData icon;
  final String title;
  final Widget? trailing;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Card(
      margin: EdgeInsets.zero,
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: <Widget>[
            Row(
              children: <Widget>[
                Icon(icon, size: 18, color: theme.colorScheme.primary),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(title, style: theme.textTheme.titleMedium),
                ),
                if (trailing != null) trailing!,
              ],
            ),
            const SizedBox(height: 12),
            child,
          ],
        ),
      ),
    );
  }
}

/// Monospace text for numbers: RAM, pages, tokens, file sizes.
class MonoText extends StatelessWidget {
  const MonoText(this.text, {super.key, this.fontSize = 13, this.color});

  final String text;
  final double fontSize;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    return Text(
      text,
      style: monoStyle(fontSize: fontSize, color: color),
    );
  }
}

class StatRow extends StatelessWidget {
  const StatRow({super.key, required this.label, required this.value});

  final String label;
  final String value;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 4),
      child: Row(
        mainAxisAlignment: MainAxisAlignment.spaceBetween,
        children: <Widget>[
          Text(label, style: Theme.of(context).textTheme.bodyMedium),
          MonoText(value),
        ],
      ),
    );
  }
}

/// The honest warning banner. Shown on every handwriting generation and
/// on the Handwriting screen at all times.
class WarningBanner extends StatelessWidget {
  const WarningBanner({super.key});

  @override
  Widget build(BuildContext context) {
    final isDark = Theme.of(context).brightness == Brightness.dark;
    return Container(
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: isDark
            ? InkColors.warningBackgroundDark
            : InkColors.warningBackgroundLight,
        border: Border.all(
          color: isDark
              ? InkColors.warningBorderDark
              : InkColors.warningBorderLight,
        ),
        borderRadius: BorderRadius.circular(8),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Icon(
            Icons.warning_amber_outlined,
            size: 18,
            color: isDark
                ? InkColors.warningTextDark
                : InkColors.warningTextLight,
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              handwritingWarning,
              style: TextStyle(
                fontSize: 13,
                color: isDark
                    ? InkColors.warningTextDark
                    : InkColors.warningTextLight,
              ),
            ),
          ),
        ],
      ),
    );
  }
}

/// Small source badge: Rust FFI / Rust CLI / Demo data.
class SourceBadge extends StatelessWidget {
  const SourceBadge({super.key, required this.label, required this.isDemo});

  final String label;
  final bool isDemo;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
      decoration: BoxDecoration(
        border: Border.all(color: theme.dividerColor),
        borderRadius: BorderRadius.circular(6),
      ),
      child: MonoText(
        label,
        fontSize: 11,
        color: isDemo ? theme.textTheme.bodySmall?.color : null,
      ),
    );
  }
}
