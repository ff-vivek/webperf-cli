import 'dart:async';
import 'dart:io';
import 'package:flutter/material.dart';
import '../models/analysis_result.dart';
import '../services/history_service.dart';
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
  final _history = HistoryService();

  _ScreenState _state = _ScreenState.idle;
  AnalysisResult? _result;
  String? _errorMessage;
  String? _analyzingUrl;
  String _version = '';
  List<AnalysisResult> _pastResults = []; // unique URLs (latest per URL)
  List<AnalysisResult> _urlHistory = []; // all results for current URL
  AnalysisOptions _lastOptions = const AnalysisOptions();
  AnalysisResult? _compareWith; // second result for comparison mode

  // Animated dots state
  int _dotCount = 1;
  Timer? _dotTimer;

  @override
  void initState() {
    super.initState();
    _loadVersion();
    _loadHistory();
  }

  Future<void> _loadVersion() async {
    final v = await _service.getVersion();
    if (mounted) setState(() => _version = v);
  }

  Future<void> _loadHistory() async {
    final results = await _history.getLatestPerUrl();
    if (mounted) setState(() => _pastResults = results);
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
      _lastOptions = options;
    });
    _startDotAnimation();

    try {
      final result = await _service.analyze(
        url,
        lighthouse: options.lighthouse,
        wcag: options.wcag,
        wcagLevel: options.wcagLevel,
        throttle: options.throttle,
        ai: options.ai,
        aiModel: options.aiModel,
        aiDetail: options.aiDetail,
        probes: options.probes,
        flutterMode: options.flutterMode,
        crawl: options.crawl,
        crawlDepth: options.crawlDepth,
        crawlMaxPages: options.crawlMaxPages,
        timeout: options.timeout,
        budget: options.budget,
        region: options.region,
        warm: options.warm,
      );
      // Save to history
      await _history.save(result);
      await _loadHistory();
      final urlHist = await _history.getHistoryForUrl(result.url);
      if (mounted) {
        setState(() {
          _state = _ScreenState.success;
          _result = result;
          _urlHistory = urlHist;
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

  Future<void> _viewResult(AnalysisResult result) async {
    final urlHist = await _history.getHistoryForUrl(result.url);
    setState(() {
      _state = _ScreenState.success;
      _result = result;
      _urlHistory = urlHist;
    });
  }

  void _goHome() {
    setState(() {
      _state = _ScreenState.idle;
      _result = null;
      _urlHistory = [];
      _compareWith = null;
    });
  }

  void _recheck() {
    if (_result != null) {
      _analyze(_result!.url, _lastOptions);
    }
  }

  void _toggleCompare(AnalysisResult other) {
    setState(() {
      if (_compareWith?.timestamp == other.timestamp) {
        _compareWith = null; // deselect
      } else {
        _compareWith = other;
      }
    });
  }

  void _clearCompare() {
    setState(() => _compareWith = null);
  }

  Future<void> _deleteHistory(String url) async {
    await _history.delete(url);
    await _loadHistory();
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
              // Clickable logo to go home
              GestureDetector(
                onTap: _state != _ScreenState.loading ? _goHome : null,
                child: MouseRegion(
                  cursor: _state != _ScreenState.loading
                      ? SystemMouseCursors.click
                      : SystemMouseCursors.basic,
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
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
                    ],
                  ),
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
      _ScreenState.idle => _buildHomePage(),
      _ScreenState.loading => _buildLoadingView(),
      _ScreenState.success => _buildResultsView(_result!),
      _ScreenState.error => _buildErrorView(),
    };
  }

  // ---------------------------------------------------------------------------
  // Home page — history list or empty placeholder
  // ---------------------------------------------------------------------------
  Widget _buildHomePage() {
    if (_pastResults.isEmpty) {
      return _buildEmptyPlaceholder();
    }
    return _buildHistoryList();
  }

  Widget _buildEmptyPlaceholder() {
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

  Widget _buildHistoryList() {
    return SingleChildScrollView(
      padding: const EdgeInsets.fromLTRB(20, 20, 20, 40),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // Section header
          Row(
            children: [
              const Icon(Icons.history, size: 16, color: Color(0xFF00BCD4)),
              const SizedBox(width: 8),
              const Text(
                'Recent Reports',
                style: TextStyle(
                  fontFamily: 'Inter',
                  fontSize: 15,
                  fontWeight: FontWeight.w600,
                  color: Color(0xFFCDD6F4),
                ),
              ),
              const SizedBox(width: 8),
              Container(
                padding:
                    const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
                decoration: BoxDecoration(
                  color: const Color(0xFF313244),
                  borderRadius: BorderRadius.circular(12),
                ),
                child: Text(
                  '${_pastResults.length} sites',
                  style: const TextStyle(
                    fontFamily: 'Inter',
                    fontSize: 11,
                    color: Color(0xFF7F849C),
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 16),

          // Grid of site cards
          LayoutBuilder(
            builder: (context, constraints) {
              final width = constraints.maxWidth;
              final columns = width >= 900 ? 3 : (width >= 550 ? 2 : 1);
              final itemWidth = (width - (columns - 1) * 12) / columns;

              return Wrap(
                spacing: 12,
                runSpacing: 12,
                children: _pastResults.map((result) {
                  return SizedBox(
                    width: itemWidth,
                    child: _HistoryCard(
                      result: result,
                      onTap: () => _viewResult(result),
                      onDelete: () => _deleteHistory(result.url),
                      formatTimestamp: _formatTimestamp,
                    ),
                  );
                }).toList(),
              );
            },
          ),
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
                padding:
                    const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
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
            'Running probes — this may take 10-30 seconds',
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
                onPressed: _goHome,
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

          // History comparison (show if more than 1 run)
          if (_urlHistory.length > 1) ...[
            const SizedBox(height: 28),
            _buildSectionHeader('Performance History', Icons.timeline, '${_urlHistory.length} runs'),
            const SizedBox(height: 12),
            _buildHistoryTimeline(),
          ],

          // Comparison view
          if (_compareWith != null) ...[
            const SizedBox(height: 28),
            Row(
              children: [
                _buildSectionHeader('Comparison', Icons.compare_arrows, 'vs previous run'),
                const Spacer(),
                GestureDetector(
                  onTap: _clearCompare,
                  child: MouseRegion(
                    cursor: SystemMouseCursors.click,
                    child: Container(
                      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
                      decoration: BoxDecoration(
                        color: const Color(0xFF313244),
                        borderRadius: BorderRadius.circular(6),
                      ),
                      child: const Text('Close', style: TextStyle(fontFamily: 'Inter', fontSize: 11, color: Color(0xFF7F849C))),
                    ),
                  ),
                ),
              ],
            ),
            const SizedBox(height: 12),
            _buildComparisonView(result, _compareWith!),
          ],

          // Screenshots filmstrip
          if (result.screenshots.isNotEmpty) ...[
            const SizedBox(height: 28),
            _buildSectionHeader('Page Load Filmstrip', Icons.camera_alt_outlined, '${result.screenshots.length} frames'),
            const SizedBox(height: 12),
            _buildScreenshotFilmstrip(result.screenshots),
          ],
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

          // AI Recommendations
          if (result.aiRecommendations.isNotEmpty) ...[
            const SizedBox(height: 28),
            _buildSectionHeader('AI-Powered Insights', Icons.auto_awesome,
                '${result.aiRecommendations.length} items'),
            const SizedBox(height: 12),
            Container(
              padding: const EdgeInsets.all(20),
              decoration: BoxDecoration(
                color: const Color(0xFF1E1E2E),
                borderRadius: BorderRadius.circular(12),
                border: Border.all(
                  color: const Color(0xFF00BCD4).withAlpha(40),
                ),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      Container(
                        padding: const EdgeInsets.symmetric(
                            horizontal: 8, vertical: 3),
                        decoration: BoxDecoration(
                          color: const Color(0xFF00BCD4).withAlpha(20),
                          borderRadius: BorderRadius.circular(6),
                        ),
                        child: const Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Icon(Icons.auto_awesome,
                                size: 12, color: Color(0xFF00BCD4)),
                            SizedBox(width: 4),
                            Text(
                              'Powered by Claude',
                              style: TextStyle(
                                fontFamily: 'Inter',
                                fontSize: 10,
                                fontWeight: FontWeight.w600,
                                color: Color(0xFF00BCD4),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ],
                  ),
                  const SizedBox(height: 14),
                  AiRecommendationsPanel(
                      recommendations: result.aiRecommendations),
                ],
              ),
            ),
          ],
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
                Row(
                  children: [
                    Text(
                      _formatTimestamp(result.timestamp),
                      style: const TextStyle(
                        fontFamily: 'Inter',
                        fontSize: 12,
                        color: Color(0xFF7F849C),
                      ),
                    ),
                    if (_urlHistory.length > 1) ...[
                      const SizedBox(width: 10),
                      Container(
                        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
                        decoration: BoxDecoration(
                          color: const Color(0xFF313244),
                          borderRadius: BorderRadius.circular(12),
                        ),
                        child: Text(
                          '${_urlHistory.length} runs',
                          style: const TextStyle(
                            fontFamily: 'Inter',
                            fontSize: 10,
                            color: Color(0xFF7F849C),
                          ),
                        ),
                      ),
                    ],
                  ],
                ),
                const SizedBox(height: 16),
                _buildScoreSummaryRow(result),
                const SizedBox(height: 16),
                Row(
                  children: [
                    _ActionButton(
                      icon: Icons.refresh,
                      label: 'Recheck',
                      onTap: _recheck,
                      color: const Color(0xFF00BCD4),
                    ),
                    const SizedBox(width: 10),
                    _ActionButton(
                      icon: Icons.home_outlined,
                      label: 'Home',
                      onTap: _goHome,
                      color: const Color(0xFF7F849C),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildScoreSummaryRow(AnalysisResult result) {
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
        _ScorePill(
            label: 'Good',
            count: good,
            total: total,
            color: const Color(0xFFA6E3A1)),
        _ScorePill(
            label: 'Needs Work',
            count: needsWork,
            total: total,
            color: const Color(0xFFF9E2AF)),
        _ScorePill(
            label: 'Poor',
            count: poor,
            total: total,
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

  Widget _buildScreenshotFilmstrip(List<ScreenshotEntry> screenshots) {
    return Container(
      padding: const EdgeInsets.all(20),
      decoration: BoxDecoration(
        color: const Color(0xFF1E1E2E),
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: const Color(0xFF313244)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // Timeline bar showing screenshot positions
          SizedBox(
            height: 30,
            child: CustomPaint(
              painter: _TimelinePainter(screenshots),
              size: const Size(double.infinity, 30),
            ),
          ),
          const SizedBox(height: 12),
          // Horizontal scrollable filmstrip of screenshot thumbnails
          SizedBox(
            height: 200,
            child: ListView.separated(
              scrollDirection: Axis.horizontal,
              itemCount: screenshots.length,
              separatorBuilder: (_, __) => const SizedBox(width: 12),
              itemBuilder: (context, index) {
                final ss = screenshots[index];
                final file = File(ss.path);
                return GestureDetector(
                  onTap: () => _showScreenshotDialog(context, ss),
                  child: Column(
                    children: [
                      // Thumbnail
                      Container(
                        width: 260,
                        height: 150,
                        decoration: BoxDecoration(
                          borderRadius: BorderRadius.circular(8),
                          border: Border.all(color: const Color(0xFF313244)),
                        ),
                        child: ClipRRect(
                          borderRadius: BorderRadius.circular(7),
                          child: file.existsSync()
                              ? Image.file(file, fit: BoxFit.cover)
                              : const Center(
                                  child: Icon(Icons.broken_image, color: Color(0xFF45475A)),
                                ),
                        ),
                      ),
                      const SizedBox(height: 8),
                      // Time label
                      Text(
                        '${ss.elapsedMs}ms',
                        style: const TextStyle(
                          fontFamily: 'JetBrainsMono',
                          fontSize: 12,
                          fontWeight: FontWeight.w700,
                          color: Color(0xFF00BCD4),
                        ),
                      ),
                      Text(
                        ss.label.replaceAll('-', ' '),
                        style: const TextStyle(
                          fontFamily: 'Inter',
                          fontSize: 10,
                          color: Color(0xFF7F849C),
                        ),
                      ),
                    ],
                  ),
                );
              },
            ),
          ),
        ],
      ),
    );
  }

  void _showScreenshotDialog(BuildContext context, ScreenshotEntry ss) {
    final file = File(ss.path);
    if (!file.existsSync()) return;
    showDialog(
      context: context,
      builder: (ctx) => Dialog(
        backgroundColor: const Color(0xFF1E1E2E),
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Row(
                children: [
                  Text(
                    '${ss.elapsedMs}ms — ${ss.label.replaceAll('-', ' ')}',
                    style: const TextStyle(
                      fontFamily: 'JetBrainsMono',
                      fontSize: 14,
                      color: Color(0xFF00BCD4),
                    ),
                  ),
                  const Spacer(),
                  IconButton(
                    icon: const Icon(Icons.close, color: Color(0xFF7F849C), size: 18),
                    onPressed: () => Navigator.of(ctx).pop(),
                  ),
                ],
              ),
              const SizedBox(height: 8),
              ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 900, maxHeight: 600),
                child: Image.file(file, fit: BoxFit.contain),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildHistoryTimeline() {
    return Container(
      padding: const EdgeInsets.all(20),
      decoration: BoxDecoration(
        color: const Color(0xFF1E1E2E),
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: const Color(0xFF313244)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // Score chart
          SizedBox(
            height: 120,
            child: CustomPaint(
              painter: _ScoreChartPainter(_urlHistory),
              size: const Size(double.infinity, 120),
            ),
          ),
          const SizedBox(height: 16),
          // List of past runs
          ..._urlHistory.asMap().entries.map((entry) {
            final i = entry.key;
            final r = entry.value;
            final isSelected = r.timestamp == _result?.timestamp;
            final scoreDiff = i < _urlHistory.length - 1
                ? r.overallScore - _urlHistory[i + 1].overallScore
                : 0.0;
            final diffStr = scoreDiff > 0
                ? '+${scoreDiff.toStringAsFixed(0)}'
                : scoreDiff < 0
                    ? scoreDiff.toStringAsFixed(0)
                    : '';
            final diffColor = scoreDiff > 0
                ? const Color(0xFFA6E3A1)
                : scoreDiff < 0
                    ? const Color(0xFFF38BA8)
                    : const Color(0xFF7F849C);

            return GestureDetector(
              onTap: () => _viewResult(r),
              child: MouseRegion(
                cursor: SystemMouseCursors.click,
                child: Container(
                  margin: const EdgeInsets.only(bottom: 6),
                  padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
                  decoration: BoxDecoration(
                    color: isSelected
                        ? const Color(0xFF00BCD4).withAlpha(15)
                        : Colors.transparent,
                    borderRadius: BorderRadius.circular(8),
                    border: isSelected
                        ? Border.all(color: const Color(0xFF00BCD4).withAlpha(60))
                        : null,
                  ),
                  child: Row(
                    children: [
                      // Run number
                      Container(
                        width: 28,
                        height: 28,
                        decoration: BoxDecoration(
                          shape: BoxShape.circle,
                          color: isSelected
                              ? const Color(0xFF00BCD4).withAlpha(30)
                              : const Color(0xFF313244),
                        ),
                        child: Center(
                          child: Text(
                            '#${_urlHistory.length - i}',
                            style: TextStyle(
                              fontFamily: 'Inter',
                              fontSize: 10,
                              fontWeight: FontWeight.w700,
                              color: isSelected
                                  ? const Color(0xFF00BCD4)
                                  : const Color(0xFF7F849C),
                            ),
                          ),
                        ),
                      ),
                      const SizedBox(width: 12),
                      // Score
                      Text(
                        '${r.overallScore.round()}',
                        style: TextStyle(
                          fontFamily: 'Inter',
                          fontSize: 18,
                          fontWeight: FontWeight.w800,
                          color: isSelected
                              ? const Color(0xFF00BCD4)
                              : const Color(0xFFCDD6F4),
                        ),
                      ),
                      const SizedBox(width: 6),
                      Text(
                        r.grade,
                        style: TextStyle(
                          fontFamily: 'Inter',
                          fontSize: 13,
                          fontWeight: FontWeight.w700,
                          color: _gradeColor(r.grade),
                        ),
                      ),
                      if (diffStr.isNotEmpty) ...[
                        const SizedBox(width: 10),
                        Container(
                          padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                          decoration: BoxDecoration(
                            color: diffColor.withAlpha(20),
                            borderRadius: BorderRadius.circular(4),
                          ),
                          child: Text(
                            diffStr,
                            style: TextStyle(
                              fontFamily: 'Inter',
                              fontSize: 11,
                              fontWeight: FontWeight.w700,
                              color: diffColor,
                            ),
                          ),
                        ),
                      ],
                      const Spacer(),
                      // Timestamp
                      Text(
                        _formatTimestamp(r.timestamp),
                        style: const TextStyle(
                          fontFamily: 'Inter',
                          fontSize: 11,
                          color: Color(0xFF7F849C),
                        ),
                      ),
                      if (isSelected) ...[
                        const SizedBox(width: 8),
                        Container(
                          padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                          decoration: BoxDecoration(
                            color: const Color(0xFF00BCD4).withAlpha(20),
                            borderRadius: BorderRadius.circular(4),
                          ),
                          child: const Text(
                            'viewing',
                            style: TextStyle(
                              fontFamily: 'Inter',
                              fontSize: 9,
                              fontWeight: FontWeight.w700,
                              color: Color(0xFF00BCD4),
                            ),
                          ),
                        ),
                      ] else ...[
                        const SizedBox(width: 8),
                        GestureDetector(
                          onTap: () => _toggleCompare(r),
                          child: MouseRegion(
                            cursor: SystemMouseCursors.click,
                            child: Container(
                              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                              decoration: BoxDecoration(
                                color: _compareWith?.timestamp == r.timestamp
                                    ? const Color(0xFFF9E2AF).withAlpha(20)
                                    : const Color(0xFF313244),
                                borderRadius: BorderRadius.circular(4),
                                border: _compareWith?.timestamp == r.timestamp
                                    ? Border.all(color: const Color(0xFFF9E2AF).withAlpha(60))
                                    : null,
                              ),
                              child: Text(
                                _compareWith?.timestamp == r.timestamp ? 'comparing' : 'compare',
                                style: TextStyle(
                                  fontFamily: 'Inter',
                                  fontSize: 9,
                                  fontWeight: FontWeight.w700,
                                  color: _compareWith?.timestamp == r.timestamp
                                      ? const Color(0xFFF9E2AF)
                                      : const Color(0xFF7F849C),
                                ),
                              ),
                            ),
                          ),
                        ),
                      ],
                    ],
                  ),
                ),
              ),
            );
          }),
        ],
      ),
    );
  }

  // ---------------------------------------------------------------------------
  // Comparison view
  // ---------------------------------------------------------------------------

  Widget _buildComparisonView(AnalysisResult current, AnalysisResult baseline) {
    final scoreDiff = current.overallScore - baseline.overallScore;
    final scoreColor = scoreDiff > 0
        ? const Color(0xFFA6E3A1)
        : scoreDiff < 0
            ? const Color(0xFFF38BA8)
            : const Color(0xFF7F849C);

    return Container(
      margin: const EdgeInsets.only(top: 16),
      padding: const EdgeInsets.all(16),
      decoration: BoxDecoration(
        color: const Color(0xFF1E1E2E),
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: const Color(0xFFF9E2AF).withAlpha(40)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // Header with gradient accent
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
            decoration: BoxDecoration(
              gradient: LinearGradient(
                colors: [
                  const Color(0xFFF9E2AF).withAlpha(20),
                  const Color(0xFFCBA6F7).withAlpha(15),
                  Colors.transparent,
                ],
              ),
              borderRadius: BorderRadius.circular(8),
            ),
            child: Row(
              children: [
                ShaderMask(
                  shaderCallback: (bounds) => const LinearGradient(
                    colors: [Color(0xFFF9E2AF), Color(0xFFCBA6F7)],
                  ).createShader(bounds),
                  child: const Icon(Icons.compare_arrows, color: Colors.white, size: 20),
                ),
                const SizedBox(width: 10),
                ShaderMask(
                  shaderCallback: (bounds) => const LinearGradient(
                    colors: [Color(0xFFF9E2AF), Color(0xFFCBA6F7)],
                  ).createShader(bounds),
                  child: const Text(
                    'Run Comparison',
                    style: TextStyle(
                      fontFamily: 'Inter',
                      fontSize: 15,
                      fontWeight: FontWeight.w800,
                      color: Colors.white,
                    ),
                  ),
                ),
                const Spacer(),
                GestureDetector(
                  onTap: _clearCompare,
                  child: MouseRegion(
                    cursor: SystemMouseCursors.click,
                    child: Container(
                      padding: const EdgeInsets.all(4),
                      decoration: BoxDecoration(
                        color: const Color(0xFF313244),
                        borderRadius: BorderRadius.circular(6),
                      ),
                      child: const Icon(Icons.close, color: Color(0xFF7F849C), size: 14),
                    ),
                  ),
                ),
              ],
            ),
          ),
          const SizedBox(height: 16),

          // Score comparison cards
          Row(
            children: [
              // Current score card
              Expanded(
                child: Container(
                  padding: const EdgeInsets.all(14),
                  decoration: BoxDecoration(
                    gradient: LinearGradient(
                      begin: Alignment.topLeft,
                      end: Alignment.bottomRight,
                      colors: [
                        const Color(0xFF89B4FA).withAlpha(15),
                        const Color(0xFF181825),
                      ],
                    ),
                    borderRadius: BorderRadius.circular(10),
                    border: Border.all(color: const Color(0xFF89B4FA).withAlpha(40)),
                  ),
                  child: Column(
                    children: [
                      Row(
                        mainAxisAlignment: MainAxisAlignment.center,
                        children: [
                          Container(
                            width: 6, height: 6,
                            decoration: const BoxDecoration(color: Color(0xFF89B4FA), shape: BoxShape.circle),
                          ),
                          const SizedBox(width: 6),
                          const Text('CURRENT', style: TextStyle(fontFamily: 'Inter', fontSize: 9, fontWeight: FontWeight.w800, letterSpacing: 1.2, color: Color(0xFF89B4FA))),
                        ],
                      ),
                      const SizedBox(height: 8),
                      Text(
                        current.overallScore.toStringAsFixed(0),
                        style: const TextStyle(fontFamily: 'JetBrains Mono', fontSize: 28, fontWeight: FontWeight.w800, color: Color(0xFFCDD6F4)),
                      ),
                      Text(current.grade, style: TextStyle(fontFamily: 'Inter', fontSize: 12, fontWeight: FontWeight.w700, color: _gradeColor(current.grade))),
                    ],
                  ),
                ),
              ),
              const SizedBox(width: 12),
              // Diff badge
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
                decoration: BoxDecoration(
                  color: scoreColor.withAlpha(15),
                  borderRadius: BorderRadius.circular(10),
                  border: Border.all(color: scoreColor.withAlpha(60)),
                ),
                child: Column(
                  children: [
                    Icon(
                      scoreDiff > 0 ? Icons.trending_up : scoreDiff < 0 ? Icons.trending_down : Icons.trending_flat,
                      color: scoreColor,
                      size: 22,
                    ),
                    const SizedBox(height: 4),
                    Text(
                      '${scoreDiff > 0 ? '+' : ''}${scoreDiff.toStringAsFixed(0)}',
                      style: TextStyle(fontFamily: 'JetBrains Mono', fontSize: 16, fontWeight: FontWeight.w800, color: scoreColor),
                    ),
                  ],
                ),
              ),
              const SizedBox(width: 12),
              // Baseline score card
              Expanded(
                child: Container(
                  padding: const EdgeInsets.all(14),
                  decoration: BoxDecoration(
                    gradient: LinearGradient(
                      begin: Alignment.topLeft,
                      end: Alignment.bottomRight,
                      colors: [
                        const Color(0xFF7F849C).withAlpha(15),
                        const Color(0xFF181825),
                      ],
                    ),
                    borderRadius: BorderRadius.circular(10),
                    border: Border.all(color: const Color(0xFF7F849C).withAlpha(30)),
                  ),
                  child: Column(
                    children: [
                      Row(
                        mainAxisAlignment: MainAxisAlignment.center,
                        children: [
                          Container(
                            width: 6, height: 6,
                            decoration: const BoxDecoration(color: Color(0xFF7F849C), shape: BoxShape.circle),
                          ),
                          const SizedBox(width: 6),
                          const Text('BASELINE', style: TextStyle(fontFamily: 'Inter', fontSize: 9, fontWeight: FontWeight.w800, letterSpacing: 1.2, color: Color(0xFF7F849C))),
                        ],
                      ),
                      const SizedBox(height: 8),
                      Text(
                        baseline.overallScore.toStringAsFixed(0),
                        style: const TextStyle(fontFamily: 'JetBrains Mono', fontSize: 28, fontWeight: FontWeight.w800, color: Color(0xFF7F849C)),
                      ),
                      Text(baseline.grade, style: TextStyle(fontFamily: 'Inter', fontSize: 12, fontWeight: FontWeight.w700, color: _gradeColor(baseline.grade).withAlpha(150))),
                    ],
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 16),

          // Column headers
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 6),
            decoration: BoxDecoration(
              color: const Color(0xFF181825),
              borderRadius: BorderRadius.circular(6),
            ),
            child: const Row(
              children: [
                Expanded(flex: 3, child: Text('METRIC', style: TextStyle(fontFamily: 'Inter', fontSize: 9, fontWeight: FontWeight.w800, letterSpacing: 1.0, color: Color(0xFF585B70)))),
                Expanded(flex: 2, child: Text('CURRENT', style: TextStyle(fontFamily: 'Inter', fontSize: 9, fontWeight: FontWeight.w800, letterSpacing: 1.0, color: Color(0xFF89B4FA)), textAlign: TextAlign.right)),
                Expanded(flex: 2, child: Text('BASELINE', style: TextStyle(fontFamily: 'Inter', fontSize: 9, fontWeight: FontWeight.w800, letterSpacing: 1.0, color: Color(0xFF585B70)), textAlign: TextAlign.right)),
                Expanded(flex: 2, child: Text('CHANGE', style: TextStyle(fontFamily: 'Inter', fontSize: 9, fontWeight: FontWeight.w800, letterSpacing: 1.0, color: Color(0xFFF9E2AF)), textAlign: TextAlign.right)),
              ],
            ),
          ),
          const SizedBox(height: 8),

          // Metric-level comparison table
          ...current.probes.map((currentProbe) {
            final baselineProbe = baseline.probes.where((p) => p.probeName == currentProbe.probeName).firstOrNull;
            if (baselineProbe == null) return const SizedBox.shrink();

            final diffs = <Widget>[];
            int improvements = 0;
            int regressions = 0;

            for (final cm in currentProbe.metrics) {
              final bm = baselineProbe.metrics.where((m) => m.name == cm.name).firstOrNull;
              if (bm == null) continue;

              final cv = _numericValue(cm);
              final bv = _numericValue(bm);
              if (cv == null || bv == null) {
                // Compare score ranks
                final cr = _scoreRank(cm.score);
                final br = _scoreRank(bm.score);
                if (cr == br) continue;
                final improved = cr > br;
                if (improved) { improvements++; } else { regressions++; }
                diffs.add(_buildDiffRow(
                  cm.name,
                  cm.displayValue,
                  bm.displayValue,
                  improved ? 'improved' : 'regressed',
                  improved,
                ));
                continue;
              }

              final diff = cv - bv;
              if (diff.abs() < 0.01) continue;

              const lowerIsBetter = {
                'Time to First Byte', 'First Contentful Paint', 'Largest Contentful Paint',
                'Total Blocking Time', 'Cumulative Layout Shift', 'DOM Interactive',
                'DOM Complete', 'Page Load', 'DNS Lookup', 'TCP Connect', 'SSL Handshake',
                'Total Transfer Size', 'Network Requests', 'API Calls', 'Unique Domains',
                '3rd Party Domains', 'Redirect Time', 'CORS Issues', 'Failed API Calls',
              };
              final lower = lowerIsBetter.contains(cm.name);
              final improved = lower ? diff < 0 : diff > 0;
              if (improved) { improvements++; } else { regressions++; }

              diffs.add(_buildDiffRow(
                cm.name,
                cm.displayValue,
                bm.displayValue,
                _formatDiff(diff, cm.unit),
                improved,
              ));
            }

            if (diffs.isEmpty) return const SizedBox.shrink();

            // Red/green title based on net improvement
            final Color titleColor;
            final IconData titleIcon;
            if (improvements > regressions) {
              titleColor = const Color(0xFFA6E3A1); // green
              titleIcon = Icons.arrow_upward;
            } else if (regressions > improvements) {
              titleColor = const Color(0xFFF38BA8); // red
              titleIcon = Icons.arrow_downward;
            } else {
              titleColor = const Color(0xFFF9E2AF); // neutral yellow
              titleIcon = Icons.remove;
            }

            return Padding(
              padding: const EdgeInsets.only(bottom: 12),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Container(
                    margin: const EdgeInsets.only(bottom: 6),
                    padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 5),
                    decoration: BoxDecoration(
                      gradient: LinearGradient(
                        colors: [titleColor.withAlpha(25), Colors.transparent],
                      ),
                      borderRadius: BorderRadius.circular(4),
                      border: Border(left: BorderSide(color: titleColor, width: 3)),
                    ),
                    child: Row(
                      children: [
                        Icon(titleIcon, size: 12, color: titleColor),
                        const SizedBox(width: 6),
                        Text(
                          currentProbe.probeName.toUpperCase(),
                          style: TextStyle(
                            fontFamily: 'Inter',
                            fontSize: 10,
                            fontWeight: FontWeight.w800,
                            letterSpacing: 0.8,
                            color: titleColor,
                          ),
                        ),
                        const Spacer(),
                        if (improvements > 0)
                          Container(
                            margin: const EdgeInsets.only(right: 4),
                            padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
                            decoration: BoxDecoration(
                              color: const Color(0xFFA6E3A1).withAlpha(20),
                              borderRadius: BorderRadius.circular(3),
                            ),
                            child: Text(
                              '+$improvements',
                              style: const TextStyle(fontFamily: 'JetBrains Mono', fontSize: 9, fontWeight: FontWeight.w700, color: Color(0xFFA6E3A1)),
                            ),
                          ),
                        if (regressions > 0)
                          Container(
                            padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
                            decoration: BoxDecoration(
                              color: const Color(0xFFF38BA8).withAlpha(20),
                              borderRadius: BorderRadius.circular(3),
                            ),
                            child: Text(
                              '-$regressions',
                              style: const TextStyle(fontFamily: 'JetBrains Mono', fontSize: 9, fontWeight: FontWeight.w700, color: Color(0xFFF38BA8)),
                            ),
                          ),
                      ],
                    ),
                  ),
                  ...diffs,
                ],
              ),
            );
          }),
        ],
      ),
    );
  }

  Widget _buildDiffRow(String name, String current, String baseline, String diff, bool improved) {
    final color = improved ? const Color(0xFFA6E3A1) : const Color(0xFFF38BA8);
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 2),
      child: Row(
        children: [
          Expanded(
            flex: 3,
            child: Text(
              name,
              style: const TextStyle(fontFamily: 'Inter', fontSize: 11, color: Color(0xFFCDD6F4)),
              overflow: TextOverflow.ellipsis,
            ),
          ),
          Expanded(
            flex: 2,
            child: Text(
              current,
              style: const TextStyle(fontFamily: 'JetBrains Mono', fontSize: 11, color: Color(0xFFCDD6F4)),
              textAlign: TextAlign.right,
            ),
          ),
          Expanded(
            flex: 2,
            child: Text(
              baseline,
              style: const TextStyle(fontFamily: 'JetBrains Mono', fontSize: 11, color: Color(0xFF7F849C)),
              textAlign: TextAlign.right,
            ),
          ),
          Expanded(
            flex: 2,
            child: Text(
              '${improved ? '▲' : '▼'} $diff',
              style: TextStyle(fontFamily: 'JetBrains Mono', fontSize: 11, fontWeight: FontWeight.w700, color: color),
              textAlign: TextAlign.right,
            ),
          ),
        ],
      ),
    );
  }

  double? _numericValue(MetricResult m) {
    if (m.value is num) return (m.value as num).toDouble();
    final s = m.value.toString().replaceAll(RegExp(r'[^0-9.\-]'), '');
    return double.tryParse(s);
  }

  int _scoreRank(String score) {
    switch (score.toLowerCase()) {
      case 'good': return 3;
      case 'needswork': return 2;
      case 'poor': return 1;
      default: return 0;
    }
  }

  String _formatDiff(double diff, String unit) {
    final sign = diff > 0 ? '+' : '';
    final abs = diff.abs();

    if (unit == 'bytes') {
      // Format bytes diff as B/KB/MB/GB
      if (abs >= 1e9) return '$sign${(diff / 1e9).toStringAsFixed(1)} GB';
      if (abs >= 1e6) return '$sign${(diff / 1e6).toStringAsFixed(1)} MB';
      if (abs >= 1e3) return '$sign${(diff / 1e3).toStringAsFixed(1)} KB';
      return '$sign${diff.truncate()} B';
    }

    if (unit == 'ms') {
      // Format ms diff as ms/s/min/hr
      if (abs >= 3600000) return '$sign${(diff / 3600000).toStringAsFixed(1)} hr';
      if (abs >= 60000) return '$sign${(diff / 60000).toStringAsFixed(1)} min';
      if (abs >= 1000) return '$sign${(diff / 1000).toStringAsFixed(2)}s';
      return '$sign${diff.toStringAsFixed(0)} ms';
    }

    if (unit == 'score') {
      return '$sign${diff.toStringAsFixed(abs < 1 ? 3 : 2)}';
    }

    if (unit == '%') {
      return '$sign${diff.toStringAsFixed(1)}%';
    }

    if (unit == 'fps') {
      return '$sign${diff.toStringAsFixed(0)} fps';
    }

    // count, nodes, or other
    return '$sign${diff.toStringAsFixed(abs < 10 ? 1 : 0)}${unit.isNotEmpty ? ' $unit' : ''}';
  }

  Color _gradeColor(String grade) {
    switch (grade.toUpperCase()) {
      case 'A':
        return const Color(0xFFA6E3A1);
      case 'B':
        return const Color(0xFF94E2D5);
      case 'C':
        return const Color(0xFFF9E2AF);
      case 'D':
        return const Color(0xFFFAB387);
      default:
        return const Color(0xFFF38BA8);
    }
  }

  String _formatTimestamp(String ts) {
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
// Timeline painter for screenshot filmstrip
// ---------------------------------------------------------------------------

class _TimelinePainter extends CustomPainter {
  final List<ScreenshotEntry> screenshots;
  _TimelinePainter(this.screenshots);

  @override
  void paint(Canvas canvas, Size size) {
    if (screenshots.isEmpty) return;
    final maxTime = screenshots.map((s) => s.elapsedMs).reduce((a, b) => a > b ? a : b).toDouble();
    if (maxTime <= 0) return;

    // Draw line
    final linePaint = Paint()
      ..color = const Color(0xFF313244)
      ..strokeWidth = 2;
    canvas.drawLine(Offset(0, size.height / 2), Offset(size.width, size.height / 2), linePaint);

    // Draw dots
    final dotPaint = Paint()..color = const Color(0xFF00BCD4);
    for (final ss in screenshots) {
      final x = (ss.elapsedMs / maxTime) * size.width;
      canvas.drawCircle(Offset(x.clamp(6, size.width - 6), size.height / 2), 5, dotPaint);
    }
  }

  @override
  bool shouldRepaint(covariant CustomPainter oldDelegate) => false;
}

// ---------------------------------------------------------------------------
// Action button (Recheck, Home)
// ---------------------------------------------------------------------------

class _ActionButton extends StatelessWidget {
  final IconData icon;
  final String label;
  final VoidCallback onTap;
  final Color color;

  const _ActionButton({
    required this.icon,
    required this.label,
    required this.onTap,
    required this.color,
  });

  @override
  Widget build(BuildContext context) {
    return GestureDetector(
      onTap: onTap,
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
          decoration: BoxDecoration(
            color: color.withAlpha(15),
            borderRadius: BorderRadius.circular(8),
            border: Border.all(color: color.withAlpha(60)),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(icon, size: 14, color: color),
              const SizedBox(width: 6),
              Text(
                label,
                style: TextStyle(
                  fontFamily: 'Inter',
                  fontSize: 12,
                  fontWeight: FontWeight.w600,
                  color: color,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

// ---------------------------------------------------------------------------
// Score chart painter for history comparison
// ---------------------------------------------------------------------------

class _ScoreChartPainter extends CustomPainter {
  final List<AnalysisResult> history;
  _ScoreChartPainter(this.history);

  @override
  void paint(Canvas canvas, Size size) {
    if (history.length < 2) return;

    // History is most-recent-first, reverse for left-to-right chronological
    final points = history.reversed.toList();
    final count = points.length;
    final maxScore = 100.0;
    const topPad = 10.0;
    const bottomPad = 20.0;
    final chartH = size.height - topPad - bottomPad;

    // Grid lines
    final gridPaint = Paint()
      ..color = const Color(0xFF313244)
      ..strokeWidth = 0.5;
    for (final threshold in [25.0, 50.0, 75.0, 100.0]) {
      final y = topPad + chartH * (1 - threshold / maxScore);
      canvas.drawLine(Offset(0, y), Offset(size.width, y), gridPaint);
    }

    // Line + fill
    final linePaint = Paint()
      ..color = const Color(0xFF00BCD4)
      ..strokeWidth = 2.5
      ..style = PaintingStyle.stroke
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    final fillPaint = Paint()
      ..shader = const LinearGradient(
        begin: Alignment.topCenter,
        end: Alignment.bottomCenter,
        colors: [Color(0x4000BCD4), Color(0x0000BCD4)],
      ).createShader(Rect.fromLTWH(0, topPad, size.width, chartH));

    final linePath = Path();
    final fillPath = Path();
    final dotPositions = <Offset>[];

    for (var i = 0; i < count; i++) {
      final x = count == 1 ? size.width / 2 : i / (count - 1) * size.width;
      final y = topPad + chartH * (1 - points[i].overallScore / maxScore);
      dotPositions.add(Offset(x, y));
      if (i == 0) {
        linePath.moveTo(x, y);
        fillPath.moveTo(x, topPad + chartH);
        fillPath.lineTo(x, y);
      } else {
        linePath.lineTo(x, y);
        fillPath.lineTo(x, y);
      }
    }
    fillPath.lineTo(size.width, topPad + chartH);
    fillPath.close();

    canvas.drawPath(fillPath, fillPaint);
    canvas.drawPath(linePath, linePaint);

    // Dots
    final dotPaint = Paint()..color = const Color(0xFF00BCD4);
    final dotBorder = Paint()
      ..color = const Color(0xFF1E1E2E)
      ..strokeWidth = 2
      ..style = PaintingStyle.stroke;
    for (var i = 0; i < dotPositions.length; i++) {
      final r = i == count - 1 ? 5.0 : 3.5;
      canvas.drawCircle(dotPositions[i], r, dotPaint);
      canvas.drawCircle(dotPositions[i], r, dotBorder);
    }

    // Score labels on first and last
    final textStyle = TextStyle(
      fontFamily: 'Inter',
      fontSize: 10,
      fontWeight: FontWeight.w700,
      color: const Color(0xFFCDD6F4).withAlpha(200),
    );
    for (final idx in [0, count - 1]) {
      final tp = TextPainter(
        text: TextSpan(text: '${points[idx].overallScore.round()}', style: textStyle),
        textDirection: TextDirection.ltr,
      )..layout();
      final dx = dotPositions[idx].dx - tp.width / 2;
      final dy = dotPositions[idx].dy - 16;
      tp.paint(canvas, Offset(dx.clamp(0, size.width - tp.width), dy.clamp(0, size.height)));
    }
  }

  @override
  bool shouldRepaint(covariant _ScoreChartPainter oldDelegate) =>
      oldDelegate.history.length != history.length;
}

// ---------------------------------------------------------------------------
// History card — shows a site's score, grade, and key metrics
// ---------------------------------------------------------------------------

class _HistoryCard extends StatefulWidget {
  final AnalysisResult result;
  final VoidCallback onTap;
  final VoidCallback onDelete;
  final String Function(String) formatTimestamp;

  const _HistoryCard({
    required this.result,
    required this.onTap,
    required this.onDelete,
    required this.formatTimestamp,
  });

  @override
  State<_HistoryCard> createState() => _HistoryCardState();
}

class _HistoryCardState extends State<_HistoryCard> {
  bool _hovered = false;

  Color _gradeColor(String grade) {
    switch (grade.toUpperCase()) {
      case 'A':
        return const Color(0xFFA6E3A1);
      case 'B':
        return const Color(0xFF94E2D5);
      case 'C':
        return const Color(0xFFF9E2AF);
      case 'D':
        return const Color(0xFFFAB387);
      default:
        return const Color(0xFFF38BA8);
    }
  }

  String _displayUrl(String url) {
    // Strip protocol for cleaner display
    return url
        .replaceFirst('https://', '')
        .replaceFirst('http://', '')
        .replaceFirst(RegExp(r'/$'), '');
  }

  String _timeAgo(String ts) {
    try {
      final dt = DateTime.parse(ts).toLocal();
      final diff = DateTime.now().difference(dt);
      if (diff.inMinutes < 1) return 'just now';
      if (diff.inMinutes < 60) return '${diff.inMinutes}m ago';
      if (diff.inHours < 24) return '${diff.inHours}h ago';
      if (diff.inDays < 7) return '${diff.inDays}d ago';
      return widget.formatTimestamp(ts);
    } catch (_) {
      return ts;
    }
  }

  @override
  Widget build(BuildContext context) {
    final r = widget.result;
    final gColor = _gradeColor(r.grade);

    // Count probes and metrics
    int good = 0, needsWork = 0, poor = 0;
    for (final probe in r.probes) {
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

    return MouseRegion(
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      cursor: SystemMouseCursors.click,
      child: GestureDetector(
        onTap: widget.onTap,
        child: AnimatedContainer(
          duration: const Duration(milliseconds: 150),
          padding: const EdgeInsets.all(16),
          decoration: BoxDecoration(
            color: _hovered
                ? const Color(0xFF1E1E2E).withAlpha(255)
                : const Color(0xFF1E1E2E),
            borderRadius: BorderRadius.circular(12),
            border: Border.all(
              color: _hovered
                  ? const Color(0xFF00BCD4).withAlpha(60)
                  : const Color(0xFF313244),
            ),
            boxShadow: _hovered
                ? [
                    BoxShadow(
                      color: const Color(0xFF00BCD4).withAlpha(10),
                      blurRadius: 12,
                      spreadRadius: 1,
                    ),
                  ]
                : [],
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              // Top row: grade circle + URL + delete
              Row(
                children: [
                  // Grade circle
                  Container(
                    width: 40,
                    height: 40,
                    decoration: BoxDecoration(
                      shape: BoxShape.circle,
                      color: gColor.withAlpha(20),
                      border: Border.all(color: gColor.withAlpha(80), width: 2),
                    ),
                    child: Center(
                      child: Text(
                        r.grade,
                        style: TextStyle(
                          fontFamily: 'Inter',
                          fontSize: 16,
                          fontWeight: FontWeight.w800,
                          color: gColor,
                        ),
                      ),
                    ),
                  ),
                  const SizedBox(width: 12),
                  // URL + timestamp
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          _displayUrl(r.url),
                          style: const TextStyle(
                            fontFamily: 'JetBrainsMono',
                            fontSize: 12,
                            fontWeight: FontWeight.w600,
                            color: Color(0xFFCDD6F4),
                          ),
                          overflow: TextOverflow.ellipsis,
                          maxLines: 1,
                        ),
                        const SizedBox(height: 2),
                        Text(
                          _timeAgo(r.timestamp),
                          style: const TextStyle(
                            fontFamily: 'Inter',
                            fontSize: 11,
                            color: Color(0xFF7F849C),
                          ),
                        ),
                      ],
                    ),
                  ),
                  // Delete button (on hover)
                  if (_hovered)
                    GestureDetector(
                      onTap: widget.onDelete,
                      child: const Padding(
                        padding: EdgeInsets.all(4),
                        child: Icon(
                          Icons.close,
                          size: 14,
                          color: Color(0xFF7F849C),
                        ),
                      ),
                    ),
                ],
              ),
              const SizedBox(height: 14),

              // Score bar
              Row(
                children: [
                  Text(
                    r.overallScore.round().toString(),
                    style: TextStyle(
                      fontFamily: 'Inter',
                      fontSize: 24,
                      fontWeight: FontWeight.w800,
                      color: gColor,
                    ),
                  ),
                  const Text(
                    ' / 100',
                    style: TextStyle(
                      fontFamily: 'Inter',
                      fontSize: 13,
                      color: Color(0xFF45475A),
                    ),
                  ),
                  const Spacer(),
                  // Metric summary pills
                  _MiniPill(count: good, color: const Color(0xFFA6E3A1)),
                  const SizedBox(width: 4),
                  _MiniPill(count: needsWork, color: const Color(0xFFF9E2AF)),
                  const SizedBox(width: 4),
                  _MiniPill(count: poor, color: const Color(0xFFF38BA8)),
                ],
              ),
              const SizedBox(height: 10),

              // Score progress bar
              ClipRRect(
                borderRadius: BorderRadius.circular(3),
                child: SizedBox(
                  height: 6,
                  child: LinearProgressIndicator(
                    value: r.overallScore / 100,
                    backgroundColor: const Color(0xFF313244),
                    valueColor: AlwaysStoppedAnimation<Color>(gColor),
                  ),
                ),
              ),
              const SizedBox(height: 10),

              // Bottom row: probes count + recommendations
              Row(
                children: [
                  const Icon(Icons.analytics_outlined,
                      size: 12, color: Color(0xFF45475A)),
                  const SizedBox(width: 4),
                  Text(
                    '${r.probes.length} probes',
                    style: const TextStyle(
                      fontFamily: 'Inter',
                      fontSize: 11,
                      color: Color(0xFF45475A),
                    ),
                  ),
                  const SizedBox(width: 12),
                  const Icon(Icons.lightbulb_outline,
                      size: 12, color: Color(0xFF45475A)),
                  const SizedBox(width: 4),
                  Text(
                    '${r.recommendations.length} recs',
                    style: const TextStyle(
                      fontFamily: 'Inter',
                      fontSize: 11,
                      color: Color(0xFF45475A),
                    ),
                  ),
                  if (r.aiRecommendations.isNotEmpty) ...[
                    const SizedBox(width: 12),
                    const Icon(Icons.auto_awesome,
                        size: 12, color: Color(0xFF00BCD4)),
                    const SizedBox(width: 4),
                    Text(
                      '${r.aiRecommendations.length} AI',
                      style: const TextStyle(
                        fontFamily: 'Inter',
                        fontSize: 11,
                        color: Color(0xFF00BCD4),
                      ),
                    ),
                  ],
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _MiniPill extends StatelessWidget {
  final int count;
  final Color color;

  const _MiniPill({required this.count, required this.color});

  @override
  Widget build(BuildContext context) {
    if (count == 0) return const SizedBox.shrink();
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
      decoration: BoxDecoration(
        color: color.withAlpha(20),
        borderRadius: BorderRadius.circular(4),
      ),
      child: Text(
        '$count',
        style: TextStyle(
          fontFamily: 'Inter',
          fontSize: 10,
          fontWeight: FontWeight.w700,
          color: color,
        ),
      ),
    );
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
