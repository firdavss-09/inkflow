import 'package:flutter/material.dart';

/// Inkflow design tokens — strict, no AI slop.
///
/// Light: paper white #FFFFFF, very light grey #F8FAFC, 1px borders
/// #E2E8F0, text #0F172A, ONE ink-blue accent #1D4ED8.
/// Dark: deep zinc #09090B / #111113, 1px borders #27272A.
/// No purple/neon gradients, no glassmorphism, no heavy shadows.
/// Zero emoji in the UI — outlined vector icons only.
abstract final class InkColors {
  // Light.
  static const Color lightBackground = Color(0xFFFFFFFF);
  static const Color lightSurface = Color(0xFFF8FAFC);
  static const Color lightBorder = Color(0xFFE2E8F0);
  static const Color lightText = Color(0xFF0F172A);
  static const Color lightMuted = Color(0xFF64748B);
  static const Color accent = Color(0xFF1D4ED8);
  static const Color onAccent = Color(0xFFFFFFFF);

  // Dark.
  static const Color darkBackground = Color(0xFF09090B);
  static const Color darkSurface = Color(0xFF111113);
  static const Color darkBorder = Color(0xFF27272A);
  static const Color darkText = Color(0xFFFAFAFA);
  static const Color darkMuted = Color(0xFFA1A1AA);
  // Same blue family, luminance-adjusted for dark backgrounds.
  static const Color darkAccent = Color(0xFF3B82F6);

  // Functional.
  static const Color warningBackgroundLight = Color(0xFFFFFBEB);
  static const Color warningBorderLight = Color(0xFFF59E0B);
  static const Color warningTextLight = Color(0xFF92400E);
  static const Color warningBackgroundDark = Color(0xFF1C1917);
  static const Color warningBorderDark = Color(0xFF57534E);
  static const Color warningTextDark = Color(0xFFFDE68A);
  static const Color danger = Color(0xFFDC2626);
  static const Color success = Color(0xFF15803D);
}

/// Monospace / tabular-figures text style for RAM sizes, page numbers,
/// tokens and file sizes.
TextStyle monoStyle({
  double fontSize = 13,
  Color? color,
  FontWeight fontWeight = FontWeight.w400,
}) => TextStyle(
  fontFamily: 'monospace',
  fontSize: fontSize,
  color: color,
  fontWeight: fontWeight,
  fontFeatures: const <FontFeature>[FontFeature.tabularFigures()],
);

abstract final class AppTheme {
  static ThemeData get light {
    const border = InkColors.lightBorder;
    return ThemeData(
      useMaterial3: true,
      brightness: Brightness.light,
      scaffoldBackgroundColor: InkColors.lightBackground,
      colorScheme: const ColorScheme.light(
        primary: InkColors.accent,
        onPrimary: InkColors.onAccent,
        surface: InkColors.lightBackground,
        onSurface: InkColors.lightText,
        surfaceContainerHighest: InkColors.lightSurface,
        outline: InkColors.lightBorder,
      ),
      appBarTheme: const AppBarTheme(
        backgroundColor: InkColors.lightBackground,
        foregroundColor: InkColors.lightText,
        elevation: 0,
        scrolledUnderElevation: 0,
        surfaceTintColor: Colors.transparent,
        centerTitle: false,
        titleTextStyle: TextStyle(
          color: InkColors.lightText,
          fontSize: 17,
          fontWeight: FontWeight.w600,
        ),
        shape: Border(bottom: BorderSide(color: border)),
      ),
      cardTheme: CardThemeData(
        color: InkColors.lightBackground,
        elevation: 0,
        shadowColor: Colors.transparent,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(8),
          side: const BorderSide(color: border),
        ),
      ),
      dividerTheme: const DividerThemeData(
        color: border,
        thickness: 1,
        space: 1,
      ),
      inputDecorationTheme: InputDecorationTheme(
        filled: true,
        fillColor: InkColors.lightSurface,
        contentPadding: const EdgeInsets.symmetric(
          horizontal: 12,
          vertical: 10,
        ),
        border: OutlineInputBorder(
          borderRadius: BorderRadius.circular(8),
          borderSide: const BorderSide(color: border),
        ),
        enabledBorder: OutlineInputBorder(
          borderRadius: BorderRadius.circular(8),
          borderSide: const BorderSide(color: border),
        ),
        focusedBorder: OutlineInputBorder(
          borderRadius: BorderRadius.circular(8),
          borderSide: const BorderSide(color: InkColors.accent, width: 1.5),
        ),
      ),
      segmentedButtonTheme: SegmentedButtonThemeData(
        style: ButtonStyle(
          side: WidgetStateProperty.all(const BorderSide(color: border)),
          shape: WidgetStateProperty.all(
            RoundedRectangleBorder(borderRadius: BorderRadius.circular(8)),
          ),
        ),
      ),
      navigationBarTheme: NavigationBarThemeData(
        backgroundColor: InkColors.lightBackground,
        elevation: 0,
        indicatorColor: InkColors.accent.withValues(alpha: 0.12),
        indicatorShape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(8),
        ),
        labelTextStyle: WidgetStateProperty.all(
          const TextStyle(fontSize: 11, fontWeight: FontWeight.w500),
        ),
      ),
      navigationRailTheme: const NavigationRailThemeData(
        backgroundColor: InkColors.lightBackground,
        elevation: 0,
        indicatorColor: Color(0x1F1D4ED8),
        indicatorShape: RoundedRectangleBorder(
          borderRadius: BorderRadius.all(Radius.circular(8)),
        ),
      ),
      textTheme: const TextTheme(
        bodyMedium: TextStyle(color: InkColors.lightText),
        bodySmall: TextStyle(color: InkColors.lightMuted),
        titleMedium: TextStyle(
          color: InkColors.lightText,
          fontWeight: FontWeight.w600,
        ),
      ),
    );
  }

  static ThemeData get dark {
    const border = InkColors.darkBorder;
    return ThemeData(
      useMaterial3: true,
      brightness: Brightness.dark,
      scaffoldBackgroundColor: InkColors.darkBackground,
      colorScheme: const ColorScheme.dark(
        primary: InkColors.darkAccent,
        onPrimary: InkColors.onAccent,
        surface: InkColors.darkBackground,
        onSurface: InkColors.darkText,
        surfaceContainerHighest: InkColors.darkSurface,
        outline: InkColors.darkBorder,
      ),
      appBarTheme: const AppBarTheme(
        backgroundColor: InkColors.darkBackground,
        foregroundColor: InkColors.darkText,
        elevation: 0,
        scrolledUnderElevation: 0,
        surfaceTintColor: Colors.transparent,
        centerTitle: false,
        titleTextStyle: TextStyle(
          color: InkColors.darkText,
          fontSize: 17,
          fontWeight: FontWeight.w600,
        ),
        shape: Border(bottom: BorderSide(color: border)),
      ),
      cardTheme: CardThemeData(
        color: InkColors.darkSurface,
        elevation: 0,
        shadowColor: Colors.transparent,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(8),
          side: const BorderSide(color: border),
        ),
      ),
      dividerTheme: const DividerThemeData(
        color: border,
        thickness: 1,
        space: 1,
      ),
      inputDecorationTheme: InputDecorationTheme(
        filled: true,
        fillColor: InkColors.darkSurface,
        contentPadding: const EdgeInsets.symmetric(
          horizontal: 12,
          vertical: 10,
        ),
        border: OutlineInputBorder(
          borderRadius: BorderRadius.circular(8),
          borderSide: const BorderSide(color: border),
        ),
        enabledBorder: OutlineInputBorder(
          borderRadius: BorderRadius.circular(8),
          borderSide: const BorderSide(color: border),
        ),
        focusedBorder: OutlineInputBorder(
          borderRadius: BorderRadius.circular(8),
          borderSide: const BorderSide(color: InkColors.darkAccent, width: 1.5),
        ),
      ),
      segmentedButtonTheme: SegmentedButtonThemeData(
        style: ButtonStyle(
          side: WidgetStateProperty.all(const BorderSide(color: border)),
          shape: WidgetStateProperty.all(
            RoundedRectangleBorder(borderRadius: BorderRadius.circular(8)),
          ),
        ),
      ),
      navigationBarTheme: NavigationBarThemeData(
        backgroundColor: InkColors.darkBackground,
        elevation: 0,
        indicatorColor: InkColors.darkAccent.withValues(alpha: 0.20),
        indicatorShape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(8),
        ),
        labelTextStyle: WidgetStateProperty.all(
          const TextStyle(fontSize: 11, fontWeight: FontWeight.w500),
        ),
      ),
      navigationRailTheme: const NavigationRailThemeData(
        backgroundColor: InkColors.darkBackground,
        elevation: 0,
        indicatorColor: Color(0x333B82F6),
        indicatorShape: RoundedRectangleBorder(
          borderRadius: BorderRadius.all(Radius.circular(8)),
        ),
      ),
      textTheme: const TextTheme(
        bodyMedium: TextStyle(color: InkColors.darkText),
        bodySmall: TextStyle(color: InkColors.darkMuted),
        titleMedium: TextStyle(
          color: InkColors.darkText,
          fontWeight: FontWeight.w600,
        ),
      ),
    );
  }
}
