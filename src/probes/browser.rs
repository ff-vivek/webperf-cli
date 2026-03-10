use crate::probes::Probe;
use crate::screenshots;
use crate::stability;
use crate::throttle;
use crate::types::{MetricResult, MetricValue, ProbeResult, Score};
use crate::utils::metrics::make_metric;
use anyhow::Result;
use async_trait::async_trait;
use chromiumoxide::browser::{Browser, BrowserConfig};
use chromiumoxide::cdp::browser_protocol::network::EmulateNetworkConditionsParams;
use chromiumoxide::cdp::browser_protocol::page::AddScriptToEvaluateOnNewDocumentParams;
use chromiumoxide::cdp::browser_protocol::performance::GetMetricsParams;
use futures::StreamExt;
use std::time::{Duration, Instant};

pub struct BrowserProbe;

impl BrowserProbe {
    pub fn new() -> Self { Self }
}

#[async_trait]
impl Probe for BrowserProbe {
    fn name(&self) -> &str { "Browser & Runtime" }
    fn category(&self) -> &str { "Core Web Vitals & Runtime" }
    fn timeout_secs(&self) -> u64 { 60 }

    async fn run(&self, url: &str) -> Result<ProbeResult> {
        let start = Instant::now();
        let mut metrics = Vec::new();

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
        page.execute(GetMetricsParams::default()).await?;

        // Inject stability tracker + performance observers BEFORE navigation
        // so they survive the page load
        page.execute(AddScriptToEvaluateOnNewDocumentParams::new(
            format!("{}\n{}", stability::STABILITY_TRACKER, r#"
            window.__perfData = { lcp: 0, cls: 0, longTasks: 0, fcp: 0, paintEntries: [] };

            new PerformanceObserver((list) => {
                const entries = list.getEntries();
                if (entries.length > 0) window.__perfData.lcp = entries[entries.length - 1].startTime;
            }).observe({type: 'largest-contentful-paint', buffered: true});

            new PerformanceObserver((list) => {
                for (const entry of list.getEntries()) {
                    if (!entry.hadRecentInput) window.__perfData.cls += entry.value;
                }
            }).observe({type: 'layout-shift', buffered: true});

            new PerformanceObserver((list) => {
                window.__perfData.longTasks += list.getEntries().length;
            }).observe({type: 'longtask', buffered: true});

            new PerformanceObserver((list) => {
                for (const entry of list.getEntries()) {
                    window.__perfData.paintEntries.push({ name: entry.name, startTime: entry.startTime });
                }
            }).observe({type: 'paint', buffered: true});
            "#),
        )).await?;

        // Apply network throttling if configured
        if let Some(profile) = throttle::get_global() {
            page.execute(EmulateNetworkConditionsParams::new(
                false,
                profile.latency,
                profile.download_throughput,
                profile.upload_throughput,
            ))
            .await?;
        }

        page.goto(url).await?;

        // Smart wait: detect when the page is actually stable
        // instead of a fixed 5s sleep
        let stability = stability::wait_for_stability(
            &page,
            Duration::from_secs(20), // max 20s for heavy apps
            1500,                     // 1.5s quiet = stable
            self.name(),
            &start,
        ).await;

        // Generate filmstrip if screenshots were captured
        if !stability.screenshots.is_empty() {
            screenshots::generate_filmstrip(&stability.screenshots, url);
        }

        // Report stability metrics
        metrics.push(make_metric("Stabilization Time", stability.wait_ms as f64, "ms"));

        // Collect CWV data — now much more accurate after stability wait
        let perf_data = page.evaluate("JSON.stringify(window.__perfData || {})").await;
        if let Ok(result) = perf_data {
            if let Some(json_str) = result.value().and_then(|v| v.as_str()) {
                if let Ok(data) = serde_json::from_str::<serde_json::Value>(json_str) {
                    if let Some(lcp) = data.get("lcp").and_then(|v| v.as_f64()) {
                        if lcp > 0.0 { metrics.push(make_metric("LCP", lcp, "ms")); }
                    }
                    if let Some(cls) = data.get("cls").and_then(|v| v.as_f64()) {
                        metrics.push(make_metric("CLS", cls, "score"));
                    }
                    if let Some(lt) = data.get("longTasks").and_then(|v| v.as_f64()) {
                        metrics.push(make_metric("Long Tasks", lt, "count"));
                    }
                    if let Some(entries) = data.get("paintEntries").and_then(|v| v.as_array()) {
                        for entry in entries {
                            if entry.get("name").and_then(|v| v.as_str()) == Some("first-contentful-paint") {
                                if let Some(fcp) = entry.get("startTime").and_then(|v| v.as_f64()) {
                                    metrics.push(make_metric("FCP", fcp, "ms"));
                                }
                            }
                        }
                    }
                }
            }
        }

        // Chrome performance metrics
        let chrome_metrics = page.execute(GetMetricsParams::default()).await?;
        for metric in &chrome_metrics.result.metrics {
            match metric.name.as_str() {
                "JSHeapUsedSize" => { metrics.push(make_metric("Memory Usage", metric.value, "bytes")); }
                "Nodes" => { metrics.push(make_metric("DOM Size", metric.value, "nodes")); }
                _ => {}
            }
        }

        // Scroll FPS
        let fps_result = page.evaluate(r#"
            new Promise((resolve) => {
                let frames = 0;
                let startTime = performance.now();
                function countFrame() {
                    frames++;
                    if (performance.now() - startTime < 2000) {
                        requestAnimationFrame(countFrame);
                    } else {
                        resolve(frames / ((performance.now() - startTime) / 1000));
                    }
                }
                window.scrollTo(0, document.body.scrollHeight / 2);
                requestAnimationFrame(countFrame);
            })
        "#).await;
        if let Ok(result) = fps_result {
            if let Some(fps) = result.value().and_then(|v| v.as_f64()) {
                metrics.push(make_metric("FPS", fps, "fps"));
            }
        }

        // INP approximation
        let inp_result = page.evaluate(r#"
            new Promise((resolve) => {
                let inp = 0;
                new PerformanceObserver((list) => {
                    for (const entry of list.getEntries()) inp = Math.max(inp, entry.duration);
                }).observe({type: 'event', buffered: true, durationThreshold: 16});
                document.body.click();
                setTimeout(() => resolve(inp), 500);
            })
        "#).await;
        if let Ok(result) = inp_result {
            if let Some(inp) = result.value().and_then(|v| v.as_f64()) {
                if inp > 0.0 { metrics.push(make_metric("INP", inp, "ms")); }
            }
        }

        // Perceived performance
        let perceived_result = page.evaluate(r#"
            (() => {
                const body = document.body.innerHTML.toLowerCase();
                const hasSkeleton = body.includes('skeleton') || body.includes('shimmer') || body.includes('placeholder');
                const hasLoader = body.includes('spinner') || body.includes('loader') || body.includes('loading');
                return JSON.stringify({ hasSkeleton, hasLoader });
            })()
        "#).await;
        if let Ok(result) = perceived_result {
            if let Some(json_str) = result.value().and_then(|v| v.as_str()) {
                if let Ok(data) = serde_json::from_str::<serde_json::Value>(json_str) {
                    let has_skeleton = data.get("hasSkeleton").and_then(|v| v.as_bool()).unwrap_or(false);
                    let has_loader = data.get("hasLoader").and_then(|v| v.as_bool()).unwrap_or(false);

                    metrics.push(MetricResult {
                        name: "Skeleton/Shimmer".to_string(),
                        value: MetricValue::Bool(has_skeleton),
                        unit: String::new(),
                        score: Score::Good,
                        recommendation: if !has_skeleton {
                            Some("Add skeleton screens for better perceived loading experience".to_string())
                        } else { None },
                    });
                    metrics.push(MetricResult {
                        name: "Loading Indicators".to_string(),
                        value: MetricValue::Bool(has_loader),
                        unit: String::new(),
                        score: Score::Good,
                        recommendation: None,
                    });
                }
            }
        }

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
