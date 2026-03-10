use crate::probes::Probe;
use crate::types::{MetricResult, MetricValue, ProbeResult, Score};
use anyhow::Result;
use async_trait::async_trait;
use std::time::Instant;

pub struct LighthouseProbe;

impl LighthouseProbe {
    pub fn new() -> Self { Self }
}

#[async_trait]
impl Probe for LighthouseProbe {
    fn name(&self) -> &str { "Lighthouse Correlation" }
    fn category(&self) -> &str { "Lighthouse Comparison" }
    fn timeout_secs(&self) -> u64 { 120 }

    async fn run(&self, url: &str) -> Result<ProbeResult> {
        let start = Instant::now();
        let mut metrics = Vec::new();

        // Check if lighthouse is available
        let which = tokio::process::Command::new("which")
            .arg("lighthouse")
            .output()
            .await;

        let lighthouse_available = which.map(|o| o.status.success()).unwrap_or(false);

        if !lighthouse_available {
            metrics.push(MetricResult {
                name: "Lighthouse Status".to_string(),
                value: MetricValue::Text("Not installed".to_string()),
                unit: String::new(),
                score: Score::NeedsWork,
                recommendation: Some("Install Lighthouse CLI: npm install -g lighthouse".to_string()),
            });

            let duration_ms = start.elapsed().as_millis();
            return Ok(ProbeResult {
                probe_name: self.name().to_string(),
                category: self.category().to_string(),
                metrics,
                duration_ms,
                error: Some("Lighthouse CLI not found".to_string()),
            });
        }

        // Run lighthouse in JSON output mode
        let output = tokio::process::Command::new("lighthouse")
            .arg(url)
            .arg("--output=json")
            .arg("--quiet")
            .arg("--chrome-flags=--headless=new --no-sandbox --disable-gpu")
            .arg("--only-categories=performance,accessibility,best-practices,seo")
            .output()
            .await;

        match output {
            Ok(result) if result.status.success() => {
                let stdout = String::from_utf8_lossy(&result.stdout);

                if let Ok(report) = serde_json::from_str::<serde_json::Value>(&stdout) {
                    // Extract category scores
                    if let Some(categories) = report.get("categories") {
                        if let Some(perf) = categories.get("performance")
                            .and_then(|c| c.get("score"))
                            .and_then(|s| s.as_f64())
                        {
                            let score_pct = perf * 100.0;
                            metrics.push(MetricResult {
                                name: "LH Performance".to_string(),
                                value: MetricValue::Number(score_pct),
                                unit: "score".to_string(),
                                score: if score_pct >= 90.0 { Score::Good }
                                    else if score_pct >= 50.0 { Score::NeedsWork }
                                    else { Score::Poor },
                                recommendation: if score_pct < 50.0 {
                                    Some("Lighthouse performance score is poor — focus on Core Web Vitals".to_string())
                                } else { None },
                            });
                        }

                        if let Some(a11y) = categories.get("accessibility")
                            .and_then(|c| c.get("score"))
                            .and_then(|s| s.as_f64())
                        {
                            let score_pct = a11y * 100.0;
                            metrics.push(MetricResult {
                                name: "LH Accessibility".to_string(),
                                value: MetricValue::Number(score_pct),
                                unit: "score".to_string(),
                                score: if score_pct >= 90.0 { Score::Good }
                                    else if score_pct >= 50.0 { Score::NeedsWork }
                                    else { Score::Poor },
                                recommendation: if score_pct < 90.0 {
                                    Some("Run 'lighthouse --view' to see specific accessibility issues".to_string())
                                } else { None },
                            });
                        }

                        if let Some(bp) = categories.get("best-practices")
                            .and_then(|c| c.get("score"))
                            .and_then(|s| s.as_f64())
                        {
                            let score_pct = bp * 100.0;
                            metrics.push(MetricResult {
                                name: "LH Best Practices".to_string(),
                                value: MetricValue::Number(score_pct),
                                unit: "score".to_string(),
                                score: if score_pct >= 90.0 { Score::Good }
                                    else if score_pct >= 50.0 { Score::NeedsWork }
                                    else { Score::Poor },
                                recommendation: None,
                            });
                        }

                        if let Some(seo) = categories.get("seo")
                            .and_then(|c| c.get("score"))
                            .and_then(|s| s.as_f64())
                        {
                            let score_pct = seo * 100.0;
                            metrics.push(MetricResult {
                                name: "LH SEO".to_string(),
                                value: MetricValue::Number(score_pct),
                                unit: "score".to_string(),
                                score: if score_pct >= 90.0 { Score::Good }
                                    else if score_pct >= 50.0 { Score::NeedsWork }
                                    else { Score::Poor },
                                recommendation: if score_pct < 90.0 {
                                    Some("SEO score below 90 — check meta tags, structured data, and mobile-friendliness".to_string())
                                } else { None },
                            });
                        }
                    }

                    // Extract key performance audits for correlation
                    if let Some(audits) = report.get("audits") {
                        // LCP from Lighthouse
                        if let Some(lcp_val) = audits.get("largest-contentful-paint")
                            .and_then(|a| a.get("numericValue"))
                            .and_then(|v| v.as_f64())
                        {
                            metrics.push(MetricResult {
                                name: "LH LCP".to_string(),
                                value: MetricValue::Number(lcp_val),
                                unit: "ms".to_string(),
                                score: if lcp_val < 2500.0 { Score::Good }
                                    else if lcp_val < 4000.0 { Score::NeedsWork }
                                    else { Score::Poor },
                                recommendation: None,
                            });
                        }

                        // FCP from Lighthouse
                        if let Some(fcp_val) = audits.get("first-contentful-paint")
                            .and_then(|a| a.get("numericValue"))
                            .and_then(|v| v.as_f64())
                        {
                            metrics.push(MetricResult {
                                name: "LH FCP".to_string(),
                                value: MetricValue::Number(fcp_val),
                                unit: "ms".to_string(),
                                score: if fcp_val < 1800.0 { Score::Good }
                                    else if fcp_val < 3000.0 { Score::NeedsWork }
                                    else { Score::Poor },
                                recommendation: None,
                            });
                        }

                        // CLS from Lighthouse
                        if let Some(cls_val) = audits.get("cumulative-layout-shift")
                            .and_then(|a| a.get("numericValue"))
                            .and_then(|v| v.as_f64())
                        {
                            metrics.push(MetricResult {
                                name: "LH CLS".to_string(),
                                value: MetricValue::Number(cls_val),
                                unit: "score".to_string(),
                                score: if cls_val < 0.1 { Score::Good }
                                    else if cls_val < 0.25 { Score::NeedsWork }
                                    else { Score::Poor },
                                recommendation: None,
                            });
                        }

                        // TBT (Total Blocking Time) — Lighthouse's lab equivalent of INP
                        if let Some(tbt_val) = audits.get("total-blocking-time")
                            .and_then(|a| a.get("numericValue"))
                            .and_then(|v| v.as_f64())
                        {
                            metrics.push(MetricResult {
                                name: "LH Total Blocking Time".to_string(),
                                value: MetricValue::Number(tbt_val),
                                unit: "ms".to_string(),
                                score: if tbt_val < 200.0 { Score::Good }
                                    else if tbt_val < 600.0 { Score::NeedsWork }
                                    else { Score::Poor },
                                recommendation: if tbt_val > 600.0 {
                                    Some("High blocking time — reduce long tasks and break up heavy JS execution".to_string())
                                } else { None },
                            });
                        }

                        // Speed Index
                        if let Some(si_val) = audits.get("speed-index")
                            .and_then(|a| a.get("numericValue"))
                            .and_then(|v| v.as_f64())
                        {
                            metrics.push(MetricResult {
                                name: "LH Speed Index".to_string(),
                                value: MetricValue::Number(si_val),
                                unit: "ms".to_string(),
                                score: if si_val < 3400.0 { Score::Good }
                                    else if si_val < 5800.0 { Score::NeedsWork }
                                    else { Score::Poor },
                                recommendation: None,
                            });
                        }

                        // TTFB from Lighthouse
                        if let Some(ttfb_val) = audits.get("server-response-time")
                            .and_then(|a| a.get("numericValue"))
                            .and_then(|v| v.as_f64())
                        {
                            metrics.push(MetricResult {
                                name: "LH TTFB".to_string(),
                                value: MetricValue::Number(ttfb_val),
                                unit: "ms".to_string(),
                                score: if ttfb_val < 200.0 { Score::Good }
                                    else if ttfb_val < 600.0 { Score::NeedsWork }
                                    else { Score::Poor },
                                recommendation: None,
                            });
                        }
                    }
                }
            }
            Ok(result) => {
                let stderr = String::from_utf8_lossy(&result.stderr);
                metrics.push(MetricResult {
                    name: "Lighthouse Status".to_string(),
                    value: MetricValue::Text("Failed to run".to_string()),
                    unit: String::new(),
                    score: Score::Poor,
                    recommendation: Some(format!("Lighthouse error: {}", stderr.chars().take(200).collect::<String>())),
                });
            }
            Err(e) => {
                metrics.push(MetricResult {
                    name: "Lighthouse Status".to_string(),
                    value: MetricValue::Text("Error".to_string()),
                    unit: String::new(),
                    score: Score::Poor,
                    recommendation: Some(format!("Failed to execute Lighthouse: {}", e)),
                });
            }
        }

        let duration_ms = start.elapsed().as_millis();
        Ok(ProbeResult {
            probe_name: self.name().to_string(),
            category: self.category().to_string(),
            metrics,
            duration_ms,
            error: None,
        })
    }
}
