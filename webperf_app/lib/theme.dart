import 'package:flutter/material.dart';

ThemeData buildDarkTheme() {
  const primaryCyan = Color(0xFF00BCD4);
  const secondaryCyan = Color(0xFF4DD0E1);
  const surfaceColor = Color(0xFF1E1E2E);
  const bgColor = Color(0xFF11111B);
  const cardColor = Color(0xFF1E1E2E);
  const onSurface = Color(0xFFCDD6F4);
  const onSurfaceDim = Color(0xFF7F849C);

  return ThemeData(
    brightness: Brightness.dark,
    primaryColor: primaryCyan,
    scaffoldBackgroundColor: bgColor,
    cardColor: cardColor,
    fontFamily: 'Inter',
    colorScheme: const ColorScheme.dark(
      primary: primaryCyan,
      secondary: secondaryCyan,
      surface: surfaceColor,
      onPrimary: Color(0xFF003543),
      onSecondary: Color(0xFF003543),
      onSurface: onSurface,
      error: Color(0xFFF38BA8),
      onError: Color(0xFF11111B),
      outline: Color(0xFF313244),
      outlineVariant: Color(0xFF45475A),
    ),
    appBarTheme: const AppBarTheme(
      backgroundColor: bgColor,
      foregroundColor: onSurface,
      elevation: 0,
      centerTitle: false,
      titleTextStyle: TextStyle(
        fontFamily: 'Inter',
        fontSize: 16,
        fontWeight: FontWeight.w600,
        color: onSurface,
        letterSpacing: -0.2,
      ),
    ),
    cardTheme: CardThemeData(
      color: cardColor,
      elevation: 0,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(12),
        side: const BorderSide(color: Color(0xFF313244), width: 1),
      ),
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: surfaceColor,
      border: OutlineInputBorder(
        borderRadius: BorderRadius.circular(10),
        borderSide: const BorderSide(color: Color(0xFF313244)),
      ),
      enabledBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(10),
        borderSide: const BorderSide(color: Color(0xFF313244)),
      ),
      focusedBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(10),
        borderSide: const BorderSide(color: primaryCyan, width: 1.5),
      ),
      hintStyle: const TextStyle(
        color: onSurfaceDim,
        fontFamily: 'Inter',
        fontSize: 14,
      ),
      contentPadding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12),
    ),
    elevatedButtonTheme: ElevatedButtonThemeData(
      style: ElevatedButton.styleFrom(
        backgroundColor: primaryCyan,
        foregroundColor: const Color(0xFF003543),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(10)),
        padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 12),
        textStyle: const TextStyle(
          fontFamily: 'Inter',
          fontWeight: FontWeight.w600,
          fontSize: 14,
        ),
        elevation: 0,
      ),
    ),
    textButtonTheme: TextButtonThemeData(
      style: TextButton.styleFrom(
        foregroundColor: primaryCyan,
        textStyle: const TextStyle(
          fontFamily: 'Inter',
          fontWeight: FontWeight.w500,
          fontSize: 14,
        ),
      ),
    ),
    dividerTheme: const DividerThemeData(
      color: Color(0xFF313244),
      thickness: 1,
      space: 1,
    ),
    textTheme: const TextTheme(
      displayLarge: TextStyle(fontFamily: 'Inter', color: onSurface, fontWeight: FontWeight.w300),
      displayMedium: TextStyle(fontFamily: 'Inter', color: onSurface, fontWeight: FontWeight.w300),
      displaySmall: TextStyle(fontFamily: 'Inter', color: onSurface, fontWeight: FontWeight.w300),
      headlineLarge: TextStyle(fontFamily: 'Inter', color: onSurface, fontWeight: FontWeight.w600),
      headlineMedium: TextStyle(fontFamily: 'Inter', color: onSurface, fontWeight: FontWeight.w600),
      headlineSmall: TextStyle(fontFamily: 'Inter', color: onSurface, fontWeight: FontWeight.w600),
      titleLarge: TextStyle(fontFamily: 'Inter', color: onSurface, fontWeight: FontWeight.w600, fontSize: 16),
      titleMedium: TextStyle(fontFamily: 'Inter', color: onSurface, fontWeight: FontWeight.w500, fontSize: 14),
      titleSmall: TextStyle(fontFamily: 'Inter', color: onSurface, fontWeight: FontWeight.w500, fontSize: 12),
      bodyLarge: TextStyle(fontFamily: 'Inter', color: onSurface, fontSize: 15),
      bodyMedium: TextStyle(fontFamily: 'Inter', color: onSurface, fontSize: 13),
      bodySmall: TextStyle(fontFamily: 'Inter', color: onSurfaceDim, fontSize: 12),
      labelLarge: TextStyle(fontFamily: 'Inter', color: onSurface, fontWeight: FontWeight.w600, fontSize: 14),
      labelMedium: TextStyle(fontFamily: 'Inter', color: onSurfaceDim, fontSize: 12),
      labelSmall: TextStyle(fontFamily: 'Inter', color: onSurfaceDim, fontSize: 11),
    ),
    iconTheme: const IconThemeData(color: onSurfaceDim, size: 18),
    tooltipTheme: TooltipThemeData(
      decoration: BoxDecoration(
        color: surfaceColor,
        borderRadius: BorderRadius.circular(6),
        border: Border.all(color: const Color(0xFF313244)),
      ),
      textStyle: const TextStyle(
        fontFamily: 'Inter',
        color: onSurface,
        fontSize: 12,
      ),
    ),
    scrollbarTheme: ScrollbarThemeData(
      thumbColor: WidgetStateProperty.all(const Color(0xFF45475A)),
      radius: const Radius.circular(4),
      thickness: WidgetStateProperty.all(4),
    ),
  );
}

// Score color helpers (used across multiple widgets)
Color scoreColor(double score) {
  if (score >= 90) return const Color(0xFFA6E3A1); // green
  if (score >= 80) return const Color(0xFFCBE066); // yellow-green
  if (score >= 70) return const Color(0xFFF9E2AF); // yellow
  if (score >= 50) return const Color(0xFFFAB387); // orange
  return const Color(0xFFF38BA8); // red
}

Color metricScoreColor(String score) {
  switch (score.toLowerCase()) {
    case 'good':
      return const Color(0xFFA6E3A1);
    case 'needswork':
    case 'needs-work':
    case 'needs_work':
      return const Color(0xFFF9E2AF);
    case 'poor':
      return const Color(0xFFF38BA8);
    default:
      return const Color(0xFF7F849C);
  }
}
