import 'dart:async';
import 'package:flutter/material.dart';
import '../models/analysis_result.dart';
import '../services/webperf_service.dart';
import '../widgets/score_gauge.dart';
import '../widgets/probe_card.dart';
import '../widgets/recommendation_tile.dart';
import '../widgets/url_input_bar.dart';

enum _ScreenState { idle, loading, success, error }

class AnalysisScreen extends StatefulWidget {
  const AnalysisScreen({super.key});

  @override
  State<AnalysisScreen> createState() => _AnalysisScreenState();
}

class _AnalysisScreenState extends State<AnalysisScreen> {
  final _service = WebPerfService();

  _ScreenState _state = _ScreenState.idle;
  AnalysisResult? _result;
  String? _errorMessage;
  String? _analyzingUrl;
  String _version = '';

  // Animated dots state
  int _dotCount = 1;
  Timer? _dotTimer;

  @override
  void initState() {
    super.initState();
    _loadVersion();
  }

  Future<void> _loadVersion() async {
    final v = await _service.getVersion();
    if (mounted) setState(() => _version = v);
  }

  void _startDotAnimation() {
    _dotTimer?.cancel();
    _dotCount = 1;
    _dotTimer = Timer.periodic(const Duration(milliseconds: 500), (_) {
      if (mounted) setState(() => _dotCount = (_dotCount % 3) + 1);
    });
  }

  void _stopDotAnimation() {
    _dotTimer?.cancel();
    _dotTimer = null;
  }

  @override
  void dispose() {
    _stopDotAnimation();
    super.dispose();
  }

  Future<void> _analyze(String url, AnalysisOptions options) async {
    setState(() {
      _state = _ScreenState.loading;
      _analyzingUrl = url;
      _errorMessage = null;
      _result = null;
    });
    _startDotAnimation();

    try {
      final result = await _service.analyze(
        url,
        lighthouse: options.lighthouse,
        wcag: options.wcag,
        wcagLevel: options.wcagLevel,
        throttle: options.throttle,
      );
      if (mounted) {
        setState(() {
          _state = _ScreenState.success;
          _result = result;
        });
      }
    } catch (e) {
      if (mounted) {
        setState(() {
          _state = _ScreenState.error;
          _errorMessage = _humaniseError(e);
        });
      }
    } finally {
      _stopDotAnimation();
    }
  }

  String _humaniseError(Object e) {
    final msg = e.toString();
    if (e is WebPerfNotFoundException) {
      return 'webperf binary not found.\n\nInstall it with:\n  cargo install webperf\n\nor ensure ~/.cargo/bin is on your PATH.';
    }
    if (e is WebPerfRunException) return 'webperf exited with an error:\n$msg';
    if (e is WebPerfParseException) {
      return 'Could not parse webperf output.\nThis might be a version mismatch.\n\n$msg';
    }
    return msg;
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      backgroundColor: const Color(0xFF11111B),
      body: Column(
        children: [
          _buildTopBar(),
          const Divider(height: 1, color: Color(0xFF313244)),
          Expanded(child: _buildBody()),
        ],
      ),
    );
  }

  Widget _buildTopBar() {
    return Container(
      color: const Color(0xFF11111B),
      padding: const EdgeInsets.fromLTRB(20, 16, 20, 14),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // App title row
          Row(
            children: [
              Container(
                width: 28,
                height: 28,
                decoration: BoxDecoration(
                  color: const Color(0xFF00BCD4).withAlpha(20),
                  borderRadius: BorderRadius.circular(8),
                  border: Border.all(
                    color: const Color(0xFF00BCD4).withAlpha(60),
                  ),
                ),
                child: const Icon(
                  Icons.speed,
                  size: 16,
                  color: Color(0xFF00BCD4),
                ),
              ),
              const SizedBox(width: 10),
              const Text(
                'WebPerf',
                style: TextStyle(
                  fontFamily: 'Inter',
                  fontSize: 18,
                  fontWeight: FontWeight.w700,
                  color: Color(0xFFCDD6F4),
                  letterSpacing: -0.4,
                ),
              ),
              const Spacer(),
              if (_version.isNotEmpty)
                Text(
                  _version,
                  style: const TextStyle(
                    fontFamily: 'JetBrainsMono',
                    fontSize: 11,
                    color: Color(0xFF45475A),
                  ),
                ),
            ],
          ),
          const SizedBox(height: 14),
          // URL input
          UrlInputBar(
            isLoading: _state == _ScreenState.loading,
            onAnalyze: _analyze,
          ),
        ],
      ),
    );
  }

  Widget _buildBody() {
    return switch (_state) {
      _ScreenState.idle => _buildIdlePlaceholder(),
      _ScreenState.loading => _buildLoadingView(),
      _ScreenState.success => _buildResultsView(_result!),
      _ScreenState.error => _buildErrorView(),
    };
  }

  // ---------------------------------------------------------------------------
  // Idle state
  // ---------------------------------------------------------------------------
  Widget _buildIdlePlaceholder() {
    return Center(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Container(
            width: 80,
            height: 80,
            decoration: BoxDecoration(
              color: const Color(0xFF00BCD4).withAlpha(12),
              shape: BoxShape.circle,
              border: Border.all(
                color: const Color(0xFF00BCD4).withAlpha(40),
                width: 1.5,
              ),
            ),
            child: const Icon(Icons.speed, size: 40, color: Color(0xFF00BCD4)),
          ),
          const SizedBox(height: 20),
          const Text(
            'Enter a URL to analyze',
            style: TextStyle(
              fontFamily: 'Inter',
              fontSize: 18,
              fontWeight: FontWeight.w600,
              color: Color(0xFFCDD6F4),
            ),
          ),
          const SizedBox(height: 8),
          const Text(
            'WebPerf measures Core Web Vitals, network performance,\naccessibility, SEO, and more.',
            textAlign: TextAlign.center,
            style: TextStyle(
              fontFamily: 'Inter',
              fontSize: 13,
              color: Color(0xFF7F849C),
              height: 1.5,
            ),
          ),
          const SizedBox(height: 32),
          _buildCapabilityChips(),
        ],
      ),
    );
  }

  Widget _buildCapabilityChips() {
    const chips = [
      (Icons.network_check, 'Network'),
      (Icons.web, 'Core Web Vitals'),
      (Icons.accessibility, 'Accessibility'),
      (Icons.search, 'SEO'),
      (Icons.code, 'Coverage'),
      (Icons.shield, 'Security'),
    ];
    return Wrap(
      spacing: 8,
      runSpacing: 8,
      alignment: WrapAlignment.center,
      children: chips
          .map((c) => Container(
                padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
                decoration: BoxDecoration(
                  color: const Color(0xFF1E1E2E),
                  borderRadius: BorderRadius.circular(20),
                  border:
                      Border.all(color: const Color(0xFF313244), width: 1),
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(c.$1, size: 12, color: const Color(0xFF7F849C)),
                    const SizedBox(width: 6),
                    Text(
                      c.$2,
                      style: const TextStyle(
                        fontFamily: 'Inter',
                        fontSize: 12,
                        color: Color(0xFF7F849C),
                      ),
                    ),
                  ],
                ),
              ))
          .toList(),
    );
  }

  // ---------------------------------------------------------------------------
  // Loading state
  // ---------------------------------------------------------------------------
  Widget _buildLoadingView() {
    final dots = '.' * _dotCount;
    return Center(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          SizedBox(
            width: 60,
            height: 60,
            child: CircularProgressIndicator(
              strokeWidth: 3,
              valueColor: AlwaysStoppedAnimation<Color>(
                const Color(0xFF00BCD4).withAlpha(200),
              ),
            ),
          ),
          const SizedBox(height: 24),
          Text(
            'Analyzing$dots',
            style: const TextStyle(
              fontFamily: 'Inter',
              fontSize: 16,
              fontWeight: FontWeight.w500,
              color: Color(0xFFCDD6F4),
            ),
          ),
          if (_analyzingUrl != null) ...[
            const SizedBox(height: 6),
            Text(
              _analyzingUrl!,
              style: const TextStyle(
                fontFamily: 'JetBrainsMono',
                fontSize: 12,
                color: Color(0xFF7F849C),
              ),
            ),
          ],
          const SizedBox(height: 16),
          const Text(
            'Running probes — this may take 10–30 seconds',
            style: TextStyle(
              fontFamily: 'Inter',
              fontSize: 12,
              color: Color(0xFF45475A),
            ),
          ),
        ],
      ),
    );
  }

  // ---------------------------------------------------------------------------
  // Error state
  // ---------------------------------------------------------------------------
  Widget _buildErrorView() {
    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 500),
        child: Padding(
          padding: const EdgeInsets.all(32),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              const Icon(Icons.error_outline,
                  size: 48, color: Color(0xFFF38BA8)),
              const SizedBox(height: 16),
              const Text(
                'Analysis failed',
                style: TextStyle(
                  fontFamily: 'Inter',
                  fontSize: 18,
                  fontWeight: FontWeight.w600,
                  color: Color(0xFFF38BA8),
                ),
              ),
              const SizedBox(height: 12),
              Container(
                width: double.infinity,
                padding: const EdgeInsets.all(16),
                decoration: BoxDecoration(
                  color: const Color(0xFFF38BA8).withAlpha(12),
                  borderRadius: BorderRadius.circular(10),
                  border: Border.all(
                    color: const Color(0xFFF38BA8).withAlpha(40),
                  ),
                ),
                child: Text(
                  _errorMessage ?? 'An unknown error occurred.',
                  style: const TextStyle(
                    fontFamily: 'JetBrainsMono',
                    fontSize: 12,
                    color: Color(0xFFCDD6F4),
                    height: 1.6,
                  ),
                ),
              ),
              const SizedBox(height: 20),
              ElevatedButton.icon(
                onPressed: () => setState(() => _state = _ScreenState.idle),
                icon: const Icon(Icons.refresh, size: 16),
                label: const Text('Try Again'),
              ),
            ],
          ),
        ),
      ),
    );
  }

  // ---------------------------------------------------------------------------
  // Results view
  // ---------------------------------------------------------------------------
  Widget _buildResultsView(AnalysisResult result) {
    return SingleChildScrollView(
      padding: const EdgeInsets.fromLTRB(20, 20, 20, 40),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // Score section
          _buildScoreSection(result),
          const SizedBox(height: 28),

          // Probe grid
          _buildSectionHeader('Probe Results', Icons.analytics_outlined,
              '${result.probes.length} probes'),
          const SizedBox(height: 12),
          _buildProbeGrid(result.probes),
          const SizedBox(height: 28),

          // Recommendations
          _buildSectionHeader('Recommendations', Icons.lightbulb_outline,
              '${result.recommendations.length} items'),
          const SizedBox(height: 12),
          _buildRecommendationsSection(result),
        ],
      ),
    );
  }

  Widget _buildScoreSection(AnalysisResult result) {
    return Container(
      padding: const EdgeInsets.all(24),
      decoration: BoxDecoration(
        color: const Color(0xFF1E1E2E),
        borderRadius: BorderRadius.circular(16),
        border: Border.all(color: const Color(0xFF313244)),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.center,
        children: [
          ScoreGauge(
            score: result.overallScore,
            grade: result.grade,
            size: 180,
          ),
          const SizedBox(width: 32),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  result.url,
                  style: const TextStyle(
                    fontFamily: 'JetBrainsMono',
                    fontSize: 13,
                    color: Color(0xFF00BCD4),
                  ),
                  overflow: TextOverflow.ellipsis,
                ),
                const SizedBox(height: 6),
                Text(
                  _formatTimestamp(result.timestamp),
                  style: const TextStyle(
                    fontFamily: 'Inter',
                    fontSize: 12,
                    color: Color(0xFF7F849C),
                  ),
                ),
                const SizedBox(height: 20),
                _buildScoreSummaryRow(result),
              ],
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildScoreSummaryRow(AnalysisResult result) {
    // Count metrics by score across all probes
    int good = 0, needsWork = 0, poor = 0;
    for (final probe in result.probes) {
      for (final metric in probe.metrics) {
        switch (metric.normalisedScore) {
          case 'good':
            good++;
          case 'needswork':
            needsWork++;
          case 'poor':
            poor++;
        }
      }
    }
    final total = good + needsWork + poor;

    return Wrap(
      spacing: 16,
      runSpacing: 8,
      children: [
        _ScorePill(label: 'Good', count: good, total: total,
            color: const Color(0xFFA6E3A1)),
        _ScorePill(label: 'Needs Work', count: needsWork, total: total,
            color: const Color(0xFFF9E2AF)),
        _ScorePill(label: 'Poor', count: poor, total: total,
            color: const Color(0xFFF38BA8)),
      ],
    );
  }

  Widget _buildSectionHeader(String title, IconData icon, String badge) {
    return Row(
      children: [
        Icon(icon, size: 16, color: const Color(0xFF00BCD4)),
        const SizedBox(width: 8),
        Text(
          title,
          style: const TextStyle(
            fontFamily: 'Inter',
            fontSize: 15,
            fontWeight: FontWeight.w600,
            color: Color(0xFFCDD6F4),
          ),
        ),
        const SizedBox(width: 8),
        Container(
          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
          decoration: BoxDecoration(
            color: const Color(0xFF313244),
            borderRadius: BorderRadius.circular(12),
          ),
          child: Text(
            badge,
            style: const TextStyle(
              fontFamily: 'Inter',
              fontSize: 11,
              color: Color(0xFF7F849C),
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildProbeGrid(List<ProbeResult> probes) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final width = constraints.maxWidth;
        // 2 columns if wide enough, otherwise 1
        final columns = width >= 700 ? (width >= 1100 ? 3 : 2) : 1;
        final itemWidth = (width - (columns - 1) * 12) / columns;

        return Wrap(
          spacing: 12,
          runSpacing: 12,
          children: probes.map((probe) {
            return SizedBox(
              width: itemWidth,
              child: ProbeCard(probe: probe),
            );
          }).toList(),
        );
      },
    );
  }

  Widget _buildRecommendationsSection(AnalysisResult result) {
    return Container(
      padding: const EdgeInsets.all(20),
      decoration: BoxDecoration(
        color: const Color(0xFF1E1E2E),
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: const Color(0xFF313244)),
      ),
      child: RecommendationsPanel(recommendations: result.recommendations),
    );
  }

  String _formatTimestamp(String ts) {
    // ts is ISO8601; do a simple parse and format
    try {
      final dt = DateTime.parse(ts).toLocal();
      String pad(int n) => n.toString().padLeft(2, '0');
      return '${dt.year}-${pad(dt.month)}-${pad(dt.day)}  '
          '${pad(dt.hour)}:${pad(dt.minute)}:${pad(dt.second)}';
    } catch (_) {
      return ts;
    }
  }
}

// ---------------------------------------------------------------------------
// Helper widgets
// ---------------------------------------------------------------------------

class _ScorePill extends StatelessWidget {
  final String label;
  final int count;
  final int total;
  final Color color;

  const _ScorePill({
    required this.label,
    required this.count,
    required this.total,
    required this.color,
  });

  @override
  Widget build(BuildContext context) {
    final pct = total > 0 ? (count / total * 100).toStringAsFixed(0) : '0';
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        Container(
          width: 8,
          height: 8,
          decoration: BoxDecoration(color: color, shape: BoxShape.circle),
        ),
        const SizedBox(width: 6),
        Text(
          '$label  ',
          style: const TextStyle(
            fontFamily: 'Inter',
            fontSize: 12,
            color: Color(0xFF7F849C),
          ),
        ),
        Text(
          '$count',
          style: TextStyle(
            fontFamily: 'Inter',
            fontSize: 13,
            fontWeight: FontWeight.w600,
            color: color,
          ),
        ),
        Text(
          '  ($pct%)',
          style: const TextStyle(
            fontFamily: 'Inter',
            fontSize: 11,
            color: Color(0xFF45475A),
          ),
        ),
      ],
    );
  }
}
