use crate::probes::Probe;
use crate::warm;
use crate::types::{MetricResult, MetricValue, ProbeResult, Score, WaterfallEntry};
use crate::utils::metrics::make_metric;
use anyhow::Result;
use async_trait::async_trait;
use chromiumoxide::browser::{Browser, BrowserConfig};
use futures::StreamExt;
use std::time::Instant;
use url::Url;

pub struct WaterfallProbe;

impl WaterfallProbe {
    pub fn new() -> Self { Self }
}

#[async_trait]
impl Probe for WaterfallProbe {
    fn name(&self) -> &str { "Waterfall Analysis" }
    fn category(&self) -> &str { "Network Waterfall" }
    fn timeout_secs(&self) -> u64 { 60 }

    async fn run(&self, url: &str) -> Result<ProbeResult> {
        let start = Instant::now();
        let page_host = Url::parse(url)?.host_str().unwrap_or("").to_string();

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

        // Inject resource timing collector before navigation
        page.evaluate(r#"
            window.__waterfall = [];
            const origObserve = PerformanceObserver;
            new origObserve((list) => {
                for (const entry of list.getEntries()) {
                    if (entry.entryType === 'resource' || entry.entryType === 'navigation') {
                        window.__waterfall.push({
                            name: entry.name,
                            entryType: entry.entryType,
                            initiatorType: entry.initiatorType || 'navigation',
                            startTime: entry.startTime,
                            domainLookupStart: entry.domainLookupStart,
                            domainLookupEnd: entry.domainLookupEnd,
                            connectStart: entry.connectStart,
                            connectEnd: entry.connectEnd,
                            secureConnectionStart: entry.secureConnectionStart,
                            requestStart: entry.requestStart,
                            responseStart: entry.responseStart,
                            responseEnd: entry.responseEnd,
                            transferSize: entry.transferSize,
                            encodedBodySize: entry.encodedBodySize,
                            decodedBodySize: entry.decodedBodySize,
                            duration: entry.duration,
                            responseStatus: entry.responseStatus || 200
                        });
                    }
                }
            }).observe({type: 'resource', buffered: true});

            new origObserve((list) => {
                for (const entry of list.getEntries()) {
                    window.__waterfall.unshift({
                        name: entry.name,
                        entryType: 'navigation',
                        initiatorType: 'navigation',
                        startTime: 0,
                        domainLookupStart: entry.domainLookupStart,
                        domainLookupEnd: entry.domainLookupEnd,
                        connectStart: entry.connectStart,
                        connectEnd: entry.connectEnd,
                        secureConnectionStart: entry.secureConnectionStart,
                        requestStart: entry.requestStart,
                        responseStart: entry.responseStart,
                        responseEnd: entry.responseEnd,
                        transferSize: entry.transferSize,
                        encodedBodySize: entry.encodedBodySize,
                        decodedBodySize: entry.decodedBodySize,
                        duration: entry.duration,
                        responseStatus: 200
                    });
                }
            }).observe({type: 'navigation', buffered: true});
        "#).await.ok();

        // Warm mode: load once to fill cache, then reset and measure
        if warm::is_enabled() {
            warm::notify_warming(self.name());
            page.goto(url).await?;
            // Wait for full page load so all resources are cached
            tokio::time::sleep(std::time::Duration::from_secs(7)).await;
            page.goto("about:blank").await?;
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            // Reset waterfall collector
            page.evaluate("window.__waterfall = [];").await.ok();
        }

        page.goto(url).await?;
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;

        // Collect waterfall data
        let waterfall_json = page.evaluate("JSON.stringify(window.__waterfall || [])").await;

        let mut entries: Vec<WaterfallEntry> = Vec::new();
        let mut metrics = Vec::new();

        if let Ok(result) = waterfall_json {
            if let Some(json_str) = result.value().and_then(|v| v.as_str()) {
                if let Ok(raw_entries) = serde_json::from_str::<Vec<serde_json::Value>>(json_str) {
                    for entry in &raw_entries {
                        let name = entry.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        let entry_type = entry.get("initiatorType").and_then(|v| v.as_str()).unwrap_or("other");
                        let start_time = entry.get("startTime").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let dns_start = entry.get("domainLookupStart").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let dns_end = entry.get("domainLookupEnd").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let connect_start = entry.get("connectStart").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let connect_end = entry.get("connectEnd").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let secure_start = entry.get("secureConnectionStart").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let request_start = entry.get("requestStart").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let response_start = entry.get("responseStart").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let response_end = entry.get("responseEnd").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let transfer_size = entry.get("transferSize").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let status = entry.get("responseStatus").and_then(|v| v.as_u64()).unwrap_or(200) as u16;

                        let dns_ms = dns_end - dns_start;
                        let connect_ms = if secure_start > 0.0 { secure_start - connect_start } else { connect_end - connect_start };
                        let tls_ms = if secure_start > 0.0 { connect_end - secure_start } else { 0.0 };
                        let wait_ms = response_start - request_start;
                        let download_ms = response_end - response_start;
                        let total_ms = response_end - start_time;

                        let resource_host = Url::parse(name).ok()
                            .and_then(|u| u.host_str().map(|h| h.to_string()))
                            .unwrap_or_default();
                        let is_third_party = !resource_host.is_empty() && resource_host != page_host;

                        entries.push(WaterfallEntry {
                            url: name.to_string(),
                            resource_type: entry_type.to_string(),
                            start_ms: start_time,
                            dns_ms: dns_ms.max(0.0),
                            connect_ms: connect_ms.max(0.0),
                            tls_ms: tls_ms.max(0.0),
                            wait_ms: wait_ms.max(0.0),
                            download_ms: download_ms.max(0.0),
                            total_ms: total_ms.max(0.0),
                            size_bytes: transfer_size,
                            status,
                            is_third_party,
                        });
                    }
                }
            }
        }

        browser.close().await?;
        handle.abort();

        // Analyze waterfall entries
        if !entries.is_empty() {
            let total_resources = entries.len();
            let total_size: f64 = entries.iter().map(|e| e.size_bytes).sum();
            let total_load_time = entries.iter()
                .map(|e| e.start_ms + e.total_ms)
                .fold(0.0_f64, |a, b| a.max(b));

            let longest = entries.iter()
                .max_by(|a, b| a.total_ms.partial_cmp(&b.total_ms).unwrap())
                .unwrap();

            let third_party_count = entries.iter().filter(|e| e.is_third_party).count();
            let third_party_size: f64 = entries.iter().filter(|e| e.is_third_party).map(|e| e.size_bytes).sum();

            // Count concurrent connections (max overlapping resources)
            let mut events: Vec<(f64, i32)> = Vec::new();
            for e in &entries {
                events.push((e.start_ms, 1));
                events.push((e.start_ms + e.total_ms, -1));
            }
            events.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            let mut max_parallel = 0i32;
            let mut current = 0i32;
            for (_, delta) in &events {
                current += delta;
                max_parallel = max_parallel.max(current);
            }

            // Count by resource type
            let mut type_counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
            for e in &entries {
                *type_counts.entry(e.resource_type.clone()).or_insert(0) += 1;
            }

            // Avg wait time (TTFB per resource)
            let avg_wait: f64 = entries.iter().map(|e| e.wait_ms).sum::<f64>() / total_resources as f64;

            metrics.push(make_metric("Total Load Time", total_load_time, "ms"));
            metrics.push(MetricResult {
                name: "Total Resources".to_string(),
                value: MetricValue::Number(total_resources as f64),
                unit: "count".to_string(),
                score: Score::Good,
                recommendation: None,
            });
            metrics.push(MetricResult {
                name: "Total Transfer".to_string(),
                value: MetricValue::Number(total_size),
                unit: "bytes".to_string(),
                score: if total_size < 1_500_000.0 { Score::Good } else if total_size < 5_000_000.0 { Score::NeedsWork } else { Score::Poor },
                recommendation: None,
            });
            metrics.push(make_metric("Longest Resource", longest.total_ms, "ms"));
            metrics.push(MetricResult {
                name: "Slowest Resource".to_string(),
                value: MetricValue::Text(truncate_url(&longest.url, 60)),
                unit: String::new(),
                score: Score::Good,
                recommendation: None,
            });
            metrics.push(make_metric("Parallel Connections", max_parallel as f64, "count"));

            metrics.push(MetricResult {
                name: "Avg Resource TTFB".to_string(),
                value: MetricValue::Number(avg_wait),
                unit: "ms".to_string(),
                score: if avg_wait < 100.0 { Score::Good } else if avg_wait < 300.0 { Score::NeedsWork } else { Score::Poor },
                recommendation: None,
            });

            // Resource type breakdown
            let mut type_summary: Vec<String> = type_counts.iter()
                .map(|(k, v)| format!("{}:{}", k, v))
                .collect();
            type_summary.sort();
            metrics.push(MetricResult {
                name: "Resource Types".to_string(),
                value: MetricValue::Text(type_summary.join(", ")),
                unit: String::new(),
                score: Score::Good,
                recommendation: None,
            });

            // Third-party breakdown
            metrics.push(MetricResult {
                name: "3P Resources".to_string(),
                value: MetricValue::Text(format!("{} requests, {}", third_party_count, format_size(third_party_size))),
                unit: String::new(),
                score: if third_party_count > 15 { Score::NeedsWork } else { Score::Good },
                recommendation: if third_party_count > 15 {
                    Some("High number of third-party requests — consider reducing or lazy-loading".to_string())
                } else { None },
            });

            // Failed resources
            let failed = entries.iter().filter(|e| e.status >= 400).count();
            if failed > 0 {
                metrics.push(MetricResult {
                    name: "Failed Resources".to_string(),
                    value: MetricValue::Number(failed as f64),
                    unit: "count".to_string(),
                    score: Score::Poor,
                    recommendation: Some("Fix or remove resources returning 4xx/5xx errors".to_string()),
                });
            }
        }

        // Store waterfall entries in a special metric for later rendering
        if !entries.is_empty() {
            let waterfall_json = serde_json::to_string(&entries).unwrap_or_default();
            metrics.push(MetricResult {
                name: "__waterfall_data".to_string(),
                value: MetricValue::Text(waterfall_json),
                unit: "json".to_string(),
                score: Score::Good,
                recommendation: None,
            });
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

fn truncate_url(url: &str, max: usize) -> String {
    if url.len() <= max {
        url.to_string()
    } else {
        format!("{}...{}", &url[..max/2], &url[url.len()-max/2..])
    }
}

fn format_size(bytes: f64) -> String {
    if bytes >= 1_000_000.0 {
        format!("{:.1} MB", bytes / 1_000_000.0)
    } else if bytes >= 1_000.0 {
        format!("{:.1} KB", bytes / 1_000.0)
    } else {
        format!("{} B", bytes as i64)
    }
}
