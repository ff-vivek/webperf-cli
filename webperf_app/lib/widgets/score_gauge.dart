import 'dart:math' as math;
import 'package:flutter/material.dart';
import '../theme.dart';

class ScoreGauge extends StatefulWidget {
  final double score;
  final String grade;
  final double size;

  const ScoreGauge({
    super.key,
    required this.score,
    required this.grade,
    this.size = 200,
  });

  @override
  State<ScoreGauge> createState() => _ScoreGaugeState();
}

class _ScoreGaugeState extends State<ScoreGauge>
    with SingleTickerProviderStateMixin {
  late AnimationController _controller;
  late Animation<double> _animation;

  @override
  void initState() {
    super.initState();
    _controller = AnimationController(
      vsync: this,
      duration: const Duration(milliseconds: 1200),
    );
    _animation = CurvedAnimation(
      parent: _controller,
      curve: Curves.easeOutCubic,
    );
    _controller.forward();
  }

  @override
  void didUpdateWidget(ScoreGauge oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.score != widget.score) {
      _controller.reset();
      _controller.forward();
    }
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: _animation,
      builder: (context, _) {
        return SizedBox(
          width: widget.size,
          height: widget.size,
          child: CustomPaint(
            painter: _GaugePainter(
              score: widget.score,
              animationValue: _animation.value,
              color: scoreColor(widget.score),
            ),
            child: Center(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(
                    widget.grade,
                    style: TextStyle(
                      fontFamily: 'Inter',
                      fontSize: widget.size * 0.24,
                      fontWeight: FontWeight.w700,
                      color: scoreColor(widget.score),
                      height: 1,
                    ),
                  ),
                  const SizedBox(height: 4),
                  Text(
                    widget.score.toStringAsFixed(0),
                    style: TextStyle(
                      fontFamily: 'Inter',
                      fontSize: widget.size * 0.14,
                      fontWeight: FontWeight.w400,
                      color: const Color(0xFFCDD6F4),
                      height: 1,
                    ),
                  ),
                  Text(
                    '/ 100',
                    style: TextStyle(
                      fontFamily: 'Inter',
                      fontSize: widget.size * 0.08,
                      fontWeight: FontWeight.w400,
                      color: const Color(0xFF7F849C),
                      height: 1.4,
                    ),
                  ),
                ],
              ),
            ),
          ),
        );
      },
    );
  }
}

class _GaugePainter extends CustomPainter {
  final double score;
  final double animationValue;
  final Color color;

  static const double _startAngle = 135 * math.pi / 180; // 135°
  static const double _sweepTotal = 270 * math.pi / 180; // 270°

  _GaugePainter({
    required this.score,
    required this.animationValue,
    required this.color,
  });

  @override
  void paint(Canvas canvas, Size size) {
    final center = Offset(size.width / 2, size.height / 2);
    final strokeWidth = size.width * 0.09;
    final radius = (size.width - strokeWidth) / 2;
    final rect = Rect.fromCircle(center: center, radius: radius);

    // Background track
    final trackPaint = Paint()
      ..color = const Color(0xFF313244)
      ..style = PaintingStyle.stroke
      ..strokeWidth = strokeWidth
      ..strokeCap = StrokeCap.round;

    canvas.drawArc(rect, _startAngle, _sweepTotal, false, trackPaint);

    // Foreground arc (animated)
    final sweep = (_sweepTotal * (score / 100.0)) * animationValue;
    if (sweep <= 0) return;

    final arcPaint = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = strokeWidth
      ..strokeCap = StrokeCap.round;

    canvas.drawArc(rect, _startAngle, sweep, false, arcPaint);

    // Glow effect: thin bright inner arc
    final glowPaint = Paint()
      ..color = color.withAlpha(60)
      ..style = PaintingStyle.stroke
      ..strokeWidth = strokeWidth * 1.5
      ..strokeCap = StrokeCap.round
      ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 8);

    canvas.drawArc(rect, _startAngle, sweep, false, glowPaint);
  }

  @override
  bool shouldRepaint(_GaugePainter old) =>
      old.score != score ||
      old.animationValue != animationValue ||
      old.color != color;
}
