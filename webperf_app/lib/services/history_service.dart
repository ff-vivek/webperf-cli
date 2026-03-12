import 'dart:convert';
import 'dart:io';
import 'package:path_provider/path_provider.dart';
import '../models/analysis_result.dart';

/// Persists analysis results to disk.
/// Keeps ALL results for each URL so users can compare over time.
class HistoryService {
  static const _fileName = 'webperf_history.json';
  List<AnalysisResult>? _cache;

  Future<File> get _file async {
    final dir = await getApplicationSupportDirectory();
    return File('${dir.path}/$_fileName');
  }

  /// Load all saved results (most recent first).
  Future<List<AnalysisResult>> loadAll() async {
    if (_cache != null) return _cache!;
    try {
      final f = await _file;
      if (!f.existsSync()) return [];
      final raw = await f.readAsString();
      final list = json.decode(raw) as List<dynamic>;
      _cache = list
          .map((e) => AnalysisResult.fromJson(e as Map<String, dynamic>))
          .toList();
      return _cache!;
    } catch (_) {
      return [];
    }
  }

  /// Save a result. Keeps all previous results for comparison.
  Future<void> save(AnalysisResult result) async {
    final all = await loadAll();
    // Insert at front (most recent first)
    all.insert(0, result);
    // Keep max 200 total entries
    if (all.length > 200) all.removeRange(200, all.length);
    _cache = all;
    await _persist();
  }

  /// Get all results for a specific URL (most recent first).
  Future<List<AnalysisResult>> getHistoryForUrl(String url) async {
    final all = await loadAll();
    final normalized = _normalizeUrl(url);
    return all.where((r) => _normalizeUrl(r.url) == normalized).toList();
  }

  /// Get unique URLs with their latest result (for homepage).
  Future<List<AnalysisResult>> getLatestPerUrl() async {
    final all = await loadAll();
    final seen = <String>{};
    final latest = <AnalysisResult>[];
    for (final r in all) {
      final norm = _normalizeUrl(r.url);
      if (!seen.contains(norm)) {
        seen.add(norm);
        latest.add(r);
      }
    }
    return latest;
  }

  /// Delete ALL results for a URL.
  Future<void> delete(String url) async {
    final all = await loadAll();
    all.removeWhere((r) => _normalizeUrl(r.url) == _normalizeUrl(url));
    _cache = all;
    await _persist();
  }

  Future<void> _persist() async {
    final f = await _file;
    final jsonList = _cache!.map((r) => r.toJson()).toList();
    await f.writeAsString(json.encode(jsonList));
  }

  String _normalizeUrl(String url) {
    return url.endsWith('/') ? url.substring(0, url.length - 1) : url;
  }
}
