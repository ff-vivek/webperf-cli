import 'package:flutter/material.dart';
import '../models/analysis_result.dart';
import '../theme.dart';

class ProbeCard extends StatefulWidget {
  final ProbeResult probe;

  const ProbeCard({super.key, required this.probe});

  @override
  State<ProbeCard> createState() => _ProbeCardState();
}

class _ProbeCardState extends State<ProbeCard> {
  bool _expanded = false;
  static const int _previewCount = 5;

  @override
  Widget build(BuildContext context) {
    final probe = widget.probe;
    final theme = Theme.of(context);
    final metrics = probe.metrics;
    final visibleMetrics =
        _expanded ? metrics : metrics.take(_previewCount).toList();
    final hasMore = metrics.length > _previewCount;

    return Container(
      decoration: BoxDecoration(
        color: theme.cardColor,
        borderRadius: BorderRadius.circular(12),
        border: Border.all(
          color: probe.hasError
              ? const Color(0xFFF38BA8).withAlpha(80)
              : const Color(0xFF313244),
          width: 1,
        ),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // Header
          Padding(
            padding: const EdgeInsets.fromLTRB(14, 12, 14, 10),
            child: Row(
              children: [
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        probe.probeName,
                        style: const TextStyle(
                          fontFamily: 'Inter',
                          fontSize: 13,
                          fontWeight: FontWeight.w600,
                          color: Color(0xFFCDD6F4),
                        ),
                      ),
                      const SizedBox(height: 2),
                      Text(
                        probe.category,
                        style: const TextStyle(
                          fontFamily: 'Inter',
                          fontSize: 11,
                          color: Color(0xFF7F849C),
                        ),
                      ),
                    ],
                  ),
                ),
                _DurationBadge(ms: probe.durationMs),
              ],
            ),
          ),

          const Divider(height: 1, color: Color(0xFF313244)),

          // Error state
          if (probe.hasError)
            Padding(
              padding: const EdgeInsets.all(14),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  const Icon(Icons.error_outline,
                      size: 14, color: Color(0xFFF38BA8)),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Text(
                      probe.error!,
                      style: const TextStyle(
                        fontFamily: 'Inter',
                        fontSize: 12,
                        color: Color(0xFFF38BA8),
                      ),
                    ),
                  ),
                ],
              ),
            )
          else if (metrics.isEmpty)
            const Padding(
              padding: EdgeInsets.all(14),
              child: Text(
                'No metrics collected',
                style: TextStyle(
                  fontFamily: 'Inter',
                  fontSize: 12,
                  color: Color(0xFF7F849C),
                ),
              ),
            )
          else ...[
            Padding(
              padding: const EdgeInsets.fromLTRB(14, 8, 14, 4),
              child: Column(
                children: visibleMetrics
                    .map((m) => _MetricRow(metric: m))
                    .toList(),
              ),
            ),
            if (hasMore)
              InkWell(
                onTap: () => setState(() => _expanded = !_expanded),
                borderRadius: const BorderRadius.only(
                  bottomLeft: Radius.circular(12),
                  bottomRight: Radius.circular(12),
                ),
                child: Padding(
                  padding: const EdgeInsets.fromLTRB(14, 6, 14, 10),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Text(
                        _expanded
                            ? 'Show less'
                            : 'Show ${metrics.length - _previewCount} more',
                        style: const TextStyle(
                          fontFamily: 'Inter',
                          fontSize: 11,
                          color: Color(0xFF00BCD4),
                          fontWeight: FontWeight.w500,
                        ),
                      ),
                      const SizedBox(width: 4),
                      Icon(
                        _expanded
                            ? Icons.keyboard_arrow_up
                            : Icons.keyboard_arrow_down,
                        size: 14,
                        color: const Color(0xFF00BCD4),
                      ),
                    ],
                  ),
                ),
              )
            else
              const SizedBox(height: 10),
          ],
        ],
      ),
    );
  }
}

class _MetricRow extends StatelessWidget {
  final MetricResult metric;

  const _MetricRow({required this.metric});

  @override
  Widget build(BuildContext context) {
    final dotColor = metricScoreColor(metric.score);

    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 4),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsets.only(top: 5),
            child: Container(
              width: 6,
              height: 6,
              decoration: BoxDecoration(
                color: dotColor,
                shape: BoxShape.circle,
              ),
            ),
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              metric.name,
              style: const TextStyle(
                fontFamily: 'Inter',
                fontSize: 12,
                color: Color(0xFFBAC2DE),
              ),
            ),
          ),
          const SizedBox(width: 8),
          Flexible(
            child: Text(
              metric.displayValue,
              textAlign: TextAlign.right,
              style: const TextStyle(
                fontFamily: 'JetBrainsMono',
                fontSize: 11,
                color: Color(0xFFCDD6F4),
                fontWeight: FontWeight.w500,
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _DurationBadge extends StatelessWidget {
  final int ms;

  const _DurationBadge({required this.ms});

  @override
  Widget build(BuildContext context) {
    final label = ms >= 1000 ? '${(ms / 1000).toStringAsFixed(1)}s' : '${ms}ms';
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
      decoration: BoxDecoration(
        color: const Color(0xFF313244),
        borderRadius: BorderRadius.circular(6),
      ),
      child: Text(
        label,
        style: const TextStyle(
          fontFamily: 'JetBrainsMono',
          fontSize: 11,
          color: Color(0xFF7F849C),
          fontWeight: FontWeight.w500,
        ),
      ),
    );
  }
}
