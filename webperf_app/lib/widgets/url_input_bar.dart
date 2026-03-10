import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

class AnalysisOptions {
  final bool lighthouse;
  final bool wcag;
  final String? wcagLevel; // 'a', 'aa', 'aaa'
  final String? throttle; // 'none', 'slow3g', 'fast3g', '4g', 'cable'

  const AnalysisOptions({
    this.lighthouse = false,
    this.wcag = false,
    this.wcagLevel = 'aa',
    this.throttle = 'none',
  });

  AnalysisOptions copyWith({
    bool? lighthouse,
    bool? wcag,
    String? wcagLevel,
    String? throttle,
  }) {
    return AnalysisOptions(
      lighthouse: lighthouse ?? this.lighthouse,
      wcag: wcag ?? this.wcag,
      wcagLevel: wcagLevel ?? this.wcagLevel,
      throttle: throttle ?? this.throttle,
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

  @override
  void initState() {
    super.initState();
    _opts = widget.initial;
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
        constraints: const BoxConstraints(maxWidth: 360),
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
              const SizedBox(height: 16),

              // Lighthouse
              _OptionRow(
                label: 'Lighthouse',
                subtitle: 'Compare with Lighthouse scores',
                value: _opts.lighthouse,
                onChanged: (v) =>
                    setState(() => _opts = _opts.copyWith(lighthouse: v)),
              ),
              const SizedBox(height: 12),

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
                    onChanged: (v) =>
                        setState(() => _opts = _opts.copyWith(wcagLevel: v)),
                  ),
                ),
              ],
              const SizedBox(height: 12),

              // Throttle
              Row(
                children: [
                  const Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          'Network Throttle',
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
                    onChanged: (v) =>
                        setState(() => _opts = _opts.copyWith(throttle: v)),
                  ),
                ],
              ),

              const SizedBox(height: 20),
              const Divider(color: Color(0xFF313244)),
              const SizedBox(height: 12),

              Row(
                mainAxisAlignment: MainAxisAlignment.end,
                children: [
                  TextButton(
                    onPressed: () => Navigator.of(context).pop(),
                    child: const Text('Cancel'),
                  ),
                  const SizedBox(width: 8),
                  ElevatedButton(
                    onPressed: () => Navigator.of(context).pop(_opts),
                    child: const Text('Apply'),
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
          style: const TextStyle(
            fontFamily: 'Inter',
            fontSize: 12,
            color: Color(0xFFCDD6F4),
          ),
          items: _options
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
