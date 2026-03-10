import 'dart:convert';
import 'dart:io';
import '../models/analysis_result.dart';

class WebPerfService {
  /// Run `webperf <url> --json` and parse the output.
  ///
  /// The CLI emits per-probe JSON lines as it runs, followed by the
  /// full summary JSON object. We extract the last complete object
  /// that contains 'overall_score' as the canonical result.
  Future<AnalysisResult> analyze(
    String url, {
    List<String>? probes,
    bool lighthouse = false,
    bool wcag = false,
    String? wcagLevel,
    String? throttle,
  }) async {
    final args = <String>[url, '--json'];
    if (probes != null && probes.isNotEmpty) {
      args.addAll(['--probes', probes.join(',')]);
    }
    if (lighthouse) args.add('--lighthouse');
    if (wcag) {
      args.add('--wcag');
      if (wcagLevel != null && wcagLevel.isNotEmpty) args.add(wcagLevel);
    }
    if (throttle != null && throttle.isNotEmpty && throttle != 'none') {
      args.addAll(['--throttle', throttle]);
    }

    final webperfPath = _findWebperf();

    late Process process;
    try {
      process = await Process.start(webperfPath, args);
    } on ProcessException catch (e) {
      throw WebPerfNotFoundException(
        'Could not start webperf at "$webperfPath": ${e.message}',
      );
    }

    // Collect stdout; stderr we discard (it's progress/colour output)
    final stdoutFuture = process.stdout.transform(utf8.decoder).join();
    // Drain stderr to avoid blocking
    process.stderr.drain<List<int>>();

    final results = await Future.wait([stdoutFuture, process.exitCode]);
    final stdout = results[0] as String;
    final exitCode = results[1] as int;

    if (exitCode != 0 && stdout.trim().isEmpty) {
      throw WebPerfRunException(
        'webperf exited with code $exitCode and produced no output.',
      );
    }

    return _parseOutput(stdout);
  }

  AnalysisResult _parseOutput(String raw) {
    // The CLI may emit individual probe lines before the final summary.
    // We want the last JSON object that has an 'overall_score' key.
    final lines = raw.split('\n');

    // Walk backwards looking for a line that looks like a summary object.
    // The summary is multi-line so we need to find the last '{' that opens
    // a block containing 'overall_score'.
    //
    // Strategy: find all top-level '{' positions and try to parse from there.
    final allText = raw.trim();
    int searchFrom = allText.length;
    while (searchFrom > 0) {
      final idx = allText.lastIndexOf('{', searchFrom - 1);
      if (idx < 0) break;
      final candidate = allText.substring(idx);
      try {
        final obj = json.decode(candidate) as Map<String, dynamic>;
        if (obj.containsKey('overall_score')) {
          return AnalysisResult.fromJson(obj);
        }
      } catch (_) {}
      searchFrom = idx;
    }

    // Fallback: try to parse any single-line JSON that has overall_score
    for (final line in lines.reversed) {
      final trimmed = line.trim();
      if (trimmed.startsWith('{') && trimmed.contains('overall_score')) {
        try {
          final obj = json.decode(trimmed) as Map<String, dynamic>;
          return AnalysisResult.fromJson(obj);
        } catch (_) {}
      }
    }

    throw WebPerfParseException(
      'Could not find analysis summary in webperf output. '
      'Raw output (first 500 chars): ${raw.substring(0, raw.length.clamp(0, 500))}',
    );
  }

  String _findWebperf() {
    final home = Platform.environment['HOME'] ?? '';
    final candidates = [
      '$home/.cargo/bin/webperf',
      '/usr/local/bin/webperf',
      '/opt/homebrew/bin/webperf',
      '/usr/bin/webperf',
    ];
    for (final p in candidates) {
      if (File(p).existsSync()) return p;
    }
    // Fallback: rely on PATH
    return 'webperf';
  }

  /// Returns true if a webperf binary can be found or is on PATH.
  Future<bool> isInstalled() async {
    final path = _findWebperf();
    if (path != 'webperf') return true; // found via absolute path
    // Try running it
    try {
      final result = await Process.run(path, ['--version']);
      return result.exitCode == 0;
    } catch (_) {
      return false;
    }
  }

  /// Returns the version string reported by `webperf --version`.
  Future<String> getVersion() async {
    final path = _findWebperf();
    try {
      final result = await Process.run(path, ['--version']);
      if (result.exitCode == 0) {
        return (result.stdout as String).trim();
      }
      return 'unknown';
    } catch (_) {
      return 'unknown';
    }
  }
}

// ---------------------------------------------------------------------------
// Custom exceptions
// ---------------------------------------------------------------------------

class WebPerfNotFoundException implements Exception {
  final String message;
  const WebPerfNotFoundException(this.message);
  @override
  String toString() => 'WebPerfNotFoundException: $message';
}

class WebPerfRunException implements Exception {
  final String message;
  const WebPerfRunException(this.message);
  @override
  String toString() => 'WebPerfRunException: $message';
}

class WebPerfParseException implements Exception {
  final String message;
  const WebPerfParseException(this.message);
  @override
  String toString() => 'WebPerfParseException: $message';
}
