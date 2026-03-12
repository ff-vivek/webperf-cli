use crate::probes::Probe;
use crate::warm;
use crate::types::{MetricResult, MetricValue, ProbeResult, Score};
use crate::utils::metrics::make_metric;
use anyhow::Result;
use async_trait::async_trait;
use chromiumoxide::browser::{Browser, BrowserConfig};
use chromiumoxide::cdp::js_protocol::profiler::{
    StartPreciseCoverageParams, TakePreciseCoverageParams,
};
use chromiumoxide::cdp::browser_protocol::css::{
    StartRuleUsageTrackingParams, StopRuleUsageTrackingParams,
};
use futures::StreamExt;
use std::time::Instant;

pub struct CoverageProbe;

impl CoverageProbe {
    pub fn new() -> Self { Self }
}

#[async_trait]
impl Probe for CoverageProbe {
    fn name(&self) -> &str { "Code Coverage" }
    fn category(&self) -> &str { "Unused Code Detection" }
    fn timeout_secs(&self) -> u64 { 60 }

    async fn run(&self, url: &str) -> Result<ProbeResult> {
        let start = Instant::now();

        let user_data = tempfile::tempdir()?;
        let (mut browser, mut handler) = Browser::launch(
            BrowserConfig::builder()
                .no_sandbox()
                .arg("--disable-gpu")
                .arg("--headless=new")
                .user_data_dir(user_data.path())
                .window_size(1920, 1080)
                .build()
                .map_err(|e| anyhow::anyhow!("{}", e))?,
        ).await?;

        let handle = tokio::spawn(async move {
            while let Some(_event) = handler.next().await {}
        });

        let page = browser.new_page("about:blank").await?;

        // Enable Profiler domain first, then start coverage
        page.execute(
            chromiumoxide::cdp::js_protocol::profiler::EnableParams::default()
        ).await?;

        page.execute(
            StartPreciseCoverageParams::builder()
                .call_count(false)
                .detailed(true)
                .allow_triggered_updates(false)
                .build()
        ).await?;

        // Enable CSS coverage
        page.execute(StartRuleUsageTrackingParams::default()).await?;

        // Warm mode: pre-load to fill cache
        if warm::is_enabled() {
            warm::notify_warming(self.name());
            page.goto(url).await?;
            tokio::time::sleep(std::time::Duration::from_secs(7)).await;
            page.goto("about:blank").await?;
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }

        // Navigate and wait for load
        page.goto(url).await?;
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;

        // Scroll to trigger lazy-loaded code
        page.evaluate(r#"
            window.scrollTo(0, document.body.scrollHeight / 2);
        "#).await.ok();
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;

        let mut metrics = Vec::new();

        // Collect JS coverage
        let js_coverage = page.execute(TakePreciseCoverageParams::default()).await;

        if let Ok(js_result) = js_coverage {
            let mut total_js_bytes = 0u64;
            let mut used_js_bytes = 0u64;
            let mut script_count = 0u32;
            let mut largest_unused_script = String::new();
            let mut largest_unused_bytes = 0u64;

            for script in &js_result.result.result {
                let script_url = &script.url;
                if script_url.is_empty() || script_url.starts_with("about:") { continue; }

                script_count += 1;

                for func in &script.functions {
                    for range in &func.ranges {
                        let range_size = (range.end_offset - range.start_offset) as u64;
                        total_js_bytes += range_size;
                        if range.count > 0 {
                            used_js_bytes += range_size;
                        }
                    }
                }

                // Track largest unused
                let script_total: u64 = script.functions.iter()
                    .flat_map(|f| &f.ranges)
                    .map(|r| (r.end_offset - r.start_offset) as u64)
                    .sum();
                let script_used: u64 = script.functions.iter()
                    .flat_map(|f| &f.ranges)
                    .filter(|r| r.count > 0)
                    .map(|r| (r.end_offset - r.start_offset) as u64)
                    .sum();
                let script_unused = script_total.saturating_sub(script_used);

                if script_unused > largest_unused_bytes {
                    largest_unused_bytes = script_unused;
                    largest_unused_script = truncate_url(script_url, 60);
                }
            }

            let unused_js = total_js_bytes.saturating_sub(used_js_bytes);
            let used_pct = if total_js_bytes > 0 {
                (used_js_bytes as f64 / total_js_bytes as f64) * 100.0
            } else { 100.0 };

            metrics.push(MetricResult {
                name: "JS Scripts Analyzed".to_string(),
                value: MetricValue::Number(script_count as f64),
                unit: "count".to_string(),
                score: Score::Good,
                recommendation: None,
            });
            metrics.push(MetricResult {
                name: "JS Total Size".to_string(),
                value: MetricValue::Number(total_js_bytes as f64),
                unit: "bytes".to_string(),
                score: Score::Good,
                recommendation: None,
            });
            metrics.push(make_metric("JS Coverage Used", used_pct, "%"));
            metrics.push(make_metric("Unused JS", unused_js as f64, "bytes"));

            if !largest_unused_script.is_empty() && largest_unused_bytes > 10_000 {
                metrics.push(MetricResult {
                    name: "Largest Unused JS".to_string(),
                    value: MetricValue::Text(format!("{} ({})", largest_unused_script,
                        crate::utils::format::format_bytes(largest_unused_bytes as f64))),
                    unit: String::new(),
                    score: if largest_unused_bytes > 100_000 { Score::Poor } else { Score::NeedsWork },
                    recommendation: Some(format!(
                        "Consider code-splitting {} — {} of unused JS",
                        largest_unused_script,
                        crate::utils::format::format_bytes(largest_unused_bytes as f64)
                    )),
                });
            }
        }

        // Collect CSS coverage
        let css_coverage = page.execute(StopRuleUsageTrackingParams::default()).await;

        if let Ok(css_result) = css_coverage {
            let total_rules = css_result.rule_usage.len();
            let used_rules = css_result.rule_usage.iter().filter(|r| r.used).count();
            let unused_rules = total_rules - used_rules;

            let used_pct = if total_rules > 0 {
                (used_rules as f64 / total_rules as f64) * 100.0
            } else { 100.0 };

            metrics.push(MetricResult {
                name: "CSS Rules Total".to_string(),
                value: MetricValue::Number(total_rules as f64),
                unit: "rules".to_string(),
                score: Score::Good,
                recommendation: None,
            });
            metrics.push(make_metric("CSS Coverage Used", used_pct, "%"));
            metrics.push(MetricResult {
                name: "Unused CSS Rules".to_string(),
                value: MetricValue::Number(unused_rules as f64),
                unit: "rules".to_string(),
                score: if unused_rules > 500 { Score::Poor } else if unused_rules > 200 { Score::NeedsWork } else { Score::Good },
                recommendation: if unused_rules > 200 {
                    Some(format!("{} unused CSS rules — use PurgeCSS or CSS tree-shaking to remove dead code", unused_rules))
                } else { None },
            });
        }

        // Stop JS coverage
        let _: std::result::Result<chromiumoxide::cdp::js_protocol::profiler::StopReturns, _> =
            page.execute(chromiumoxide::cdp::js_protocol::profiler::StopParams::default()).await.map(|r| r.result);
        // Ignore errors on cleanup

        browser.close().await?;
        handle.abort();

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

fn truncate_url(url: &str, max: usize) -> String {
    if url.len() <= max {
        url.to_string()
    } else {
        format!("{}...{}", &url[..max/2], &url[url.len()-max/2..])
    }
}
