use crate::probes::Probe;
use crate::screenshots;
use crate::stability;
use crate::throttle;
use crate::warm;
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
            window.__perfData = { lcp: 0, cls: 0, longTasks: 0, fcp: 0, paintEntries: [], tbt: 0, lastLongTaskEnd: 0 };

            // Network call tracker
            window.__netCalls = { fetches: [], xhrs: [], total: 0 };
            const origFetch2 = window.fetch;
            window.fetch = function(...args) {
                const url = typeof args[0] === 'string' ? args[0] : args[0]?.url || '';
                const method = args[1]?.method || 'GET';
                const entry = { url, method, startTime: performance.now(), status: 0, duration: 0 };
                window.__netCalls.fetches.push(entry);
                window.__netCalls.total++;
                return origFetch2.apply(this, args).then(resp => {
                    entry.status = resp.status;
                    entry.duration = Math.round(performance.now() - entry.startTime);
                    return resp;
                }).catch(err => {
                    entry.status = 0;
                    entry.duration = Math.round(performance.now() - entry.startTime);
                    throw err;
                });
            };
            const origXhrOpen2 = XMLHttpRequest.prototype.open;
            const origXhrSend2 = XMLHttpRequest.prototype.send;
            XMLHttpRequest.prototype.open = function(method, url, ...rest) {
                this.__netEntry = { url: String(url), method, startTime: 0, status: 0, duration: 0 };
                return origXhrOpen2.call(this, method, url, ...rest);
            };
            XMLHttpRequest.prototype.send = function(...args) {
                if (this.__netEntry) {
                    this.__netEntry.startTime = performance.now();
                    window.__netCalls.xhrs.push(this.__netEntry);
                    window.__netCalls.total++;
                    const entry = this.__netEntry;
                    this.addEventListener('loadend', () => {
                        entry.status = this.status;
                        entry.duration = Math.round(performance.now() - entry.startTime);
                    }, { once: true });
                }
                return origXhrSend2.apply(this, args);
            };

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
                for (const entry of list.getEntries()) {
                    window.__perfData.longTasks += 1;
                    window.__perfData.tbt = (window.__perfData.tbt || 0) + Math.max(0, entry.duration - 50);
                    window.__perfData.lastLongTaskEnd = Math.max(window.__perfData.lastLongTaskEnd || 0, entry.startTime + entry.duration);
                }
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

        // Warm mode: load the page once to populate browser cache,
        // then navigate away and measure the second (cached) load.
        if warm::is_enabled() {
            warm::notify_warming(self.name());
            page.goto(url).await?;
            // Wait for page to fully stabilize (cache, SW, assets downloaded)
            stability::wait_for_stability(
                &page,
                Duration::from_secs(20),
                1500,
                &format!("{} (warm-up)", self.name()),
                &start,
            ).await;
            // Navigate away to reset performance observers
            page.goto("about:blank").await?;
            tokio::time::sleep(Duration::from_millis(500)).await;
            // Reset performance data for the measured run
            page.evaluate("window.__perfData = { lcp: 0, cls: 0, longTasks: 0, fcp: 0, paintEntries: [], tbt: 0, lastLongTaskEnd: 0 };").await.ok();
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
                    if let Some(tbt) = data.get("tbt").and_then(|v| v.as_f64()) {
                        metrics.push(make_metric("TBT", tbt, "ms"));
                    }
                    // TTI approximation: max(FCP, lastLongTaskEnd)
                    if let Some(last_lt_end) = data.get("lastLongTaskEnd").and_then(|v| v.as_f64()) {
                        let fcp_val = data.get("paintEntries")
                            .and_then(|v| v.as_array())
                            .and_then(|entries| entries.iter().find(|e| e.get("name").and_then(|n| n.as_str()) == Some("first-contentful-paint")))
                            .and_then(|e| e.get("startTime").and_then(|v| v.as_f64()))
                            .unwrap_or(0.0);
                        let tti = if last_lt_end > 0.0 || fcp_val > 0.0 {
                            f64::max(fcp_val, last_lt_end)
                        } else {
                            0.0
                        };
                        if tti > 0.0 {
                            metrics.push(make_metric("TTI", tti, "ms"));
                        }
                    }
                }
            }
        }

        // Speed Index approximation
        let si_result = page.evaluate(r#"
            (() => {
                const nav = performance.getEntriesByType('navigation')[0];
                const paints = performance.getEntriesByType('paint');
                const fcp = paints.find(p => p.name === 'first-contentful-paint')?.startTime || 0;
                const lcp = window.__perfData?.lcp || fcp;
                // Simple Speed Index approximation: weighted average of FCP and LCP
                // Real Speed Index uses video frames, but this is a reasonable proxy
                return Math.round((fcp * 0.4 + lcp * 0.6));
            })()
        "#).await;
        if let Ok(result) = si_result {
            if let Some(si) = result.value().and_then(|v| v.as_f64()) {
                if si > 0.0 { metrics.push(make_metric("Speed Index", si, "ms")); }
            }
        }

        // Chrome performance metrics
        let chrome_metrics = page.execute(GetMetricsParams::default()).await?;
        for metric in &chrome_metrics.result.metrics {
            match metric.name.as_str() {
                "JSHeapUsedSize" => { metrics.push(make_metric("JS Heap Used", metric.value, "bytes")); }
                "JSHeapTotalSize" => { metrics.push(make_metric("JS Heap Total", metric.value, "bytes")); }
                "Nodes" => { metrics.push(make_metric("DOM Size", metric.value, "nodes")); }
                "ScriptDuration" => { metrics.push(make_metric("JS Scripting", metric.value * 1000.0, "ms")); }
                "TaskDuration" => { metrics.push(make_metric("Task Duration", metric.value * 1000.0, "ms")); }
                "LayoutDuration" => { metrics.push(make_metric("Layout Duration", metric.value * 1000.0, "ms")); }
                "RecalcStyleDuration" => { metrics.push(make_metric("Style Recalculation", metric.value * 1000.0, "ms")); }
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

        // Network call counting
        let net_result = page.evaluate(r#"
            (() => {
                const resources = performance.getEntriesByType('resource');
                const nav = performance.getEntriesByType('navigation')[0];
                const nc = window.__netCalls || { fetches: [], xhrs: [], total: 0 };

                // Categorize all resource entries
                let byType = {};
                let byDomain = {};
                let totalSize = 0;
                const pageHost = location.hostname;

                for (const r of resources) {
                    const rType = r.initiatorType || 'other';
                    byType[rType] = (byType[rType] || 0) + 1;
                    totalSize += r.transferSize || 0;
                    try {
                        const host = new URL(r.name).hostname;
                        byDomain[host] = (byDomain[host] || 0) + 1;
                    } catch(e) {}
                }

                // API calls = fetch + xmlhttprequest from resource timing
                const apiCalls = (byType['fetch'] || 0) + (byType['xmlhttprequest'] || 0);

                // Unique domains
                const domains = Object.keys(byDomain);
                const thirdPartyDomains = domains.filter(d => d !== pageHost && !pageHost.endsWith('.' + d) && !d.endsWith('.' + pageHost));

                // Failed API calls (status 0 or 4xx/5xx)
                const failedFetches = nc.fetches.filter(f => f.status === 0 || f.status >= 400).length;
                const failedXhrs = nc.xhrs.filter(x => x.status === 0 || x.status >= 400).length;

                // Top 5 slowest requests (any type)
                const sorted = [...resources].sort((a, b) => b.duration - a.duration);
                const slowestRequests = sorted.slice(0, 5).map(r => ({
                    url: r.name.substring(0, 100),
                    duration: Math.round(r.duration),
                    size: r.transferSize || 0,
                    type: r.initiatorType || 'other',
                }));

                // Slowest API call from intercepted fetch/XHR
                const allApiCalls = [...nc.fetches, ...nc.xhrs].sort((a, b) => b.duration - a.duration);
                const slowest = allApiCalls[0] || null;

                // Redirect detection
                const redirectCount = nav ? nav.redirectCount || 0 : 0;
                const redirectTime = nav ? Math.round(nav.redirectEnd - nav.redirectStart) : 0;
                // Resources that were redirected (responseStart much later than connectEnd)
                const redirectedResources = resources.filter(r => r.redirectEnd > 0 && r.redirectEnd > r.redirectStart).length;

                // CORS detection: status 0 with transferSize 0 usually means CORS blocked
                // Also check for opaque responses (cross-origin no-cors)
                const corsIssues = [];
                for (const f of nc.fetches) {
                    if (f.status === 0 && f.duration > 0) {
                        corsIssues.push({ url: f.url.substring(0, 80), type: 'blocked' });
                    }
                }
                for (const x of nc.xhrs) {
                    if (x.status === 0 && x.duration > 0) {
                        corsIssues.push({ url: x.url.substring(0, 80), type: 'blocked' });
                    }
                }
                // Check resource timing for CORS-restricted entries (transferSize=0 but duration>0 for cross-origin)
                for (const r of resources) {
                    try {
                        const host = new URL(r.name).hostname;
                        if (host !== pageHost && r.transferSize === 0 && r.decodedBodySize === 0 && r.duration > 50) {
                            // Cross-origin resource with no timing info = CORS restricted
                            if (!corsIssues.find(c => r.name.includes(c.url.substring(0, 30)))) {
                                corsIssues.push({ url: r.name.substring(0, 80), type: 'no-timing' });
                            }
                        }
                    } catch(e) {}
                }

                return JSON.stringify({
                    totalRequests: resources.length,
                    totalSize,
                    apiCalls,
                    fetchCount: nc.fetches.length,
                    xhrCount: nc.xhrs.length,
                    byType,
                    domainCount: domains.length,
                    thirdPartyDomainCount: thirdPartyDomains.length,
                    thirdPartyDomains: thirdPartyDomains.slice(0, 10),
                    failedApiCalls: failedFetches + failedXhrs,
                    slowestApi: slowest ? { url: slowest.url.substring(0, 80), duration: slowest.duration, method: slowest.method, status: slowest.status } : null,
                    slowestRequests,
                    redirectCount,
                    redirectTime,
                    redirectedResources,
                    corsIssues: corsIssues.slice(0, 5),
                    corsIssueCount: corsIssues.length,
                });
            })()
        "#).await;
        if let Ok(result) = net_result {
            if let Some(json_str) = result.value().and_then(|v| v.as_str()) {
                if let Ok(data) = serde_json::from_str::<serde_json::Value>(json_str) {
                    if let Some(total) = data.get("totalRequests").and_then(|v| v.as_f64()) {
                        metrics.push(make_metric("Network Requests", total, "count"));
                    }
                    if let Some(api) = data.get("apiCalls").and_then(|v| v.as_f64()) {
                        metrics.push(make_metric("API Calls (fetch/XHR)", api, "count"));
                    }
                    let fetch_count = data.get("fetchCount").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let xhr_count = data.get("xhrCount").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    if fetch_count > 0.0 || xhr_count > 0.0 {
                        metrics.push(MetricResult {
                            name: "API Breakdown".to_string(),
                            value: MetricValue::Text(format!("{} fetch, {} XHR", fetch_count as i64, xhr_count as i64)),
                            unit: String::new(),
                            score: Score::Good,
                            recommendation: None,
                        });
                    }

                    // Resource type breakdown
                    if let Some(by_type) = data.get("byType").and_then(|v| v.as_object()) {
                        let mut type_parts: Vec<String> = by_type.iter()
                            .map(|(k, v)| format!("{}: {}", k, v.as_f64().unwrap_or(0.0) as i64))
                            .collect();
                        type_parts.sort();
                        metrics.push(MetricResult {
                            name: "Request Breakdown".to_string(),
                            value: MetricValue::Text(type_parts.join(", ")),
                            unit: String::new(),
                            score: Score::Good,
                            recommendation: None,
                        });
                    }

                    if let Some(domains) = data.get("domainCount").and_then(|v| v.as_f64()) {
                        metrics.push(make_metric("Unique Domains", domains, "count"));
                    }
                    if let Some(tp) = data.get("thirdPartyDomainCount").and_then(|v| v.as_f64()) {
                        let tp_domains = data.get("thirdPartyDomains")
                            .and_then(|v| v.as_array())
                            .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", "))
                            .unwrap_or_default();
                        let mut m = make_metric("3rd Party Domains", tp, "count");
                        if tp > 5.0 {
                            m.recommendation = Some(format!(
                                "{} third-party domains slow down page load via extra DNS/TLS. Domains: {}",
                                tp as i64, tp_domains
                            ));
                        }
                        metrics.push(m);
                    }

                    let failed = data.get("failedApiCalls").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    if failed > 0.0 {
                        metrics.push(MetricResult {
                            name: "Failed API Calls".to_string(),
                            value: MetricValue::Number(failed),
                            unit: "count".to_string(),
                            score: Score::Poor,
                            recommendation: Some("Fix failing API calls — they waste bandwidth and delay rendering".to_string()),
                        });
                    }

                    if let Some(slowest) = data.get("slowestApi") {
                        if !slowest.is_null() {
                            let s_url = slowest.get("url").and_then(|v| v.as_str()).unwrap_or("?");
                            let s_dur = slowest.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0);
                            let s_method = slowest.get("method").and_then(|v| v.as_str()).unwrap_or("GET");
                            if s_dur > 0.0 {
                                metrics.push(MetricResult {
                                    name: "Slowest API Call".to_string(),
                                    value: MetricValue::Text(format!("{}ms {} {}", s_dur as i64, s_method, s_url)),
                                    unit: String::new(),
                                    score: if s_dur < 500.0 { Score::Good } else if s_dur < 2000.0 { Score::NeedsWork } else { Score::Poor },
                                    recommendation: if s_dur > 2000.0 {
                                        Some("Slowest API call >2s — optimize backend response time or add caching".to_string())
                                    } else { None },
                                });
                            }
                        }
                    }

                    // Top 5 slowest requests
                    if let Some(slow_arr) = data.get("slowestRequests").and_then(|v| v.as_array()) {
                        let slow_lines: Vec<String> = slow_arr.iter().filter_map(|r| {
                            let url = r.get("url").and_then(|v| v.as_str()).unwrap_or("?");
                            let dur = r.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0);
                            let rtype = r.get("type").and_then(|v| v.as_str()).unwrap_or("?");
                            let short_url = if url.len() > 60 { format!("{}...{}", &url[..30], &url[url.len().saturating_sub(20)..]) } else { url.to_string() };
                            if dur > 0.0 { Some(format!("{}ms [{}] {}", dur as i64, rtype, short_url)) } else { None }
                        }).collect();
                        if !slow_lines.is_empty() {
                            metrics.push(MetricResult {
                                name: "Slowest Requests (Top 5)".to_string(),
                                value: MetricValue::Text(slow_lines.join(" | ")),
                                unit: String::new(),
                                score: Score::Good,
                                recommendation: None,
                            });
                        }
                    }

                    // Redirects
                    let redirect_count = data.get("redirectCount").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let redirect_time = data.get("redirectTime").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let redirected_resources = data.get("redirectedResources").and_then(|v| v.as_f64()).unwrap_or(0.0);

                    if redirect_count > 0.0 || redirected_resources > 0.0 {
                        let total_redirects = redirect_count + redirected_resources;
                        metrics.push(MetricResult {
                            name: "Redirects".to_string(),
                            value: MetricValue::Number(total_redirects),
                            unit: "count".to_string(),
                            score: if total_redirects == 0.0 { Score::Good } else if total_redirects <= 2.0 { Score::NeedsWork } else { Score::Poor },
                            recommendation: if total_redirects > 0.0 {
                                Some(format!(
                                    "{} redirect(s) detected ({}ms wasted) — each redirect adds a full round-trip. Update URLs to point directly to final destination",
                                    total_redirects as i64, redirect_time as i64
                                ))
                            } else { None },
                        });
                    }
                    if redirect_time > 0.0 {
                        metrics.push(make_metric("Redirect Time", redirect_time, "ms"));
                    }

                    // CORS issues
                    let cors_count = data.get("corsIssueCount").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    if cors_count > 0.0 {
                        let cors_urls: Vec<String> = data.get("corsIssues")
                            .and_then(|v| v.as_array())
                            .map(|arr| arr.iter().filter_map(|c| {
                                let url = c.get("url").and_then(|v| v.as_str()).unwrap_or("?");
                                let issue_type = c.get("type").and_then(|v| v.as_str()).unwrap_or("?");
                                Some(format!("[{}] {}", issue_type, url))
                            }).collect())
                            .unwrap_or_default();
                        metrics.push(MetricResult {
                            name: "CORS Issues".to_string(),
                            value: MetricValue::Number(cors_count),
                            unit: "count".to_string(),
                            score: Score::Poor,
                            recommendation: Some(format!(
                                "{} cross-origin request(s) blocked or missing timing headers — add Access-Control-Allow-Origin and Timing-Allow-Origin headers. Affected: {}",
                                cors_count as i64,
                                cors_urls.join(", ")
                            )),
                        });
                    }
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
