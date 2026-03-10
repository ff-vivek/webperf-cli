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

  Color _badgeColor(String priority) {
    switch (priority) {
      case 'high':
        return const Color(0xFFF38BA8);
      case 'medium':
        return const Color(0xFFFAB387);
      default:
        return const Color(0xFF7F849C);
    }
  }

  String _badgeText(String priority) {
    switch (priority) {
      case 'high':
        return 'HIGH';
      case 'medium':
        return 'MED';
      default:
        return 'LOW';
    }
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

  Color get _headerColor {
    switch (priority) {
      case 'high':
        return const Color(0xFFF38BA8);
      case 'medium':
        return const Color(0xFFFAB387);
      default:
        return const Color(0xFF7F849C);
    }
  }

  String get _label {
    switch (priority) {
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
