class AnalysisResult {
  final String url;
  final String timestamp;
  final List<ProbeResult> probes;
  final double overallScore;
  final String grade;
  final List<Recommendation> recommendations;

  const AnalysisResult({
    required this.url,
    required this.timestamp,
    required this.probes,
    required this.overallScore,
    required this.grade,
    required this.recommendations,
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
    if (value is double) {
      final d = value as double;
      if (d == d.truncateToDouble()) {
        return '${d.truncate()}${unit.isNotEmpty ? ' $unit' : ''}';
      }
      // Round to reasonable decimal places
      final s = d.toStringAsFixed(1);
      return '${s.endsWith('.0') ? s.substring(0, s.length - 2) : s}${unit.isNotEmpty ? ' $unit' : ''}';
    }
    if (value is int) {
      return '$value${unit.isNotEmpty ? ' $unit' : ''}';
    }
    final str = value.toString();
    return unit.isNotEmpty && str.isNotEmpty ? '$str $unit' : str;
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
