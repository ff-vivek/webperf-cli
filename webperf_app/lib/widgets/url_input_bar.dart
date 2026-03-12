import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

class AnalysisOptions {
  final bool lighthouse;
  final bool wcag;
  final String? wcagLevel; // 'a', 'aa', 'aaa'
  final String? throttle; // 'none', 'slow3g', 'fast3g', '4g', 'cable'
  final bool ai;
  final String aiModel; // 'claude-sonnet-4-6', 'claude-opus-4-6', 'claude-haiku-4-5-20251001'
  final String aiDetail; // 'brief', 'standard', 'comprehensive'
  final List<String>? probes; // specific probes to run
  final String flutterMode; // 'auto', 'force', 'skip'
  final bool crawl;
  final int crawlDepth;
  final int crawlMaxPages;
  final int timeout; // seconds
  final int? budget; // minimum score threshold
  final String? region; // comma-separated regions
  final bool warm; // cached/repeat-visit mode

  const AnalysisOptions({
    this.lighthouse = false,
    this.wcag = false,
    this.wcagLevel = 'aa',
    this.throttle = 'none',
    this.ai = false,
    this.aiModel = 'claude-sonnet-4-6',
    this.aiDetail = 'standard',
    this.probes,
    this.flutterMode = 'auto',
    this.crawl = false,
    this.crawlDepth = 2,
    this.crawlMaxPages = 5,
    this.timeout = 30,
    this.budget,
    this.region,
    this.warm = false,
  });

  AnalysisOptions copyWith({
    bool? lighthouse,
    bool? wcag,
    String? wcagLevel,
    String? throttle,
    bool? ai,
    String? aiModel,
    String? aiDetail,
    List<String>? probes,
    String? flutterMode,
    bool? crawl,
    int? crawlDepth,
    int? crawlMaxPages,
    int? timeout,
    int? budget,
    String? region,
    bool? warm,
  }) {
    return AnalysisOptions(
      lighthouse: lighthouse ?? this.lighthouse,
      wcag: wcag ?? this.wcag,
      wcagLevel: wcagLevel ?? this.wcagLevel,
      throttle: throttle ?? this.throttle,
      ai: ai ?? this.ai,
      aiModel: aiModel ?? this.aiModel,
      aiDetail: aiDetail ?? this.aiDetail,
      probes: probes ?? this.probes,
      flutterMode: flutterMode ?? this.flutterMode,
      crawl: crawl ?? this.crawl,
      crawlDepth: crawlDepth ?? this.crawlDepth,
      crawlMaxPages: crawlMaxPages ?? this.crawlMaxPages,
      timeout: timeout ?? this.timeout,
      budget: budget ?? this.budget,
      region: region ?? this.region,
      warm: warm ?? this.warm,
    );
  }
}

class UrlInputBar extends StatefulWidget {
  final bool isLoading;
  final void Function(String url, AnalysisOptions options) onAnalyze;

  const UrlInputBar({
    super.key,
    required this.isLoading,
    required this.onAnalyze,
  });

  @override
  State<UrlInputBar> createState() => _UrlInputBarState();
}

class _UrlInputBarState extends State<UrlInputBar> {
  final _controller = TextEditingController();
  final _focusNode = FocusNode();
  AnalysisOptions _options = const AnalysisOptions();
  final List<String> _history = [];

  @override
  void dispose() {
    _controller.dispose();
    _focusNode.dispose();
    super.dispose();
  }

  void _submit() {
    final url = _controller.text.trim();
    if (url.isEmpty || widget.isLoading) return;
    // Normalise: prepend https:// if no scheme present
    final normalised =
        url.startsWith('http://') || url.startsWith('https://')
            ? url
            : 'https://$url';
    _controller.text = normalised;

    // Add to history (most recent first, dedup)
    _history.remove(normalised);
    _history.insert(0, normalised);
    if (_history.length > 10) _history.removeLast();

    widget.onAnalyze(normalised, _options);
  }

  Future<void> _showOptionsDialog() async {
    final result = await showDialog<AnalysisOptions>(
      context: context,
      builder: (ctx) => _OptionsDialog(initial: _options),
    );
    if (result != null) {
      setState(() => _options = result);
    }
  }

  void _showHistory() {
    if (_history.isEmpty) return;
    final RenderBox button = context.findRenderObject() as RenderBox;
    final overlay =
        Overlay.of(context).context.findRenderObject() as RenderBox;
    final position = RelativeRect.fromRect(
      Rect.fromPoints(
        button.localToGlobal(Offset.zero, ancestor: overlay),
        button.localToGlobal(
          button.size.bottomRight(Offset.zero),
          ancestor: overlay,
        ),
      ),
      Offset.zero & overlay.size,
    );

    showMenu<String>(
      context: context,
      position: position,
      color: const Color(0xFF1E1E2E),
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(10),
        side: const BorderSide(color: Color(0xFF313244)),
      ),
      items: _history
          .map((url) => PopupMenuItem<String>(
                value: url,
                height: 36,
                child: Text(
                  url,
                  style: const TextStyle(
                    fontFamily: 'Inter',
                    fontSize: 13,
                    color: Color(0xFFCDD6F4),
                  ),
                ),
              ))
          .toList(),
    ).then((selected) {
      if (selected != null) {
        _controller.text = selected;
        _focusNode.requestFocus();
      }
    });
  }

  bool get _hasOptions =>
      _options.lighthouse ||
      _options.wcag ||
      _options.ai ||
      _options.warm ||
      _options.crawl ||
      _options.flutterMode != 'auto' ||
      _options.probes != null ||
      _options.budget != null ||
      _options.region != null ||
      _options.timeout != 30 ||
      (_options.throttle != null && _options.throttle != 'none');

  @override
  Widget build(BuildContext context) {
    return Row(
      children: [
        // URL field
        Expanded(
          child: KeyboardListener(
            focusNode: FocusNode(),
            onKeyEvent: (event) {
              if (event is KeyDownEvent &&
                  event.logicalKey == LogicalKeyboardKey.enter) {
                _submit();
              }
            },
            child: TextField(
              controller: _controller,
              focusNode: _focusNode,
              enabled: !widget.isLoading,
              style: const TextStyle(
                fontFamily: 'Inter',
                fontSize: 14,
                color: Color(0xFFCDD6F4),
              ),
              decoration: InputDecoration(
                hintText: 'https://example.com',
                prefixIcon: const Padding(
                  padding: EdgeInsets.only(left: 12, right: 8),
                  child: Icon(Icons.language, size: 16, color: Color(0xFF7F849C)),
                ),
                prefixIconConstraints: const BoxConstraints(minWidth: 36),
                suffixIcon: _history.isNotEmpty
                    ? IconButton(
                        icon: const Icon(Icons.history,
                            size: 16, color: Color(0xFF7F849C)),
                        tooltip: 'Recent URLs',
                        onPressed: _showHistory,
                      )
                    : null,
              ),
              onSubmitted: (_) => _submit(),
              textInputAction: TextInputAction.go,
            ),
          ),
        ),
        const SizedBox(width: 8),

        // Options button
        Tooltip(
          message: 'Analysis options',
          child: Material(
            color: Colors.transparent,
            child: InkWell(
              onTap: _showOptionsDialog,
              borderRadius: BorderRadius.circular(10),
              child: Container(
                width: 40,
                height: 40,
                decoration: BoxDecoration(
                  color: const Color(0xFF1E1E2E),
                  borderRadius: BorderRadius.circular(10),
                  border: Border.all(
                    color: _hasOptions
                        ? const Color(0xFF00BCD4).withAlpha(120)
                        : const Color(0xFF313244),
                    width: 1,
                  ),
                ),
                child: Icon(
                  Icons.tune,
                  size: 16,
                  color: _hasOptions
                      ? const Color(0xFF00BCD4)
                      : const Color(0xFF7F849C),
                ),
              ),
            ),
          ),
        ),
        const SizedBox(width: 8),

        // Analyze button
        SizedBox(
          height: 40,
          child: ElevatedButton.icon(
            onPressed: widget.isLoading ? null : _submit,
            icon: widget.isLoading
                ? const SizedBox(
                    width: 14,
                    height: 14,
                    child: CircularProgressIndicator(
                      strokeWidth: 2,
                      valueColor:
                          AlwaysStoppedAnimation<Color>(Color(0xFF003543)),
                    ),
                  )
                : const Icon(Icons.play_arrow, size: 16),
            label: Text(widget.isLoading ? 'Analyzing…' : 'Analyze'),
            style: ElevatedButton.styleFrom(
              backgroundColor: const Color(0xFF00BCD4),
              foregroundColor: const Color(0xFF003543),
              disabledBackgroundColor: const Color(0xFF313244),
              disabledForegroundColor: const Color(0xFF7F849C),
              shape: RoundedRectangleBorder(
                  borderRadius: BorderRadius.circular(10)),
              padding: const EdgeInsets.symmetric(horizontal: 16),
              elevation: 0,
              textStyle: const TextStyle(
                fontFamily: 'Inter',
                fontWeight: FontWeight.w600,
                fontSize: 13,
              ),
            ),
          ),
        ),
      ],
    );
  }
}

// ---------------------------------------------------------------------------
// Options dialog
// ---------------------------------------------------------------------------

class _OptionsDialog extends StatefulWidget {
  final AnalysisOptions initial;

  const _OptionsDialog({required this.initial});

  @override
  State<_OptionsDialog> createState() => _OptionsDialogState();
}

class _OptionsDialogState extends State<_OptionsDialog> {
  late AnalysisOptions _opts;
  late TextEditingController _budgetController;
  late TextEditingController _timeoutController;
  late TextEditingController _depthController;
  late TextEditingController _maxPagesController;

  static const _allProbes = [
    'network',
    'browser',
    'resource',
    'server',
    'critical',
    'waterfall',
    'coverage',
    'third-party',
    'seo',
    'accessibility',
    'flutter',
  ];

  @override
  void initState() {
    super.initState();
    _opts = widget.initial;
    _budgetController = TextEditingController(
        text: _opts.budget != null ? _opts.budget.toString() : '');
    _timeoutController = TextEditingController(text: _opts.timeout.toString());
    _depthController =
        TextEditingController(text: _opts.crawlDepth.toString());
    _maxPagesController =
        TextEditingController(text: _opts.crawlMaxPages.toString());
  }

  @override
  void dispose() {
    _budgetController.dispose();
    _timeoutController.dispose();
    _depthController.dispose();
    _maxPagesController.dispose();
    super.dispose();
  }

  void _applyAndClose() {
    final budget = int.tryParse(_budgetController.text.trim());
    final timeout =
        int.tryParse(_timeoutController.text.trim()) ?? _opts.timeout;
    final depth =
        int.tryParse(_depthController.text.trim()) ?? _opts.crawlDepth;
    final maxPages =
        int.tryParse(_maxPagesController.text.trim()) ?? _opts.crawlMaxPages;
    final updated = _opts.copyWith(
      budget: budget,
      timeout: timeout,
      crawlDepth: depth,
      crawlMaxPages: maxPages,
    );
    Navigator.of(context).pop(updated);
  }

  Widget _sectionLabel(String text) {
    return Padding(
      padding: const EdgeInsets.only(top: 16, bottom: 8),
      child: Text(
        text,
        style: const TextStyle(
          fontFamily: 'Inter',
          fontSize: 11,
          fontWeight: FontWeight.w700,
          color: Color(0xFF45475A),
          letterSpacing: 1.2,
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return Dialog(
      backgroundColor: const Color(0xFF1E1E2E),
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(14),
        side: const BorderSide(color: Color(0xFF313244)),
      ),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 420, maxHeight: 600),
        child: Padding(
          padding: const EdgeInsets.all(20),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              // Title
              const Text(
                'Analysis Options',
                style: TextStyle(
                  fontFamily: 'Inter',
                  fontSize: 15,
                  fontWeight: FontWeight.w600,
                  color: Color(0xFFCDD6F4),
                ),
              ),

              Flexible(
                child: SingleChildScrollView(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      // ── PROBES ──
                      _sectionLabel('PROBES'),

                      // Lighthouse
                      _OptionRow(
                        label: 'Lighthouse',
                        subtitle: 'Compare with Lighthouse scores',
                        value: _opts.lighthouse,
                        onChanged: (v) => setState(
                            () => _opts = _opts.copyWith(lighthouse: v)),
                      ),
                      const SizedBox(height: 8),

                      // WCAG
                      _OptionRow(
                        label: 'WCAG Accessibility',
                        subtitle: 'Run WCAG compliance audit',
                        value: _opts.wcag,
                        onChanged: (v) =>
                            setState(() => _opts = _opts.copyWith(wcag: v)),
                      ),
                      if (_opts.wcag) ...[
                        const SizedBox(height: 8),
                        Padding(
                          padding: const EdgeInsets.only(left: 16),
                          child: _LevelSelector(
                            value: _opts.wcagLevel ?? 'aa',
                            onChanged: (v) => setState(
                                () => _opts = _opts.copyWith(wcagLevel: v)),
                          ),
                        ),
                      ],
                      const SizedBox(height: 8),

                      // Flutter mode
                      Row(
                        children: [
                          const Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  'Flutter Detection',
                                  style: TextStyle(
                                    fontFamily: 'Inter',
                                    fontSize: 13,
                                    color: Color(0xFFCDD6F4),
                                    fontWeight: FontWeight.w500,
                                  ),
                                ),
                                Text(
                                  'Auto-detect, force, or skip Flutter probe',
                                  style: TextStyle(
                                    fontFamily: 'Inter',
                                    fontSize: 11,
                                    color: Color(0xFF7F849C),
                                  ),
                                ),
                              ],
                            ),
                          ),
                          _SegmentedSelector(
                            value: _opts.flutterMode,
                            options: const [
                              ('auto', 'Auto'),
                              ('force', 'Force'),
                              ('skip', 'Skip'),
                            ],
                            onChanged: (v) => setState(
                                () => _opts = _opts.copyWith(flutterMode: v)),
                          ),
                        ],
                      ),
                      const SizedBox(height: 8),

                      // Specific probes
                      _ProbeSelector(
                        allProbes: _allProbes,
                        selected: _opts.probes,
                        onChanged: (v) =>
                            setState(() => _opts = _opts.copyWith(probes: v)),
                      ),

                      // ── AI ──
                      _sectionLabel('AI RECOMMENDATIONS'),

                      _OptionRow(
                        label: 'AI Analysis',
                        subtitle: 'Claude-powered recommendations',
                        value: _opts.ai,
                        onChanged: (v) =>
                            setState(() => _opts = _opts.copyWith(ai: v)),
                      ),
                      if (_opts.ai) ...[
                        const SizedBox(height: 8),
                        Padding(
                          padding: const EdgeInsets.only(left: 16),
                          child: Row(
                            children: [
                              const Expanded(
                                child: Text(
                                  'Model',
                                  style: TextStyle(
                                    fontFamily: 'Inter',
                                    fontSize: 12,
                                    color: Color(0xFF7F849C),
                                  ),
                                ),
                              ),
                              _StyledDropdown(
                                value: _opts.aiModel,
                                options: const [
                                  ('claude-sonnet-4-6', 'Sonnet 4.6'),
                                  ('claude-opus-4-6', 'Opus 4.6'),
                                  ('claude-haiku-4-5-20251001', 'Haiku 4.5'),
                                ],
                                onChanged: (v) => setState(
                                    () => _opts = _opts.copyWith(aiModel: v)),
                              ),
                            ],
                          ),
                        ),
                        const SizedBox(height: 8),
                        Padding(
                          padding: const EdgeInsets.only(left: 16),
                          child: Row(
                            children: [
                              const Expanded(
                                child: Text(
                                  'Detail Level',
                                  style: TextStyle(
                                    fontFamily: 'Inter',
                                    fontSize: 12,
                                    color: Color(0xFF7F849C),
                                  ),
                                ),
                              ),
                              _SegmentedSelector(
                                value: _opts.aiDetail,
                                options: const [
                                  ('brief', 'Brief'),
                                  ('standard', 'Standard'),
                                  ('comprehensive', 'Full'),
                                ],
                                onChanged: (v) => setState(
                                    () => _opts = _opts.copyWith(aiDetail: v)),
                              ),
                            ],
                          ),
                        ),
                      ],

                      // ── NETWORK ──
                      _sectionLabel('NETWORK'),

                      // Throttle
                      Row(
                        children: [
                          const Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  'Throttle',
                                  style: TextStyle(
                                    fontFamily: 'Inter',
                                    fontSize: 13,
                                    color: Color(0xFFCDD6F4),
                                    fontWeight: FontWeight.w500,
                                  ),
                                ),
                                Text(
                                  'Simulate network conditions',
                                  style: TextStyle(
                                    fontFamily: 'Inter',
                                    fontSize: 11,
                                    color: Color(0xFF7F849C),
                                  ),
                                ),
                              ],
                            ),
                          ),
                          _ThrottleDropdown(
                            value: _opts.throttle ?? 'none',
                            onChanged: (v) => setState(
                                () => _opts = _opts.copyWith(throttle: v)),
                          ),
                        ],
                      ),
                      const SizedBox(height: 8),

                      // Region
                      _RegionSelector(
                        value: _opts.region,
                        onChanged: (v) =>
                            setState(() => _opts = _opts.copyWith(region: v)),
                      ),

                      // ── CRAWL ──
                      _sectionLabel('CRAWL MODE'),

                      _OptionRow(
                        label: 'Crawl Site',
                        subtitle: 'Follow internal links & analyze pages',
                        value: _opts.crawl,
                        onChanged: (v) =>
                            setState(() => _opts = _opts.copyWith(crawl: v)),
                      ),
                      if (_opts.crawl) ...[
                        const SizedBox(height: 8),
                        Padding(
                          padding: const EdgeInsets.only(left: 16),
                          child: Row(
                            children: [
                              _SmallNumberField(
                                label: 'Max Depth',
                                controller: _depthController,
                              ),
                              const SizedBox(width: 16),
                              _SmallNumberField(
                                label: 'Max Pages',
                                controller: _maxPagesController,
                              ),
                            ],
                          ),
                        ),
                      ],

                      // ── ADVANCED ──
                      _sectionLabel('ADVANCED'),

                      // Warm/cached mode
                      _OptionRow(
                        label: 'Warm / Cached Mode',
                        subtitle: 'Measure repeat-visit (cached) performance',
                        value: _opts.warm,
                        onChanged: (v) =>
                            setState(() => _opts = _opts.copyWith(warm: v)),
                      ),
                      const SizedBox(height: 8),

                      // Timeout
                      Row(
                        children: [
                          const Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  'Timeout',
                                  style: TextStyle(
                                    fontFamily: 'Inter',
                                    fontSize: 13,
                                    color: Color(0xFFCDD6F4),
                                    fontWeight: FontWeight.w500,
                                  ),
                                ),
                                Text(
                                  'Seconds per probe',
                                  style: TextStyle(
                                    fontFamily: 'Inter',
                                    fontSize: 11,
                                    color: Color(0xFF7F849C),
                                  ),
                                ),
                              ],
                            ),
                          ),
                          SizedBox(
                            width: 70,
                            child: _CompactTextField(
                              controller: _timeoutController,
                              suffix: 's',
                            ),
                          ),
                        ],
                      ),
                      const SizedBox(height: 8),

                      // Budget
                      Row(
                        children: [
                          const Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  'Budget',
                                  style: TextStyle(
                                    fontFamily: 'Inter',
                                    fontSize: 13,
                                    color: Color(0xFFCDD6F4),
                                    fontWeight: FontWeight.w500,
                                  ),
                                ),
                                Text(
                                  'Minimum passing score (CI mode)',
                                  style: TextStyle(
                                    fontFamily: 'Inter',
                                    fontSize: 11,
                                    color: Color(0xFF7F849C),
                                  ),
                                ),
                              ],
                            ),
                          ),
                          SizedBox(
                            width: 70,
                            child: _CompactTextField(
                              controller: _budgetController,
                              hint: '—',
                            ),
                          ),
                        ],
                      ),
                    ],
                  ),
                ),
              ),

              const SizedBox(height: 12),
              const Divider(color: Color(0xFF313244)),
              const SizedBox(height: 12),

              Row(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: [
                  TextButton(
                    onPressed: () {
                      setState(() {
                        _opts = const AnalysisOptions();
                        _budgetController.text = '';
                        _timeoutController.text = '30';
                        _depthController.text = '2';
                        _maxPagesController.text = '5';
                      });
                    },
                    child: const Text(
                      'Reset',
                      style: TextStyle(color: Color(0xFF7F849C)),
                    ),
                  ),
                  Row(
                    children: [
                      TextButton(
                        onPressed: () => Navigator.of(context).pop(),
                        child: const Text('Cancel'),
                      ),
                      const SizedBox(width: 8),
                      ElevatedButton(
                        onPressed: _applyAndClose,
                        child: const Text('Apply'),
                      ),
                    ],
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _OptionRow extends StatelessWidget {
  final String label;
  final String subtitle;
  final bool value;
  final ValueChanged<bool> onChanged;

  const _OptionRow({
    required this.label,
    required this.subtitle,
    required this.value,
    required this.onChanged,
  });

  @override
  Widget build(BuildContext context) {
    return Row(
      children: [
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                label,
                style: const TextStyle(
                  fontFamily: 'Inter',
                  fontSize: 13,
                  color: Color(0xFFCDD6F4),
                  fontWeight: FontWeight.w500,
                ),
              ),
              Text(
                subtitle,
                style: const TextStyle(
                  fontFamily: 'Inter',
                  fontSize: 11,
                  color: Color(0xFF7F849C),
                ),
              ),
            ],
          ),
        ),
        Switch(
          value: value,
          onChanged: onChanged,
          activeThumbColor: const Color(0xFF00BCD4),
          activeTrackColor: const Color(0xFF00BCD4).withAlpha(60),
          inactiveThumbColor: const Color(0xFF7F849C),
          inactiveTrackColor: const Color(0xFF313244),
        ),
      ],
    );
  }
}

class _LevelSelector extends StatelessWidget {
  final String value;
  final ValueChanged<String> onChanged;
  static const _levels = ['a', 'aa', 'aaa'];

  const _LevelSelector({required this.value, required this.onChanged});

  @override
  Widget build(BuildContext context) {
    return Row(
      children: [
        const Text(
          'Level:',
          style: TextStyle(
            fontFamily: 'Inter',
            fontSize: 12,
            color: Color(0xFF7F849C),
          ),
        ),
        const SizedBox(width: 8),
        ..._levels.map((level) {
          final selected = value == level;
          return Padding(
            padding: const EdgeInsets.only(right: 6),
            child: GestureDetector(
              onTap: () => onChanged(level),
              child: Container(
                padding:
                    const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
                decoration: BoxDecoration(
                  color: selected
                      ? const Color(0xFF00BCD4).withAlpha(30)
                      : const Color(0xFF313244),
                  borderRadius: BorderRadius.circular(6),
                  border: Border.all(
                    color: selected
                        ? const Color(0xFF00BCD4)
                        : const Color(0xFF45475A),
                    width: 1,
                  ),
                ),
                child: Text(
                  level.toUpperCase(),
                  style: TextStyle(
                    fontFamily: 'Inter',
                    fontSize: 12,
                    fontWeight: FontWeight.w600,
                    color: selected
                        ? const Color(0xFF00BCD4)
                        : const Color(0xFF7F849C),
                  ),
                ),
              ),
            ),
          );
        }),
      ],
    );
  }
}

class _ThrottleDropdown extends StatelessWidget {
  final String value;
  final ValueChanged<String> onChanged;

  static const _options = [
    ('none', 'None'),
    ('slow3g', 'Slow 3G'),
    ('fast3g', 'Fast 3G'),
    ('4g', '4G'),
    ('cable', 'Cable'),
  ];

  const _ThrottleDropdown({required this.value, required this.onChanged});

  @override
  Widget build(BuildContext context) {
    return _StyledDropdown(
      value: value,
      options: _options,
      onChanged: onChanged,
    );
  }
}

// ---------------------------------------------------------------------------
// Reusable styled dropdown
// ---------------------------------------------------------------------------
class _StyledDropdown extends StatelessWidget {
  final String value;
  final List<(String, String)> options;
  final ValueChanged<String> onChanged;

  const _StyledDropdown({
    required this.value,
    required this.options,
    required this.onChanged,
  });

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 2),
      decoration: BoxDecoration(
        color: const Color(0xFF313244),
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: const Color(0xFF45475A)),
      ),
      child: DropdownButtonHideUnderline(
        child: DropdownButton<String>(
          value: value,
          dropdownColor: const Color(0xFF1E1E2E),
          borderRadius: BorderRadius.circular(10),
          iconEnabledColor: const Color(0xFF7F849C),
          isDense: true,
          style: const TextStyle(
            fontFamily: 'Inter',
            fontSize: 12,
            color: Color(0xFFCDD6F4),
          ),
          items: options
              .map((opt) => DropdownMenuItem<String>(
                    value: opt.$1,
                    child: Text(opt.$2),
                  ))
              .toList(),
          onChanged: (v) {
            if (v != null) onChanged(v);
          },
        ),
      ),
    );
  }
}

// ---------------------------------------------------------------------------
// Segmented selector (like iOS segmented control)
// ---------------------------------------------------------------------------
class _SegmentedSelector extends StatelessWidget {
  final String value;
  final List<(String, String)> options;
  final ValueChanged<String> onChanged;

  const _SegmentedSelector({
    required this.value,
    required this.options,
    required this.onChanged,
  });

  @override
  Widget build(BuildContext context) {
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: options.map((opt) {
        final selected = value == opt.$1;
        return Padding(
          padding: const EdgeInsets.only(left: 4),
          child: GestureDetector(
            onTap: () => onChanged(opt.$1),
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
              decoration: BoxDecoration(
                color: selected
                    ? const Color(0xFF00BCD4).withAlpha(30)
                    : const Color(0xFF313244),
                borderRadius: BorderRadius.circular(6),
                border: Border.all(
                  color: selected
                      ? const Color(0xFF00BCD4)
                      : const Color(0xFF45475A),
                  width: 1,
                ),
              ),
              child: Text(
                opt.$2,
                style: TextStyle(
                  fontFamily: 'Inter',
                  fontSize: 11,
                  fontWeight: FontWeight.w600,
                  color: selected
                      ? const Color(0xFF00BCD4)
                      : const Color(0xFF7F849C),
                ),
              ),
            ),
          ),
        );
      }).toList(),
    );
  }
}

// ---------------------------------------------------------------------------
// Probe multi-selector (chip-based)
// ---------------------------------------------------------------------------
class _ProbeSelector extends StatelessWidget {
  final List<String> allProbes;
  final List<String>? selected;
  final ValueChanged<List<String>?> onChanged;

  const _ProbeSelector({
    required this.allProbes,
    required this.selected,
    required this.onChanged,
  });

  @override
  Widget build(BuildContext context) {
    final isAllSelected = selected == null || selected!.isEmpty;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          children: [
            const Text(
              'Specific Probes',
              style: TextStyle(
                fontFamily: 'Inter',
                fontSize: 13,
                color: Color(0xFFCDD6F4),
                fontWeight: FontWeight.w500,
              ),
            ),
            const Spacer(),
            GestureDetector(
              onTap: () => onChanged(null),
              child: Text(
                isAllSelected ? 'All (default)' : 'Reset to All',
                style: TextStyle(
                  fontFamily: 'Inter',
                  fontSize: 11,
                  color: isAllSelected
                      ? const Color(0xFF45475A)
                      : const Color(0xFF00BCD4),
                ),
              ),
            ),
          ],
        ),
        const SizedBox(height: 6),
        Wrap(
          spacing: 6,
          runSpacing: 6,
          children: allProbes.map((probe) {
            final isSelected = isAllSelected || (selected?.contains(probe) ?? false);
            return GestureDetector(
              onTap: () {
                if (isAllSelected) {
                  // Switch from "all" to just this one probe
                  onChanged([probe]);
                } else {
                  final current = List<String>.from(selected ?? []);
                  if (current.contains(probe)) {
                    current.remove(probe);
                    onChanged(current.isEmpty ? null : current);
                  } else {
                    current.add(probe);
                    // If all selected, reset to null (all)
                    onChanged(
                        current.length >= allProbes.length ? null : current);
                  }
                }
              },
              child: Container(
                padding:
                    const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                decoration: BoxDecoration(
                  color: isSelected && !isAllSelected
                      ? const Color(0xFF00BCD4).withAlpha(20)
                      : const Color(0xFF313244),
                  borderRadius: BorderRadius.circular(6),
                  border: Border.all(
                    color: isSelected && !isAllSelected
                        ? const Color(0xFF00BCD4)
                        : const Color(0xFF45475A),
                    width: 1,
                  ),
                ),
                child: Text(
                  probe,
                  style: TextStyle(
                    fontFamily: 'JetBrainsMono',
                    fontSize: 10,
                    color: isSelected && !isAllSelected
                        ? const Color(0xFF00BCD4)
                        : const Color(0xFF7F849C),
                  ),
                ),
              ),
            );
          }).toList(),
        ),
      ],
    );
  }
}

// ---------------------------------------------------------------------------
// Region selector
// ---------------------------------------------------------------------------
class _RegionSelector extends StatelessWidget {
  final String? value;
  final ValueChanged<String?> onChanged;

  static const _regions = [
    ('us-east', 'US East'),
    ('eu-west', 'EU West'),
    ('ap-south', 'AP South'),
    ('ap-east', 'AP East'),
    ('au', 'Australia'),
  ];

  const _RegionSelector({required this.value, required this.onChanged});

  @override
  Widget build(BuildContext context) {
    final selectedSet =
        value?.split(',').where((s) => s.isNotEmpty).toSet() ?? <String>{};

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          children: [
            const Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    'Region Simulation',
                    style: TextStyle(
                      fontFamily: 'Inter',
                      fontSize: 13,
                      color: Color(0xFFCDD6F4),
                      fontWeight: FontWeight.w500,
                    ),
                  ),
                  Text(
                    'Simulate geographic latency',
                    style: TextStyle(
                      fontFamily: 'Inter',
                      fontSize: 11,
                      color: Color(0xFF7F849C),
                    ),
                  ),
                ],
              ),
            ),
            if (selectedSet.isNotEmpty)
              GestureDetector(
                onTap: () => onChanged(null),
                child: const Text(
                  'Clear',
                  style: TextStyle(
                    fontFamily: 'Inter',
                    fontSize: 11,
                    color: Color(0xFF00BCD4),
                  ),
                ),
              ),
          ],
        ),
        const SizedBox(height: 6),
        Wrap(
          spacing: 6,
          runSpacing: 6,
          children: _regions.map((r) {
            final isSelected = selectedSet.contains(r.$1);
            return GestureDetector(
              onTap: () {
                final current = Set<String>.from(selectedSet);
                if (isSelected) {
                  current.remove(r.$1);
                } else {
                  current.add(r.$1);
                }
                onChanged(current.isEmpty ? null : current.join(','));
              },
              child: Container(
                padding:
                    const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                decoration: BoxDecoration(
                  color: isSelected
                      ? const Color(0xFF00BCD4).withAlpha(20)
                      : const Color(0xFF313244),
                  borderRadius: BorderRadius.circular(6),
                  border: Border.all(
                    color: isSelected
                        ? const Color(0xFF00BCD4)
                        : const Color(0xFF45475A),
                    width: 1,
                  ),
                ),
                child: Text(
                  r.$2,
                  style: TextStyle(
                    fontFamily: 'Inter',
                    fontSize: 11,
                    fontWeight: FontWeight.w500,
                    color: isSelected
                        ? const Color(0xFF00BCD4)
                        : const Color(0xFF7F849C),
                  ),
                ),
              ),
            );
          }).toList(),
        ),
      ],
    );
  }
}

// ---------------------------------------------------------------------------
// Compact text field for numeric inputs
// ---------------------------------------------------------------------------
class _CompactTextField extends StatelessWidget {
  final TextEditingController controller;
  final String? suffix;
  final String? hint;

  const _CompactTextField({
    required this.controller,
    this.suffix,
    this.hint,
  });

  @override
  Widget build(BuildContext context) {
    return Container(
      height: 32,
      padding: const EdgeInsets.symmetric(horizontal: 10),
      decoration: BoxDecoration(
        color: const Color(0xFF313244),
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: const Color(0xFF45475A)),
      ),
      child: Row(
        children: [
          Expanded(
            child: TextField(
              controller: controller,
              keyboardType: TextInputType.number,
              style: const TextStyle(
                fontFamily: 'JetBrainsMono',
                fontSize: 12,
                color: Color(0xFFCDD6F4),
              ),
              decoration: InputDecoration(
                border: InputBorder.none,
                isDense: true,
                contentPadding: EdgeInsets.zero,
                hintText: hint,
                hintStyle: const TextStyle(
                  fontFamily: 'JetBrainsMono',
                  fontSize: 12,
                  color: Color(0xFF45475A),
                ),
              ),
            ),
          ),
          if (suffix != null)
            Text(
              suffix!,
              style: const TextStyle(
                fontFamily: 'Inter',
                fontSize: 11,
                color: Color(0xFF7F849C),
              ),
            ),
        ],
      ),
    );
  }
}

// ---------------------------------------------------------------------------
// Small number field with label
// ---------------------------------------------------------------------------
class _SmallNumberField extends StatelessWidget {
  final String label;
  final TextEditingController controller;

  const _SmallNumberField({
    required this.label,
    required this.controller,
  });

  @override
  Widget build(BuildContext context) {
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(
          '$label: ',
          style: const TextStyle(
            fontFamily: 'Inter',
            fontSize: 12,
            color: Color(0xFF7F849C),
          ),
        ),
        SizedBox(
          width: 50,
          child: _CompactTextField(controller: controller),
        ),
      ],
    );
  }
}
