import 'package:flutter_test/flutter_test.dart';
import 'package:webperf_app/app.dart';

void main() {
  testWidgets('WebPerf app smoke test', (WidgetTester tester) async {
    await tester.pumpWidget(const WebPerfApp());
    expect(find.text('WebPerf'), findsWidgets);
  });
}
