import 'package:flutter/material.dart';
import '../models/analysis_result.dart';

class RecommendationTile extends StatelessWidget {
  final Recommendation recommendation;

  const RecommendationTile({super.key, required this.recommendation});

  @override
  Widget build(BuildContext context) {
    final priority = recommendation.normalisedPriority;
    final badgeColor = _badgeColor(priority);
    final badgeText = _badgeText(priority);

    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 5),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // Priority badge
          Container(
            width: 44,
            padding: const EdgeInsets.symmetric(vertical: 2),
            decoration: BoxDecoration(
              color: badgeColor.withAlpha(30),
              borderRadius: BorderRadius.circular(5),
              border: Border.all(color: badgeColor.withAlpha(80), width: 1),
            ),
            child: Text(
              badgeText,
              textAlign: TextAlign.center,
              style: TextStyle(
                fontFamily: 'Inter',
                fontSize: 10,
                fontWeight: FontWeight.w700,
                color: badgeColor,
                letterSpacing: 0.5,
              ),
            ),
          ),
          const SizedBox(width: 10),
          // Content
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  recommendation.message,
                  style: const TextStyle(
                    fontFamily: 'Inter',
                    fontSize: 13,
                    color: Color(0xFFCDD6F4),
                    height: 1.4,
                  ),
                ),
                if (recommendation.expectedImpact.isNotEmpty) ...[
                  const SizedBox(height: 3),
                  Text(
                    recommendation.expectedImpact,
                    style: const TextStyle(
                      fontFamily: 'Inter',
                      fontSize: 11,
                      color: Color(0xFF7F849C),
                      height: 1.3,
                    ),
                  ),
                ],
              ],
            ),
          ),
        ],
      ),
    );
  }

  Color _badgeColor(String priority) => priorityColor(priority);
  String _badgeText(String priority) => priorityLabel(priority);
}

Color priorityColor(String priority) {
  switch (priority) {
    case 'critical':
      return const Color(0xFFEE4444);
    case 'high':
      return const Color(0xFFF38BA8);
    case 'medium':
      return const Color(0xFFFAB387);
    default:
      return const Color(0xFF7F849C);
  }
}

String priorityLabel(String priority) {
  switch (priority) {
    case 'critical':
      return 'CRIT';
    case 'high':
      return 'HIGH';
    case 'medium':
      return 'MED';
    default:
      return 'LOW';
  }
}

/// Groups a list of recommendations by priority and renders them in sections.
class RecommendationsPanel extends StatefulWidget {
  final List<Recommendation> recommendations;

  const RecommendationsPanel({super.key, required this.recommendations});

  @override
  State<RecommendationsPanel> createState() => _RecommendationsPanelState();
}

class _RecommendationsPanelState extends State<RecommendationsPanel> {
  static const _groups = ['high', 'medium', 'low'];
  final Map<String, bool> _expanded = {'high': true, 'medium': true, 'low': false};

  @override
  Widget build(BuildContext context) {
    if (widget.recommendations.isEmpty) {
      return const Padding(
        padding: EdgeInsets.all(16),
        child: Text(
          'No recommendations — great job!',
          style: TextStyle(
            fontFamily: 'Inter',
            fontSize: 13,
            color: Color(0xFFA6E3A1),
          ),
        ),
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: _groups.map((priority) {
        final group = widget.recommendations
            .where((r) => r.normalisedPriority == priority)
            .toList();
        if (group.isEmpty) return const SizedBox.shrink();
        return _PriorityGroup(
          priority: priority,
          recommendations: group,
          isExpanded: _expanded[priority] ?? false,
          onToggle: () =>
              setState(() => _expanded[priority] = !(_expanded[priority] ?? false)),
        );
      }).toList(),
    );
  }
}

class _PriorityGroup extends StatelessWidget {
  final String priority;
  final List<Recommendation> recommendations;
  final bool isExpanded;
  final VoidCallback onToggle;

  const _PriorityGroup({
    required this.priority,
    required this.recommendations,
    required this.isExpanded,
    required this.onToggle,
  });

  Color get _headerColor => priorityColor(priority);

  String get _label {
    switch (priority) {
      case 'critical':
        return 'Critical';
      case 'high':
        return 'High Priority';
      case 'medium':
        return 'Medium Priority';
      default:
        return 'Low Priority';
    }
  }

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        InkWell(
          onTap: onToggle,
          borderRadius: BorderRadius.circular(6),
          child: Padding(
            padding: const EdgeInsets.symmetric(vertical: 8, horizontal: 2),
            child: Row(
              children: [
                Container(
                  width: 8,
                  height: 8,
                  decoration: BoxDecoration(
                    color: _headerColor,
                    shape: BoxShape.circle,
                  ),
                ),
                const SizedBox(width: 8),
                Text(
                  '$_label (${recommendations.length})',
                  style: TextStyle(
                    fontFamily: 'Inter',
                    fontSize: 12,
                    fontWeight: FontWeight.w600,
                    color: _headerColor,
                    letterSpacing: 0.3,
                  ),
                ),
                const Spacer(),
                Icon(
                  isExpanded
                      ? Icons.keyboard_arrow_up
                      : Icons.keyboard_arrow_down,
                  size: 16,
                  color: const Color(0xFF7F849C),
                ),
              ],
            ),
          ),
        ),
        if (isExpanded)
          Padding(
            padding: const EdgeInsets.only(left: 16),
            child: Column(
              children: recommendations
                  .map((r) => RecommendationTile(recommendation: r))
                  .toList(),
            ),
          ),
        const SizedBox(height: 4),
      ],
    );
  }
}

// ---------------------------------------------------------------------------
// AI Recommendations Panel
// ---------------------------------------------------------------------------

class AiRecommendationsPanel extends StatelessWidget {
  final List<AiRecommendation> recommendations;

  const AiRecommendationsPanel({super.key, required this.recommendations});

  @override
  Widget build(BuildContext context) {
    if (recommendations.isEmpty) return const SizedBox.shrink();

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: recommendations.map((r) => _AiRecCard(rec: r)).toList(),
    );
  }
}

class _AiRecCard extends StatefulWidget {
  final AiRecommendation rec;

  const _AiRecCard({required this.rec});

  @override
  State<_AiRecCard> createState() => _AiRecCardState();
}

class _AiRecCardState extends State<_AiRecCard> {
  bool _expanded = false;

  Color get _pColor => priorityColor(widget.rec.normalisedPriority);

  Color get _effortColor {
    switch (widget.rec.effort.toLowerCase()) {
      case 'quick-win':
        return const Color(0xFFA6E3A1);
      case 'moderate':
        return const Color(0xFFF9E2AF);
      default:
        return const Color(0xFFFAB387);
    }
  }

  String get _effortLabel {
    switch (widget.rec.effort.toLowerCase()) {
      case 'quick-win':
        return 'Quick Win';
      case 'moderate':
        return 'Moderate';
      default:
        return 'Significant';
    }
  }

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 10),
      child: Material(
        color: Colors.transparent,
        child: InkWell(
          onTap: () => setState(() => _expanded = !_expanded),
          borderRadius: BorderRadius.circular(10),
          child: Container(
            padding: const EdgeInsets.all(14),
            decoration: BoxDecoration(
              color: const Color(0xFF181825),
              borderRadius: BorderRadius.circular(10),
              border: Border.all(
                color: _expanded
                    ? _pColor.withAlpha(60)
                    : const Color(0xFF313244),
              ),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                // Header row: priority badge + title + effort tag
                Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Container(
                      padding: const EdgeInsets.symmetric(
                          horizontal: 6, vertical: 2),
                      decoration: BoxDecoration(
                        color: _pColor.withAlpha(30),
                        borderRadius: BorderRadius.circular(4),
                        border: Border.all(color: _pColor.withAlpha(80)),
                      ),
                      child: Text(
                        priorityLabel(widget.rec.normalisedPriority),
                        style: TextStyle(
                          fontFamily: 'Inter',
                          fontSize: 9,
                          fontWeight: FontWeight.w700,
                          color: _pColor,
                          letterSpacing: 0.5,
                        ),
                      ),
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        widget.rec.title,
                        style: const TextStyle(
                          fontFamily: 'Inter',
                          fontSize: 13,
                          fontWeight: FontWeight.w600,
                          color: Color(0xFFCDD6F4),
                          height: 1.3,
                        ),
                      ),
                    ),
                    const SizedBox(width: 8),
                    Container(
                      padding: const EdgeInsets.symmetric(
                          horizontal: 6, vertical: 2),
                      decoration: BoxDecoration(
                        color: _effortColor.withAlpha(20),
                        borderRadius: BorderRadius.circular(4),
                      ),
                      child: Text(
                        _effortLabel,
                        style: TextStyle(
                          fontFamily: 'Inter',
                          fontSize: 10,
                          fontWeight: FontWeight.w600,
                          color: _effortColor,
                        ),
                      ),
                    ),
                    const SizedBox(width: 6),
                    Icon(
                      _expanded
                          ? Icons.keyboard_arrow_up
                          : Icons.keyboard_arrow_down,
                      size: 16,
                      color: const Color(0xFF7F849C),
                    ),
                  ],
                ),

                // Impact estimate
                if (widget.rec.impactEstimate.isNotEmpty) ...[
                  const SizedBox(height: 6),
                  Text(
                    widget.rec.impactEstimate,
                    style: const TextStyle(
                      fontFamily: 'Inter',
                      fontSize: 11,
                      color: Color(0xFF00BCD4),
                    ),
                  ),
                ],

                // Expanded content
                if (_expanded) ...[
                  const SizedBox(height: 10),
                  const Divider(color: Color(0xFF313244), height: 1),
                  const SizedBox(height: 10),

                  // Explanation
                  Text(
                    widget.rec.explanation,
                    style: const TextStyle(
                      fontFamily: 'Inter',
                      fontSize: 12,
                      color: Color(0xFFBAC2DE),
                      height: 1.5,
                    ),
                  ),

                  // Implementation steps
                  if (widget.rec.implementation.isNotEmpty) ...[
                    const SizedBox(height: 12),
                    const Text(
                      'Implementation',
                      style: TextStyle(
                        fontFamily: 'Inter',
                        fontSize: 11,
                        fontWeight: FontWeight.w700,
                        color: Color(0xFF7F849C),
                        letterSpacing: 0.5,
                      ),
                    ),
                    const SizedBox(height: 6),
                    ...widget.rec.implementation.asMap().entries.map((entry) {
                      return Padding(
                        padding: const EdgeInsets.only(bottom: 4),
                        child: Row(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(
                              '${entry.key + 1}. ',
                              style: const TextStyle(
                                fontFamily: 'JetBrainsMono',
                                fontSize: 11,
                                color: Color(0xFF00BCD4),
                              ),
                            ),
                            Expanded(
                              child: Text(
                                entry.value,
                                style: const TextStyle(
                                  fontFamily: 'Inter',
                                  fontSize: 12,
                                  color: Color(0xFFBAC2DE),
                                  height: 1.4,
                                ),
                              ),
                            ),
                          ],
                        ),
                      );
                    }),
                  ],

                  // Code example
                  if (widget.rec.codeExample != null &&
                      widget.rec.codeExample!.isNotEmpty) ...[
                    const SizedBox(height: 12),
                    Container(
                      width: double.infinity,
                      padding: const EdgeInsets.all(12),
                      decoration: BoxDecoration(
                        color: const Color(0xFF11111B),
                        borderRadius: BorderRadius.circular(8),
                        border: Border.all(color: const Color(0xFF313244)),
                      ),
                      child: SelectableText(
                        widget.rec.codeExample!,
                        style: const TextStyle(
                          fontFamily: 'JetBrainsMono',
                          fontSize: 11,
                          color: Color(0xFFA6E3A1),
                          height: 1.5,
                        ),
                      ),
                    ),
                  ],

                  // Category tag
                  if (widget.rec.category.isNotEmpty) ...[
                    const SizedBox(height: 10),
                    Container(
                      padding: const EdgeInsets.symmetric(
                          horizontal: 8, vertical: 3),
                      decoration: BoxDecoration(
                        color: const Color(0xFF313244),
                        borderRadius: BorderRadius.circular(4),
                      ),
                      child: Text(
                        widget.rec.category,
                        style: const TextStyle(
                          fontFamily: 'Inter',
                          fontSize: 10,
                          color: Color(0xFF7F849C),
                        ),
                      ),
                    ),
                  ],
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}
