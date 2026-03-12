class ScreenshotEntry {
  final String path;
  final String label;
  final int elapsedMs;

  const ScreenshotEntry({
    required this.path,
    required this.label,
    required this.elapsedMs,
  });

  factory ScreenshotEntry.fromJson(Map<String, dynamic> json) {
    return ScreenshotEntry(
      path: json['path'] as String? ?? '',
      label: json['label'] as String? ?? '',
      elapsedMs: (json['elapsed_ms'] as num?)?.toInt() ?? 0,
    );
  }

  Map<String, dynamic> toJson() => {
    'path': path,
    'label': label,
    'elapsed_ms': elapsedMs,
  };
}

class AnalysisResult {
  final String url;
  final String timestamp;
  final List<ProbeResult> probes;
  final double overallScore;
  final String grade;
  final List<Recommendation> recommendations;
  final List<AiRecommendation> aiRecommendations;
  final List<ScreenshotEntry> screenshots;

  const AnalysisResult({
    required this.url,
    required this.timestamp,
    required this.probes,
    required this.overallScore,
    required this.grade,
    required this.recommendations,
    this.aiRecommendations = const [],
    this.screenshots = const [],
  });

  factory AnalysisResult.fromJson(Map<String, dynamic> json) {
    return AnalysisResult(
      url: json['url'] as String? ?? '',
      timestamp: json['timestamp'] as String? ?? '',
      probes: (json['probes'] as List<dynamic>? ?? [])
          .map((p) => ProbeResult.fromJson(p as Map<String, dynamic>))
          .toList(),
      overallScore: _toDouble(json['overall_score']),
      grade: json['grade'] as String? ?? 'F',
      recommendations: (json['recommendations'] as List<dynamic>? ?? [])
          .map((r) => Recommendation.fromJson(r as Map<String, dynamic>))
          .toList(),
      aiRecommendations: (json['ai_recommendations'] as List<dynamic>? ?? [])
          .map((r) => AiRecommendation.fromJson(r as Map<String, dynamic>))
          .toList(),
      screenshots: (json['screenshots'] as List<dynamic>? ?? [])
          .map((s) => ScreenshotEntry.fromJson(s as Map<String, dynamic>))
          .toList(),
    );
  }

  static double _toDouble(dynamic v) {
    if (v == null) return 0.0;
    if (v is double) return v;
    if (v is int) return v.toDouble();
    if (v is String) return double.tryParse(v) ?? 0.0;
    return 0.0;
  }

  Map<String, dynamic> toJson() => {
        'url': url,
        'timestamp': timestamp,
        'probes': probes.map((p) => p.toJson()).toList(),
        'overall_score': overallScore,
        'grade': grade,
        'recommendations': recommendations.map((r) => r.toJson()).toList(),
        if (screenshots.isNotEmpty)
          'screenshots': screenshots.map((s) => s.toJson()).toList(),
      };
}

class ProbeResult {
  final String probeName;
  final String category;
  final List<MetricResult> metrics;
  final int durationMs;
  final String? error;

  const ProbeResult({
    required this.probeName,
    required this.category,
    required this.metrics,
    required this.durationMs,
    this.error,
  });

  factory ProbeResult.fromJson(Map<String, dynamic> json) {
    return ProbeResult(
      probeName: json['probe_name'] as String? ?? '',
      category: json['category'] as String? ?? '',
      metrics: (json['metrics'] as List<dynamic>? ?? [])
          .map((m) => MetricResult.fromJson(m as Map<String, dynamic>))
          .toList(),
      durationMs: (json['duration_ms'] as num?)?.toInt() ?? 0,
      error: json['error'] as String?,
    );
  }

  Map<String, dynamic> toJson() => {
        'probe_name': probeName,
        'category': category,
        'metrics': metrics.map((m) => m.toJson()).toList(),
        'duration_ms': durationMs,
        'error': error,
      };

  // Helper: count metrics by score
  int countByScore(String score) =>
      metrics.where((m) => m.score.toLowerCase() == score.toLowerCase()).length;

  bool get hasError => error != null && error!.isNotEmpty;
}

class MetricResult {
  final String name;
  final dynamic value; // can be num, String, or bool
  final String unit;
  final String score; // "good", "needswork", "poor"
  final String? recommendation;

  const MetricResult({
    required this.name,
    required this.value,
    required this.unit,
    required this.score,
    this.recommendation,
  });

  factory MetricResult.fromJson(Map<String, dynamic> json) {
    return MetricResult(
      name: json['name'] as String? ?? '',
      value: json['value'],
      unit: json['unit'] as String? ?? '',
      score: json['score'] as String? ?? 'good',
      recommendation: json['recommendation'] as String?,
    );
  }

  Map<String, dynamic> toJson() => {
        'name': name,
        'value': value,
        'unit': unit,
        'score': score,
        'recommendation': recommendation,
      };

  String get displayValue {
    if (value == null) return '—';
    if (value is bool) return value as bool ? 'Yes' : 'No';
    if (value is num) {
      final d = (value as num).toDouble();
      // Format bytes into human-readable KB/MB/GB
      if (unit == 'bytes') {
        return _formatBytes(d);
      }
      // Format ms into seconds if large
      if (unit == 'ms') {
        return _formatMs(d);
      }
      // Other numeric values
      if (d == d.truncateToDouble()) {
        return '${d.truncate()}${unit.isNotEmpty ? ' $unit' : ''}';
      }
      final s = d.toStringAsFixed(d.abs() < 1 ? 2 : 1);
      return '$s${unit.isNotEmpty ? ' $unit' : ''}';
    }
    final str = value.toString();
    return unit.isNotEmpty && str.isNotEmpty ? '$str $unit' : str;
  }

  static String _formatBytes(double bytes) {
    if (bytes >= 1e9) return '${(bytes / 1e9).toStringAsFixed(1)} GB';
    if (bytes >= 1e6) return '${(bytes / 1e6).toStringAsFixed(1)} MB';
    if (bytes >= 1e3) return '${(bytes / 1e3).toStringAsFixed(1)} KB';
    return '${bytes.truncate()} B';
  }

  static String _formatMs(double ms) {
    if (ms >= 1000) return '${(ms / 1000).toStringAsFixed(2)}s';
    return '${ms.toStringAsFixed(0)} ms';
  }

  // Normalised score string for comparisons
  String get normalisedScore {
    final s = score.toLowerCase();
    if (s == 'needswork' || s == 'needs-work' || s == 'needs_work') {
      return 'needswork';
    }
    return s;
  }
}

class Recommendation {
  final String priority; // "high", "medium", "low"
  final String message;
  final String expectedImpact;

  const Recommendation({
    required this.priority,
    required this.message,
    required this.expectedImpact,
  });

  factory Recommendation.fromJson(Map<String, dynamic> json) {
    return Recommendation(
      priority: json['priority'] as String? ?? 'low',
      message: json['message'] as String? ?? '',
      expectedImpact: json['expected_impact'] as String? ?? '',
    );
  }

  Map<String, dynamic> toJson() => {
        'priority': priority,
        'message': message,
        'expected_impact': expectedImpact,
      };

  String get normalisedPriority => priority.toLowerCase();
}

class AiRecommendation {
  final String priority; // "critical", "high", "medium", "low"
  final String title;
  final String explanation;
  final String impactEstimate;
  final List<String> implementation;
  final String? codeExample;
  final String effort; // "quick-win", "moderate", "significant"
  final String category;

  const AiRecommendation({
    required this.priority,
    required this.title,
    required this.explanation,
    required this.impactEstimate,
    required this.implementation,
    this.codeExample,
    required this.effort,
    required this.category,
  });

  factory AiRecommendation.fromJson(Map<String, dynamic> json) {
    return AiRecommendation(
      priority: json['priority'] as String? ?? 'medium',
      title: json['title'] as String? ?? '',
      explanation: json['explanation'] as String? ?? '',
      impactEstimate: json['impact_estimate'] as String? ?? '',
      implementation: (json['implementation'] as List<dynamic>? ?? [])
          .map((s) => s.toString())
          .toList(),
      codeExample: json['code_example'] as String?,
      effort: json['effort'] as String? ?? 'moderate',
      category: json['category'] as String? ?? '',
    );
  }

  Map<String, dynamic> toJson() => {
        'priority': priority,
        'title': title,
        'explanation': explanation,
        'impact_estimate': impactEstimate,
        'implementation': implementation,
        'code_example': codeExample,
        'effort': effort,
        'category': category,
      };

  String get normalisedPriority => priority.toLowerCase();
}
