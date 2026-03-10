use crate::probes::Probe;
use crate::screenshots;
use crate::stability;
use crate::types::{MetricResult, MetricValue, ProbeResult, Score};
use crate::utils::metrics::make_metric;
use anyhow::Result;
use async_trait::async_trait;
use chromiumoxide::browser::{Browser, BrowserConfig};
use chromiumoxide::cdp::browser_protocol::network::{
    ConnectionType, EmulateNetworkConditionsParams,
};
use chromiumoxide::cdp::browser_protocol::page::AddScriptToEvaluateOnNewDocumentParams;
use futures::StreamExt;
use std::time::{Duration, Instant};

/// Regional latency profiles (artificial RTT added to simulate distance)
#[derive(Debug, Clone)]
pub struct RegionProfile {
    pub name: &'static str,
    pub label: &'static str,
    pub added_latency_ms: f64,
    pub download_kbps: f64,
    pub upload_kbps: f64,
}

pub const REGIONS: &[RegionProfile] = &[
    RegionProfile { name: "us-east", label: "US East (Virginia)", added_latency_ms: 20.0, download_kbps: 50000.0, upload_kbps: 20000.0 },
    RegionProfile { name: "us-west", label: "US West (Oregon)", added_latency_ms: 60.0, download_kbps: 50000.0, upload_kbps: 20000.0 },
    RegionProfile { name: "eu-west", label: "EU West (Ireland)", added_latency_ms: 80.0, download_kbps: 40000.0, upload_kbps: 15000.0 },
    RegionProfile { name: "eu-central", label: "EU Central (Frankfurt)", added_latency_ms: 90.0, download_kbps: 40000.0, upload_kbps: 15000.0 },
    RegionProfile { name: "ap-south", label: "Asia South (Mumbai)", added_latency_ms: 150.0, download_kbps: 20000.0, upload_kbps: 10000.0 },
    RegionProfile { name: "ap-east", label: "Asia East (Tokyo)", added_latency_ms: 120.0, download_kbps: 30000.0, upload_kbps: 12000.0 },
    RegionProfile { name: "ap-southeast", label: "Asia SE (Singapore)", added_latency_ms: 140.0, download_kbps: 25000.0, upload_kbps: 10000.0 },
    RegionProfile { name: "sa-east", label: "South America (São Paulo)", added_latency_ms: 160.0, download_kbps: 15000.0, upload_kbps: 8000.0 },
    RegionProfile { name: "af-south", label: "Africa (Cape Town)", added_latency_ms: 200.0, download_kbps: 10000.0, upload_kbps: 5000.0 },
    RegionProfile { name: "au", label: "Australia (Sydney)", added_latency_ms: 180.0, download_kbps: 20000.0, upload_kbps: 8000.0 },
];

pub fn find_region(name: &str) -> Option<&'static RegionProfile> {
    REGIONS.iter().find(|r| r.name == name)
}

pub fn list_regions() -> Vec<&'static str> {
    REGIONS.iter().map(|r| r.name).collect()
}

pub struct GeoProbe {
    region: RegionProfile,
}

impl GeoProbe {
    pub fn new(region: RegionProfile) -> Self {
        Self { region }
    }
}

#[async_trait]
impl Probe for GeoProbe {
    fn name(&self) -> &str { "Geographic Simulation" }
    fn category(&self) -> &str { "Geographic Performance" }
    fn timeout_secs(&self) -> u64 { 60 }

    async fn run(&self, url: &str) -> Result<ProbeResult> {
        let start = Instant::now();
        let mut metrics = Vec::new();

        metrics.push(MetricResult {
            name: "Region".to_string(),
            value: MetricValue::Text(self.region.label.to_string()),
            unit: String::new(),
            score: Score::Good,
            recommendation: None,
        });

        metrics.push(MetricResult {
            name: "Added Latency".to_string(),
            value: MetricValue::Number(self.region.added_latency_ms),
            unit: "ms".to_string(),
            score: Score::Good,
            recommendation: Some("Network conditions are emulated via Chrome DevTools Protocol — results approximate real-world latency from this region".to_string()),
        });

        // Launch browser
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

        // Inject stability tracker + performance observers BEFORE navigation
        // so they survive the page load (same pattern as browser.rs)
        page.execute(AddScriptToEvaluateOnNewDocumentParams::new(
            format!("{}\n{}", stability::STABILITY_TRACKER, r#"
            window.__geoPerf = { lcp: 0, fcp: 0, cls: 0, longTasks: [], paintEntries: [] };

            new PerformanceObserver((list) => {
                const entries = list.getEntries();
                if (entries.length > 0) window.__geoPerf.lcp = entries[entries.length - 1].startTime;
            }).observe({type: 'largest-contentful-paint', buffered: true});

            new PerformanceObserver((list) => {
                for (const entry of list.getEntries()) {
                    window.__geoPerf.paintEntries.push({ name: entry.name, startTime: entry.startTime });
                }
            }).observe({type: 'paint', buffered: true});

            new PerformanceObserver((list) => {
                for (const entry of list.getEntries()) {
                    if (!entry.hadRecentInput) window.__geoPerf.cls += entry.value;
                }
            }).observe({type: 'layout-shift', buffered: true});

            new PerformanceObserver((list) => {
                for (const entry of list.getEntries()) {
                    window.__geoPerf.longTasks.push({ duration: Math.round(entry.duration), startTime: Math.round(entry.startTime) });
                }
            }).observe({type: 'longtask', buffered: true});
            "#),
        )).await?;

        // Apply network throttling to simulate geographic distance
        page.execute(
            EmulateNetworkConditionsParams::builder()
                .offline(false)
                .latency(self.region.added_latency_ms)
                .download_throughput(self.region.download_kbps * 1024.0 / 8.0)
                .upload_throughput(self.region.upload_kbps * 1024.0 / 8.0)
                .connection_type(ConnectionType::Cellular4g)
                .build()
                .map_err(|e| anyhow::anyhow!("{}", e))?
        ).await?;

        // Navigate
        let nav_start = Instant::now();
        page.goto(url).await?;

        // Smart wait instead of fixed 6s sleep — wait for actual page stability
        let probe_label = format!("geo-{}", self.region.name);
        let stab = stability::wait_for_stability(
            &page,
            Duration::from_secs(20),
            1500,
            &probe_label,
            &start,
        ).await;

        let page_load_ms = nav_start.elapsed().as_secs_f64() * 1000.0;

        // Generate filmstrip if screenshots were captured
        if !stab.screenshots.is_empty() {
            screenshots::generate_filmstrip(&stab.screenshots, url);
        }

        metrics.push(make_metric("Stabilization Time", stab.wait_ms as f64, "ms"));

        // Collect navigation timing (using modern Navigation Timing API)
        let timing = page.evaluate(r#"
            (() => {
                const nav = performance.getEntriesByType('navigation')[0];
                if (!nav) return JSON.stringify({});
                return JSON.stringify({
                    ttfb: Math.round(nav.responseStart - nav.requestStart),
                    domContentLoaded: Math.round(nav.domContentLoadedEventEnd),
                    loadEvent: Math.round(nav.loadEventEnd),
                    domInteractive: Math.round(nav.domInteractive),
                    redirectTime: Math.round(nav.redirectEnd - nav.redirectStart),
                    dnsLookup: Math.round(nav.domainLookupEnd - nav.domainLookupStart),
                    connectTime: Math.round(nav.connectEnd - nav.connectStart),
                    tlsTime: Math.round(nav.secureConnectionStart > 0 ? nav.connectEnd - nav.secureConnectionStart : 0),
                    transferSize: nav.transferSize || 0,
                });
            })()
        "#).await;

        if let Ok(result) = timing {
            if let Some(json_str) = result.value().and_then(|v| v.as_str()) {
                if let Ok(data) = serde_json::from_str::<serde_json::Value>(json_str) {
                    if let Some(ttfb) = data.get("ttfb").and_then(|v| v.as_f64()) {
                        if ttfb > 0.0 {
                            metrics.push(make_metric("TTFB", ttfb, "ms"));
                        }
                    }
                    if let Some(dns) = data.get("dnsLookup").and_then(|v| v.as_f64()) {
                        if dns > 0.0 {
                            metrics.push(make_metric("DNS Lookup", dns, "ms"));
                        }
                    }
                    if let Some(connect) = data.get("connectTime").and_then(|v| v.as_f64()) {
                        if connect > 0.0 {
                            metrics.push(make_metric("Connection Time", connect, "ms"));
                        }
                    }
                    if let Some(tls) = data.get("tlsTime").and_then(|v| v.as_f64()) {
                        if tls > 0.0 {
                            metrics.push(make_metric("TLS Handshake", tls, "ms"));
                        }
                    }
                    if let Some(dcl) = data.get("domContentLoaded").and_then(|v| v.as_f64()) {
                        if dcl > 0.0 {
                            metrics.push(MetricResult {
                                name: "DOMContentLoaded".to_string(),
                                value: MetricValue::Number(dcl),
                                unit: "ms".to_string(),
                                score: if dcl < 2000.0 { Score::Good } else if dcl < 4000.0 { Score::NeedsWork } else { Score::Poor },
                                recommendation: None,
                            });
                        }
                    }
                    if let Some(load) = data.get("loadEvent").and_then(|v| v.as_f64()) {
                        if load > 0.0 {
                            metrics.push(MetricResult {
                                name: "Load Event".to_string(),
                                value: MetricValue::Number(load),
                                unit: "ms".to_string(),
                                score: if load < 3000.0 { Score::Good } else if load < 6000.0 { Score::NeedsWork } else { Score::Poor },
                                recommendation: if load > 5000.0 {
                                    Some(format!("Page takes {:.1}s to fully load from {} — optimize critical resources or use a CDN closer to this region",
                                        load / 1000.0, self.region.label))
                                } else { None },
                            });
                        }
                    }
                    if let Some(interactive) = data.get("domInteractive").and_then(|v| v.as_f64()) {
                        if interactive > 0.0 {
                            metrics.push(MetricResult {
                                name: "DOM Interactive".to_string(),
                                value: MetricValue::Number(interactive),
                                unit: "ms".to_string(),
                                score: if interactive < 2500.0 { Score::Good } else if interactive < 5000.0 { Score::NeedsWork } else { Score::Poor },
                                recommendation: None,
                            });
                        }
                    }
                }
            }
        }

        // Collect CWV — now accurate after stability wait
        let perf = page.evaluate(r#"
            (() => {
                const p = window.__geoPerf || {};
                const fcp = (p.paintEntries || []).find(e => e.name === 'first-contentful-paint');
                const tbt = (p.longTasks || []).reduce((sum, t) => sum + Math.max(0, t.duration - 50), 0);
                return JSON.stringify({
                    lcp: p.lcp || 0,
                    fcp: fcp ? fcp.startTime : 0,
                    cls: Math.round((p.cls || 0) * 10000) / 10000,
                    tbt: tbt,
                    longTaskCount: (p.longTasks || []).length,
                });
            })()
        "#).await;

        if let Ok(result) = perf {
            if let Some(json_str) = result.value().and_then(|v| v.as_str()) {
                if let Ok(data) = serde_json::from_str::<serde_json::Value>(json_str) {
                    if let Some(fcp) = data.get("fcp").and_then(|v| v.as_f64()) {
                        if fcp > 0.0 {
                            metrics.push(make_metric("FCP", fcp, "ms"));
                        }
                    }
                    if let Some(lcp) = data.get("lcp").and_then(|v| v.as_f64()) {
                        if lcp > 0.0 {
                            metrics.push(make_metric("LCP", lcp, "ms"));
                        }
                    }
                    if let Some(cls) = data.get("cls").and_then(|v| v.as_f64()) {
                        metrics.push(make_metric("CLS", cls, "score"));
                    }
                    if let Some(tbt) = data.get("tbt").and_then(|v| v.as_f64()) {
                        if tbt > 0.0 {
                            metrics.push(make_metric("TBT", tbt, "ms"));
                        }
                    }
                    if let Some(lt) = data.get("longTaskCount").and_then(|v| v.as_f64()) {
                        metrics.push(make_metric("Long Tasks", lt, "count"));
                    }
                }
            }
        }

        // Total page load metric
        metrics.push(MetricResult {
            name: "Total Page Load".to_string(),
            value: MetricValue::Number(page_load_ms),
            unit: "ms".to_string(),
            score: if page_load_ms < 4000.0 { Score::Good } else if page_load_ms < 8000.0 { Score::NeedsWork } else { Score::Poor },
            recommendation: None,
        });

        browser.close().await?;
        handle.abort();

        let duration_ms = start.elapsed().as_millis();
        Ok(ProbeResult {
            probe_name: format!("Geo: {}", self.region.label),
            category: self.category().to_string(),
            metrics,
            duration_ms,
            error: None,
        })
    }
}
