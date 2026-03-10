import 'package:flutter/material.dart';
import 'package:google_fonts/google_fonts.dart';
import 'theme.dart';
import 'screens/analysis_screen.dart';

class WebPerfApp extends StatelessWidget {
  const WebPerfApp({super.key});

  @override
  Widget build(BuildContext context) {
    // Build the base dark theme, then overlay Inter from google_fonts so that
    // text renders correctly even if the system doesn't have Inter installed.
    final base = buildDarkTheme();
    final theme = base.copyWith(
      textTheme: GoogleFonts.interTextTheme(base.textTheme),
    );

    return MaterialApp(
      title: 'WebPerf',
      debugShowCheckedModeBanner: false,
      theme: theme,
      home: const AnalysisScreen(),
    );
  }
}
