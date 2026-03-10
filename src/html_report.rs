use crate::types::{AnalysisResult, MetricValue, Score};

pub fn generate_html_report(analysis: &AnalysisResult) -> String {
    let score_color = if analysis.overall_score >= 90.0 { "#0cce6b" }
        else if analysis.overall_score >= 50.0 { "#ffa400" }
        else { "#ff4e42" };

    let mut probe_sections = String::new();
    for probe in &analysis.probes {
        let probe_score = calculate_probe_score_html(probe);
        let probe_color = if probe_score >= 75.0 { "#0cce6b" }
            else if probe_score >= 50.0 { "#ffa400" }
            else { "#ff4e42" };

        let mut metric_rows = String::new();
        for metric in &probe.metrics {
            if metric.name.starts_with("__") { continue; }

            let dot_color = match metric.score {
                Score::Good => "#0cce6b",
                Score::NeedsWork => "#ffa400",
                Score::Poor => "#ff4e42",
            };

            let value_str = match &metric.value {
                MetricValue::Number(n) => {
                    if metric.unit == "bytes" {
                        crate::utils::format::format_bytes(*n)
                    } else if metric.unit == "ms" {
                        crate::utils::format::format_duration(*n)
                    } else if metric.unit == "%" {
                        format!("{:.1}%", n)
                    } else if metric.unit == "score" {
                        format!("{:.2}", n)
                    } else if n.fract() == 0.0 {
                        format!("{}", *n as i64)
                    } else {
                        format!("{:.2}", n)
                    }
                }
                MetricValue::Text(s) => html_escape(s),
                MetricValue::Bool(b) => (if *b { "Yes" } else { "No" }).to_string(),
            };

            let unit_display = match metric.unit.as_str() {
                "bytes" | "ms" | "json" | "" => String::new(),
                u => format!(" {}", u),
            };

            let rec_html = if let Some(ref rec) = metric.recommendation {
                format!(r#"<div class="rec">{}</div>"#, html_escape(rec))
            } else {
                String::new()
            };

            metric_rows.push_str(&format!(
                r#"<tr>
                    <td><span class="dot" style="background:{}"></span>{}</td>
                    <td class="val">{}{}</td>
                    <td>{}</td>
                </tr>"#,
                dot_color,
                html_escape(&metric.name),
                value_str,
                html_escape(&unit_display),
                rec_html,
            ));
        }

        probe_sections.push_str(&format!(
            r#"<div class="probe">
                <div class="probe-header">
                    <h2>{}</h2>
                    <span class="probe-score" style="background:{}">{:.0}</span>
                    <span class="probe-time">{}ms</span>
                </div>
                <table class="metrics">
                    <thead><tr><th>Metric</th><th>Value</th><th>Recommendation</th></tr></thead>
                    <tbody>{}</tbody>
                </table>
            </div>"#,
            html_escape(&probe.category),
            probe_color,
            probe_score,
            probe.duration_ms,
            metric_rows,
        ));
    }

    let mut rec_html = String::new();
    for (i, rec) in analysis.recommendations.iter().enumerate() {
        let priority_class = match rec.priority {
            crate::types::Priority::High => "high",
            crate::types::Priority::Medium => "med",
            crate::types::Priority::Low => "low",
        };
        rec_html.push_str(&format!(
            r#"<div class="rec-item">
                <span class="badge {}">{}</span>
                <div>
                    <div class="rec-msg">{}. {}</div>
                    <div class="rec-impact">{}</div>
                </div>
            </div>"#,
            priority_class,
            rec.priority,
            i + 1,
            html_escape(&rec.message),
            html_escape(&rec.expected_impact),
        ));
    }

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>WebPerf Report — {url}</title>
<style>
*{{margin:0;padding:0;box-sizing:border-box}}
body{{font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,sans-serif;background:#0d1117;color:#c9d1d9;line-height:1.6}}
.container{{max-width:900px;margin:0 auto;padding:24px}}
header{{text-align:center;padding:32px 0;border-bottom:1px solid #21262d}}
h1{{font-size:1.6em;color:#f0f6fc}}
.url{{color:#58a6ff;font-size:0.95em;margin:8px 0}}
.timestamp{{color:#8b949e;font-size:0.85em}}
.score-ring{{display:inline-flex;align-items:center;justify-content:center;width:100px;height:100px;border-radius:50%;border:4px solid {score_color};margin:20px 0}}
.score-ring .value{{font-size:2em;font-weight:bold;color:{score_color}}}
.grade{{font-size:1.1em;color:{score_color};font-weight:bold}}
.probe{{background:#161b22;border:1px solid #21262d;border-radius:8px;margin:16px 0;overflow:hidden}}
.probe-header{{display:flex;align-items:center;gap:12px;padding:12px 16px;background:#0d1117;border-bottom:1px solid #21262d}}
.probe-header h2{{font-size:1em;flex:1;color:#f0f6fc}}
.probe-score{{display:inline-flex;align-items:center;justify-content:center;width:36px;height:36px;border-radius:50%;color:#fff;font-size:0.85em;font-weight:bold}}
.probe-time{{color:#8b949e;font-size:0.8em}}
.metrics{{width:100%;border-collapse:collapse}}
.metrics th{{text-align:left;padding:8px 16px;color:#8b949e;font-size:0.8em;text-transform:uppercase;letter-spacing:0.5px;border-bottom:1px solid #21262d}}
.metrics td{{padding:8px 16px;border-bottom:1px solid #21262d;font-size:0.9em}}
.metrics tr:last-child td{{border-bottom:none}}
.val{{color:#f0f6fc;font-weight:500;white-space:nowrap}}
.dot{{display:inline-block;width:8px;height:8px;border-radius:50%;margin-right:8px;vertical-align:middle}}
.rec{{color:#8b949e;font-size:0.8em;margin-top:4px}}
.recommendations{{margin:24px 0}}
.recommendations h2{{font-size:1.1em;color:#f0f6fc;margin-bottom:12px;padding-bottom:8px;border-bottom:1px solid #21262d}}
.rec-item{{display:flex;gap:12px;align-items:flex-start;padding:10px 0;border-bottom:1px solid #21262d}}
.rec-item:last-child{{border-bottom:none}}
.badge{{display:inline-block;padding:2px 8px;border-radius:4px;font-size:0.75em;font-weight:bold;color:#fff;white-space:nowrap}}
.badge.high{{background:#ff4e42}}
.badge.med{{background:#ffa400}}
.badge.low{{background:#8b949e}}
.rec-msg{{color:#c9d1d9;font-size:0.9em}}
.rec-impact{{color:#8b949e;font-size:0.8em;margin-top:2px}}
footer{{text-align:center;padding:24px;color:#8b949e;font-size:0.8em;border-top:1px solid #21262d;margin-top:32px}}
</style>
</head>
<body>
<div class="container">
<header>
    <h1>WebPerf Report</h1>
    <div class="url">{url}</div>
    <div class="timestamp">{timestamp}</div>
    <div class="score-ring"><span class="value">{score:.0}</span></div>
    <div class="grade">Grade: {grade}</div>
</header>

{probes}

{recs_section}

<footer>
    Generated by WebPerf CLI v0.2.0
</footer>
</div>
</body>
</html>"#,
        url = html_escape(&analysis.url),
        score_color = score_color,
        timestamp = html_escape(&analysis.timestamp),
        score = analysis.overall_score,
        grade = html_escape(&analysis.grade),
        probes = probe_sections,
        recs_section = if analysis.recommendations.is_empty() {
            String::new()
        } else {
            format!(
                r#"<div class="recommendations"><h2>Recommendations</h2>{}</div>"#,
                rec_html
            )
        },
    )
}

fn calculate_probe_score_html(probe: &crate::types::ProbeResult) -> f64 {
    let scored: Vec<f64> = probe.metrics.iter()
        .filter(|m| !m.name.starts_with("__"))
        .map(|m| match m.score {
            Score::Good => 100.0,
            Score::NeedsWork => 60.0,
            Score::Poor => 20.0,
        })
        .collect();
    if scored.is_empty() { 50.0 } else { scored.iter().sum::<f64>() / scored.len() as f64 }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
