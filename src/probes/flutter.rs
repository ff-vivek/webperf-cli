use crate::probes::Probe;
use crate::screenshots;
use crate::stability;
use crate::throttle;
use crate::warm;
use crate::types::{MetricResult, MetricValue, ProbeResult, Score};
use crate::utils::metrics::{make_metric, make_metric_with_rec, make_text_metric};
use anyhow::Result;
use async_trait::async_trait;
use chromiumoxide::browser::{Browser, BrowserConfig};
use chromiumoxide::cdp::browser_protocol::network::EmulateNetworkConditionsParams;
use chromiumoxide::cdp::browser_protocol::page::AddScriptToEvaluateOnNewDocumentParams;
use chromiumoxide::cdp::browser_protocol::performance::GetMetricsParams;
use futures::StreamExt;
use std::time::{Duration, Instant};

pub struct FlutterProbe;

impl FlutterProbe {
    pub fn new() -> Self {
        Self
    }
}

/// Flutter signature markers found in initial HTML of Flutter Web apps.
const FLUTTER_SIGNATURES: &[&str] = &[
    "flutter.js",
    "flutter_bootstrap.js",
    "flutter_service_worker.js",
    "_flutter.loader",
    "main.dart.js",
    "main.dart.mjs",
    "canvaskit.js",
    "skwasm.js",
    "flt-glass-pane",
    "flutter-view",
    "flutter_web_canvaskit",
    "engineInitializer",
    "FlutterLoader",
    "flutter-canvaskit",
];

/// Quick detection: fetches the page HTML and checks for Flutter markers.
/// Returns true if the site is a Flutter Web app.
pub async fn detect_flutter(url: &str) -> bool {
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .danger_accept_invalid_certs(true)
        .build()
    {
        Ok(c) => c,
        Err(_) => return false,
    };

    let html = match client.get(url).send().await {
        Ok(resp) => match resp.text().await {
            Ok(t) => t.to_lowercase(),
            Err(_) => return false,
        },
        Err(_) => return false,
    };

    let matched: Vec<&&str> = FLUTTER_SIGNATURES
        .iter()
        .filter(|sig| html.contains(&sig.to_lowercase()))
        .collect();

    // Require at least 2 markers to avoid false positives
    matched.len() >= 2
}

/// JavaScript injected BEFORE navigation to collect Flutter-specific performance data.
/// Handles shadow DOM canvas detection (Flutter 3.x+), CanvasKit/WASM timing,
/// and standard Web Vitals that work with canvas-rendered apps.
const FLUTTER_PERF_INIT: &str = r#"
    window.__flutterPerf = {
        paints: [],
        lcp: null,
        cls: { value: 0, entries: [] },
        longTasks: [],
        canvasDetectedAt: null,
        flutterReady: false,
        canvasLocation: null,
        renderer: null,
    };

    // Paint timing (FCP)
    try {
        new PerformanceObserver((list) => {
            for (const entry of list.getEntries()) {
                window.__flutterPerf.paints.push({
                    name: entry.name,
                    startTime: Math.round(entry.startTime * 100) / 100,
                });
            }
        }).observe({ type: 'paint', buffered: true });
    } catch (e) {}

    // LCP
    try {
        new PerformanceObserver((list) => {
            const entries = list.getEntries();
            const last = entries[entries.length - 1];
            if (last) {
                window.__flutterPerf.lcp = {
                    value: Math.round(last.startTime * 100) / 100,
                    element: last.element?.tagName || 'unknown',
                    size: last.size,
                };
            }
        }).observe({ type: 'largest-contentful-paint', buffered: true });
    } catch (e) {}

    // CLS
    try {
        new PerformanceObserver((list) => {
            for (const entry of list.getEntries()) {
                if (!entry.hadRecentInput) {
                    window.__flutterPerf.cls.value += entry.value;
                    window.__flutterPerf.cls.entries.push({
                        value: Math.round(entry.value * 10000) / 10000,
                        startTime: Math.round(entry.startTime),
                    });
                }
            }
        }).observe({ type: 'layout-shift', buffered: true });
    } catch (e) {}

    // Long Tasks (TBT calculation)
    try {
        new PerformanceObserver((list) => {
            for (const entry of list.getEntries()) {
                window.__flutterPerf.longTasks.push({
                    duration: Math.round(entry.duration),
                    startTime: Math.round(entry.startTime),
                });
            }
        }).observe({ type: 'longtask', buffered: true });
    } catch (e) {}
"#;

/// JavaScript to detect Flutter canvas across shadow DOM boundaries.
/// Returns null until canvas is found and ready.
const FLUTTER_CANVAS_DETECT: &str = r#"
    (() => {
        let canvas = null;

        // Strategy 1: Direct canvas
        canvas = document.querySelector('canvas');

        // Strategy 2: flt-glass-pane shadow DOM
        if (!canvas) {
            const glassPane = document.querySelector('flt-glass-pane');
            if (glassPane?.shadowRoot) {
                canvas = glassPane.shadowRoot.querySelector('canvas');
            }
        }

        // Strategy 3: flutter-view shadow DOM (Flutter 3.19+)
        if (!canvas) {
            const flutterView = document.querySelector('flutter-view');
            if (flutterView?.shadowRoot) {
                canvas = flutterView.shadowRoot.querySelector('canvas');
            }
        }

        // Strategy 4: Deep shadow root search
        if (!canvas) {
            for (const el of document.querySelectorAll('*')) {
                if (el.shadowRoot) {
                    canvas = el.shadowRoot.querySelector('canvas');
                    if (canvas) break;
                }
            }
        }

        if (canvas && canvas.width > 0 && canvas.height > 0) {
            window.__flutterPerf.canvasDetectedAt = performance.now();
            window.__flutterPerf.flutterReady = true;
            window.__flutterPerf.canvasLocation = canvas.parentElement?.tagName || 'unknown';
            return true;
        }
        return false;
    })()
"#;

/// JavaScript to collect all Flutter performance data after the app has loaded.
const FLUTTER_COLLECT: &str = r#"
    (() => {
        const nav = performance.getEntriesByType('navigation')[0];
        const resources = performance.getEntriesByType('resource');

        // Categorize resources
        let scriptSize = 0, scriptCount = 0;
        let wasmSize = 0, wasmDuration = 0, wasmName = '';
        let fontSize = 0, fontCount = 0;
        let canvaskitJsDuration = 0;
        let totalTransfer = 0;
        let mainDartSize = 0, mainDartDuration = 0;
        let largestFont = { name: '', size: 0 };

        // New check variables
        let deferredChunks = 0;
        let materialIconsSize = 0;
        let materialIconsFound = false;
        let mainDartCached = false;
        let wasmCached = false;
        let canvaskitSource = 'unknown';
        let compileTarget = 'dart2js';
        const hashPattern = /[.-][a-f0-9]{8,}\.(js|wasm|mjs)/;
        let hasHashedFilenames = false;

        for (const r of resources) {
            totalTransfer += r.transferSize || 0;
            const name = r.name.split('/').pop() || r.name;

            // Deferred loading detection
            if (r.name.includes('.part.js')) deferredChunks++;

            // Material Icons detection
            if (r.name.toLowerCase().includes('materialicons') || r.name.toLowerCase().includes('material-icons')) {
                materialIconsSize = r.transferSize || r.decodedBodySize || 0;
                materialIconsFound = true;
            }

            // Cache detection
            if ((r.name.includes('main.dart.js') || r.name.includes('main.dart.mjs')) && r.transferSize === 0) mainDartCached = true;
            if (r.name.includes('.wasm') && r.transferSize === 0) wasmCached = true;

            // Hash-based filenames
            if (hashPattern.test(r.name)) hasHashedFilenames = true;

            // CanvasKit CDN vs self-hosted
            if (r.name.includes('canvaskit') && r.name.includes('.wasm')) {
                if (r.name.includes('gstatic.com') || r.name.includes('unpkg.com') || r.name.includes('cdn')) {
                    canvaskitSource = 'cdn';
                } else {
                    canvaskitSource = 'self-hosted';
                }
            }

            // Compile target detection
            if (r.name.includes('main.dart.mjs') || r.name.includes('.wasm')) {
                if (r.name.includes('main.dart.mjs')) compileTarget = 'dart2wasm';
            }

            if (r.name.includes('.wasm')) {
                wasmSize = r.decodedBodySize || r.transferSize || 0;
                wasmDuration = Math.round(r.duration);
                wasmName = name;
            } else if (r.name.includes('main.dart.js') || r.name.includes('main.dart.mjs')) {
                mainDartSize = r.transferSize || 0;
                mainDartDuration = Math.round(r.duration);
                scriptSize += r.transferSize || 0;
                scriptCount++;
            } else if (r.name.includes('canvaskit.js') || r.name.includes('skwasm.js')) {
                canvaskitJsDuration = Math.round(r.duration);
                scriptSize += r.transferSize || 0;
                scriptCount++;
            } else if (r.name.includes('.js') || r.initiatorType === 'script') {
                scriptSize += r.transferSize || 0;
                scriptCount++;
            } else if (r.name.match(/\.(woff2?|ttf|otf)/)) {
                const fSize = r.transferSize || 0;
                fontSize += fSize;
                fontCount++;
                if (fSize > largestFont.size) {
                    largestFont = { name: name.substring(0, 40), size: fSize };
                }
            }
        }

        // Pre-Flutter loading experience check
        const preFlutterElements = document.querySelectorAll('body > *:not(script):not(flutter-view):not(flt-glass-pane)');
        let hasLoadingIndicator = false;
        let hasSplashScreen = false;
        for (const el of preFlutterElements) {
            const html = el.innerHTML?.toLowerCase() || '';
            const tag = el.tagName?.toLowerCase() || '';
            if (html.includes('loading') || html.includes('spinner') || html.includes('loader') || tag === 'progress') hasLoadingIndicator = true;
            if (el.querySelector('img') || el.querySelector('svg') || html.includes('splash')) hasSplashScreen = true;
        }
        const hasNoscript = !!document.querySelector('noscript');

        // Resource preloading check
        const preloadLinks = Array.from(document.querySelectorAll('link[rel="preload"]'));
        const preloadHrefs = preloadLinks.map(l => l.href);
        const hasMainDartPreload = preloadHrefs.some(h => h.includes('main.dart'));
        const hasWasmPreload = preloadHrefs.some(h => h.includes('.wasm'));
        const hasCanvaskitPreload = preloadHrefs.some(h => h.includes('canvaskit'));
        const preloadCount = preloadLinks.length;

        // Flutter semantics / accessibility check
        const hasSemanticsHost = !!document.querySelector('flt-semantics-host');
        let semanticsNodeCount = 0;
        if (hasSemanticsHost) {
            const host = document.querySelector('flt-semantics-host');
            semanticsNodeCount = host.querySelectorAll('*').length;
        }
        if (!hasSemanticsHost) {
            for (const el of document.querySelectorAll('flutter-view, flt-glass-pane')) {
                if (el.shadowRoot) {
                    const sh = el.shadowRoot.querySelector('flt-semantics-host');
                    if (sh) {
                        semanticsNodeCount = sh.querySelectorAll('*').length;
                    }
                }
            }
        }
        const semanticsEnabled = hasSemanticsHost || semanticsNodeCount > 0;

        // URL strategy check
        const currentUrl = window.location.href;
        const hasHashRouting = currentUrl.includes('#/') || currentUrl.includes('#!');
        const baseHref = document.querySelector('base')?.href || '';

        // SEO content check
        const metaDesc = document.querySelector('meta[name="description"]')?.content || '';
        const metaOG = document.querySelector('meta[property="og:title"]')?.content || '';
        const noscriptText = document.querySelector('noscript')?.textContent || '';
        const titleText = document.title || '';
        const hasSeoContent = (metaDesc.length > 10) || (metaOG.length > 0) || (noscriptText.length > 20);
        const hasNoscriptFallback = noscriptText.length > 20;

        // Detect renderer type
        let renderer = 'unknown';
        if (wasmName.includes('canvaskit')) renderer = 'canvaskit';
        else if (wasmName.includes('skwasm')) renderer = 'skwasm';
        else if (document.querySelector('flt-semantics-host')) renderer = 'html';
        else if (wasmSize > 0) renderer = 'wasm';

        // Navigation timing
        const navTiming = nav ? {
            ttfb: Math.round(nav.responseStart - nav.requestStart),
            domInteractive: Math.round(nav.domInteractive),
            domComplete: Math.round(nav.domComplete),
            loadEvent: Math.round(nav.loadEventEnd),
            docTransferSize: nav.transferSize || 0,
        } : null;

        // FCP
        const fcp = window.__flutterPerf.paints.find(p => p.name === 'first-contentful-paint');

        // TBT = sum of (longTask.duration - 50ms) for each long task
        const tbt = window.__flutterPerf.longTasks.reduce(
            (sum, t) => sum + Math.max(0, t.duration - 50), 0
        );

        // Service worker
        const hasSW = !!navigator.serviceWorker?.controller;

        return JSON.stringify({
            // Web Vitals
            ttfb: navTiming?.ttfb ?? null,
            fcp: fcp?.startTime ?? null,
            lcp: window.__flutterPerf.lcp,
            cls: Math.round(window.__flutterPerf.cls.value * 10000) / 10000,
            tbt: tbt,
            longTaskCount: window.__flutterPerf.longTasks.length,

            // Flutter-specific
            canvasDetectedAt: window.__flutterPerf.canvasDetectedAt
                ? Math.round(window.__flutterPerf.canvasDetectedAt) : null,
            flutterReady: window.__flutterPerf.flutterReady,
            canvasLocation: window.__flutterPerf.canvasLocation,
            renderer: renderer,

            // Resource breakdown
            mainDartSize: mainDartSize,
            mainDartDuration: mainDartDuration,
            wasmSize: wasmSize,
            wasmDuration: wasmDuration,
            canvaskitJsDuration: canvaskitJsDuration,
            scriptSize: scriptSize,
            scriptCount: scriptCount,
            fontSize: fontSize,
            fontCount: fontCount,
            largestFontName: largestFont.name,
            largestFontSize: largestFont.size,
            totalTransfer: totalTransfer,
            resourceCount: resources.length,

            // Navigation
            navTiming: navTiming,

            // Infrastructure
            hasSW: hasSW,

            // New checks
            deferredChunks: deferredChunks,
            hasLoadingIndicator: hasLoadingIndicator,
            hasSplashScreen: hasSplashScreen,
            hasNoscript: hasNoscript,
            preFlutterElementCount: preFlutterElements.length,
            hasMainDartPreload: hasMainDartPreload,
            hasWasmPreload: hasWasmPreload,
            hasCanvaskitPreload: hasCanvaskitPreload,
            preloadCount: preloadCount,
            materialIconsFound: materialIconsFound,
            materialIconsSize: materialIconsSize,
            semanticsEnabled: semanticsEnabled,
            semanticsNodeCount: semanticsNodeCount,
            mainDartCached: mainDartCached,
            wasmCached: wasmCached,
            hasHashedFilenames: hasHashedFilenames,
            compileTarget: compileTarget,
            hasHashRouting: hasHashRouting,
            baseHref: baseHref,
            hasSeoContent: hasSeoContent,
            hasNoscriptFallback: hasNoscriptFallback,
            titleText: titleText,
            canvaskitSource: canvaskitSource,
        });
    })()
"#;

#[async_trait]
impl Probe for FlutterProbe {
    fn name(&self) -> &str {
        "Flutter Web"
    }
    fn category(&self) -> &str {
        "Flutter Web Performance"
    }
    fn timeout_secs(&self) -> u64 {
        60
    }

    async fn run(&self, url: &str) -> Result<ProbeResult> {
        let start = Instant::now();
        let mut metrics: Vec<MetricResult> = Vec::new();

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
        )
        .await?;

        let handle = tokio::spawn(async move {
            while let Some(_event) = handler.next().await {}
        });

        let page = browser.new_page("about:blank").await?;
        page.execute(GetMetricsParams::default()).await?;

        // Inject stability tracker + Flutter performance observers that persist across navigation
        page.execute(AddScriptToEvaluateOnNewDocumentParams::new(
            format!("{}\n{}", stability::STABILITY_TRACKER, FLUTTER_PERF_INIT),
        ))
        .await?;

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

        // Warm mode: load the page once to populate browser + SW cache
        if warm::is_enabled() {
            warm::notify_warming(self.name());
            page.goto(url).await?;
            stability::wait_for_stability(
                &page,
                Duration::from_secs(20),
                1500,
                &format!("{} (warm-up)", self.name()),
                &start,
            ).await;
            page.goto("about:blank").await?;
            tokio::time::sleep(Duration::from_millis(500)).await;
        }

        // Navigate
        page.goto(url).await?;

        // Wait for Flutter canvas with polling (max 30s)
        let canvas_start = Instant::now();
        let mut canvas_detected = false;
        for _ in 0..300 {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            let result = page.evaluate(FLUTTER_CANVAS_DETECT).await;
            if let Ok(res) = result {
                if res.value().and_then(|v| v.as_bool()) == Some(true) {
                    canvas_detected = true;
                    break;
                }
            }
        }

        let canvas_render_ms = if canvas_detected {
            // Screenshot at canvas detection
            if let Some(s) = screenshots::capture(&page, "canvas-detected", self.name(), &start).await {
                // Will be merged with stability screenshots below
                let _ = s; // captured inline; stability will capture the filmstrip
            }
            canvas_start.elapsed().as_millis() as f64
        } else {
            -1.0
        };

        // Smart wait: detect when Flutter app is actually stable
        // Flutter apps often load data after first frame, so we wait for
        // network quiet + no DOM mutations + no long tasks for 2s
        let stab = stability::wait_for_stability(
            &page,
            Duration::from_secs(25), // Flutter apps can be slow — allow up to 25s
            2000,                     // 2s quiet window (Flutter has ongoing animation frames)
            self.name(),
            &start,
        ).await;

        // Generate filmstrip if screenshots were captured
        if !stab.screenshots.is_empty() {
            screenshots::generate_filmstrip(&stab.screenshots, url);
        }

        // Collect all Flutter performance data — now with accurate post-stability vitals
        let perf_data = page.evaluate(FLUTTER_COLLECT).await;

        if let Ok(result) = perf_data {
            if let Some(json_str) = result.value().and_then(|v| v.as_str()) {
                if let Ok(data) = serde_json::from_str::<serde_json::Value>(json_str) {
                    // ── Web Vitals ──
                    if let Some(ttfb) = data.get("ttfb").and_then(|v| v.as_f64()) {
                        metrics.push(make_metric("TTFB", ttfb, "ms"));
                    }

                    if let Some(fcp) = data.get("fcp").and_then(|v| v.as_f64()) {
                        metrics.push(make_metric("FCP", fcp, "ms"));
                    }

                    if let Some(lcp_obj) = data.get("lcp") {
                        if let Some(lcp_val) = lcp_obj.get("value").and_then(|v| v.as_f64()) {
                            if lcp_val > 0.0 {
                                let elem = lcp_obj
                                    .get("element")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("unknown");
                                let mut m = make_metric("LCP", lcp_val, "ms");
                                if elem.eq_ignore_ascii_case("canvas") {
                                    m.recommendation = Some(
                                        "LCP reports <canvas> element — not meaningful for Flutter; use Canvas Render Time instead".to_string()
                                    );
                                }
                                metrics.push(m);
                            }
                        }
                    }

                    if let Some(cls) = data.get("cls").and_then(|v| v.as_f64()) {
                        metrics.push(make_metric("CLS", cls, "score"));
                    }

                    if let Some(tbt) = data.get("tbt").and_then(|v| v.as_f64()) {
                        metrics.push(make_metric("TBT", tbt, "ms"));
                    }

                    if let Some(lt) = data.get("longTaskCount").and_then(|v| v.as_f64()) {
                        metrics.push(make_metric("Long Tasks", lt, "count"));
                    }

                    // ── Stability ──
                    metrics.push(make_metric("Stabilization Time", stab.wait_ms as f64, "ms"));
                    if !stab.stabilized {
                        metrics.push(MetricResult {
                            name: "App Stabilized".to_string(),
                            value: MetricValue::Bool(false),
                            unit: String::new(),
                            score: Score::NeedsWork,
                            recommendation: Some(format!(
                                "App did not fully stabilize within {}s — {} pending fetches, {} DOM mutations. Vitals may reflect incomplete loading state",
                                stab.wait_ms / 1000,
                                stab.pending_fetches,
                                stab.dom_mutations,
                            )),
                        });
                    }

                    // ── Flutter-Specific ──
                    if canvas_detected {
                        metrics.push(make_metric("Canvas Render Time", canvas_render_ms, "ms"));
                    } else {
                        metrics.push(MetricResult {
                            name: "Canvas Render Time".to_string(),
                            value: MetricValue::Text("Not detected".to_string()),
                            unit: String::new(),
                            score: Score::Poor,
                            recommendation: Some(
                                "Flutter canvas was not detected within 30s — app may have failed to load"
                                    .to_string(),
                            ),
                        });
                    }

                    if let Some(canvas_at) = data.get("canvasDetectedAt").and_then(|v| v.as_f64())
                    {
                        metrics.push(make_metric(
                            "Flutter First Frame",
                            canvas_at,
                            "ms",
                        ));
                    }

                    let renderer = data
                        .get("renderer")
                        .and_then(|v| v.as_str())
                        .unwrap_or("unknown");
                    metrics.push(make_text_metric(
                        "Renderer",
                        renderer,
                        Score::Good,
                        match renderer {
                            "canvaskit" => Some("CanvasKit renderer — good fidelity, larger download (~1.5MB WASM)"),
                            "skwasm" => Some("Skwasm renderer — newest, WebAssembly-based, best performance"),
                            "html" => Some("HTML renderer — smaller download, but lower fidelity; good for SEO and Web Vitals"),
                            _ => None,
                        },
                    ));

                    let canvas_loc = data
                        .get("canvasLocation")
                        .and_then(|v| v.as_str())
                        .unwrap_or("unknown");
                    metrics.push(make_text_metric(
                        "Canvas Host",
                        canvas_loc,
                        Score::Good,
                        None,
                    ));

                    // ── Resource Breakdown ──
                    if let Some(main_dart) = data.get("mainDartSize").and_then(|v| v.as_f64()) {
                        if main_dart > 0.0 {
                            let mut m = make_metric("Flutter App Bundle", main_dart, "bytes");
                            if main_dart > 500_000.0 {
                                m.recommendation = Some(
                                    "App bundle >500KB — consider deferred imports, tree-shaking, and removing unused packages"
                                        .to_string(),
                                );
                            }
                            metrics.push(m);

                            if let Some(dur) =
                                data.get("mainDartDuration").and_then(|v| v.as_f64())
                            {
                                metrics.push(make_metric("App Bundle Load Time", dur, "ms"));
                            }
                        }
                    }

                    if let Some(wasm) = data.get("wasmSize").and_then(|v| v.as_f64()) {
                        if wasm > 0.0 {
                            metrics.push(make_metric_with_rec(
                                "CanvasKit WASM",
                                wasm,
                                "bytes",
                                "CanvasKit WASM is the rendering engine — size is fixed; ensure CDN caching is enabled",
                            ));

                            if let Some(dur) =
                                data.get("wasmDuration").and_then(|v| v.as_f64())
                            {
                                metrics.push(make_metric("WASM Load Time", dur, "ms"));
                            }
                        }
                    }

                    if let Some(ck_js) =
                        data.get("canvaskitJsDuration").and_then(|v| v.as_f64())
                    {
                        if ck_js > 0.0 {
                            metrics.push(make_metric("CanvasKit JS Init", ck_js, "ms"));
                        }
                    }

                    if let Some(font_size) = data.get("fontSize").and_then(|v| v.as_f64()) {
                        if font_size > 0.0 {
                            let font_count =
                                data.get("fontCount").and_then(|v| v.as_f64()).unwrap_or(0.0);
                            let mut m =
                                make_metric("Font Payload", font_size, "bytes");
                            if font_size > 500_000.0 {
                                m.recommendation = Some(format!(
                                    "{} fonts totaling {:.0}KB — subset fonts, remove unused icon packs (FontAwesome, Material, Cupertino)",
                                    font_count as i64,
                                    font_size / 1024.0,
                                ));
                            }
                            metrics.push(m);
                            metrics.push(make_metric("Font Files", font_count, "count"));
                        }
                    }

                    if let Some(total) = data.get("totalTransfer").and_then(|v| v.as_f64()) {
                        metrics.push(make_metric("Total Transfer", total, "bytes"));
                    }

                    if let Some(count) = data.get("resourceCount").and_then(|v| v.as_f64()) {
                        metrics.push(make_metric("Resource Count", count, "count"));
                    }

                    // ── Navigation Timing ──
                    if let Some(nav) = data.get("navTiming") {
                        if let Some(dom_complete) =
                            nav.get("domComplete").and_then(|v| v.as_f64())
                        {
                            metrics.push(make_metric("DOM Complete", dom_complete, "ms"));
                        }
                        if let Some(load_event) =
                            nav.get("loadEvent").and_then(|v| v.as_f64())
                        {
                            metrics.push(make_metric("Load Event", load_event, "ms"));
                        }
                    }

                    // ── Infrastructure ──
                    let has_sw = data.get("hasSW").and_then(|v| v.as_bool()).unwrap_or(false);
                    metrics.push(MetricResult {
                        name: "Service Worker".to_string(),
                        value: MetricValue::Bool(has_sw),
                        unit: String::new(),
                        score: if has_sw { Score::Good } else { Score::NeedsWork },
                        recommendation: if !has_sw {
                            Some("Enable Flutter service worker for offline support and faster repeat visits".to_string())
                        } else {
                            None
                        },
                    });

                    // ── 1. Deferred Loading / Code Splitting ──
                    if let Some(deferred) = data.get("deferredChunks").and_then(|v| v.as_f64()) {
                        let main_dart = data.get("mainDartSize").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        metrics.push(MetricResult {
                            name: "Deferred Loading".to_string(),
                            value: MetricValue::Bool(deferred > 0.0),
                            unit: String::new(),
                            score: if deferred > 0.0 { Score::Good } else if main_dart > 500_000.0 { Score::Poor } else { Score::NeedsWork },
                            recommendation: if deferred == 0.0 && main_dart > 500_000.0 {
                                Some(format!(
                                    "No deferred imports detected with {:.0}KB app bundle — use `deferred as` imports to split routes into separate chunks loaded on demand",
                                    main_dart / 1024.0
                                ))
                            } else if deferred > 0.0 {
                                Some(format!("{} deferred chunks detected — good code splitting", deferred as i64))
                            } else { None },
                        });
                    }

                    // ── 2. Pre-Flutter Loading Experience ──
                    let has_loading = data.get("hasLoadingIndicator").and_then(|v| v.as_bool()).unwrap_or(false);
                    let has_splash = data.get("hasSplashScreen").and_then(|v| v.as_bool()).unwrap_or(false);
                    let pre_flutter_count = data.get("preFlutterElementCount").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let has_loading_experience = has_loading || has_splash || pre_flutter_count > 0.0;

                    metrics.push(MetricResult {
                        name: "Pre-Flutter Loading Experience".to_string(),
                        value: MetricValue::Bool(has_loading_experience),
                        unit: String::new(),
                        score: if has_loading_experience { Score::Good } else { Score::Poor },
                        recommendation: if !has_loading_experience {
                            Some("No loading indicator before Flutter bootstraps — users see a blank white screen for 2-5s while CanvasKit + Dart JS downloads. Add a CSS spinner or splash image in index.html".to_string())
                        } else { None },
                    });

                    // ── 3. Critical Resource Preloading ──
                    let has_main_preload = data.get("hasMainDartPreload").and_then(|v| v.as_bool()).unwrap_or(false);
                    let has_wasm_preload = data.get("hasWasmPreload").and_then(|v| v.as_bool()).unwrap_or(false);
                    let _preload_count = data.get("preloadCount").and_then(|v| v.as_f64()).unwrap_or(0.0);

                    let mut missing = Vec::new();
                    if !has_main_preload { missing.push("main.dart.js"); }
                    if !has_wasm_preload { missing.push("canvaskit.wasm"); }

                    metrics.push(MetricResult {
                        name: "Critical Resource Preloading".to_string(),
                        value: MetricValue::Bool(missing.is_empty()),
                        unit: String::new(),
                        score: if missing.is_empty() { Score::Good } else { Score::NeedsWork },
                        recommendation: if !missing.is_empty() {
                            Some(format!(
                                "Missing <link rel=\"preload\"> for: {} — add preload hints in index.html to start downloading critical Flutter assets earlier",
                                missing.join(", ")
                            ))
                        } else { None },
                    });

                    // ── 4. Icon Tree-Shaking ──
                    let mat_icons_found = data.get("materialIconsFound").and_then(|v| v.as_bool()).unwrap_or(false);
                    let mat_icons_size = data.get("materialIconsSize").and_then(|v| v.as_f64()).unwrap_or(0.0);

                    if mat_icons_found {
                        let tree_shaken = mat_icons_size < 100_000.0;
                        metrics.push(MetricResult {
                            name: "Icon Tree-Shaking".to_string(),
                            value: MetricValue::Text(if tree_shaken { format!("Tree-shaken ({:.0}KB)", mat_icons_size / 1024.0) } else { format!("Not tree-shaken ({:.0}KB)", mat_icons_size / 1024.0) }),
                            unit: String::new(),
                            score: if tree_shaken { Score::Good } else { Score::Poor },
                            recommendation: if !tree_shaken {
                                Some(format!(
                                    "Material Icons font is {:.0}KB (likely unshaken) — build with `flutter build web --tree-shake-icons` to include only used icons, reducing to <50KB",
                                    mat_icons_size / 1024.0
                                ))
                            } else { None },
                        });
                    }

                    // ── 5. Flutter Semantics / Accessibility ──
                    let semantics_enabled = data.get("semanticsEnabled").and_then(|v| v.as_bool()).unwrap_or(false);
                    let semantics_count = data.get("semanticsNodeCount").and_then(|v| v.as_f64()).unwrap_or(0.0);

                    metrics.push(MetricResult {
                        name: "Flutter Semantics".to_string(),
                        value: MetricValue::Bool(semantics_enabled),
                        unit: String::new(),
                        score: if semantics_enabled { Score::Good } else { Score::Poor },
                        recommendation: if !semantics_enabled {
                            Some("Flutter accessibility semantics not detected — screen readers cannot interact with the app. Enable with `SemanticsBinding.instance.ensureSemantics()` or user interaction. Consider setting `RendererBinding.instance.setSemanticsEnabled(true)` at startup".to_string())
                        } else {
                            Some(format!("{} semantics nodes active", semantics_count as i64))
                        },
                    });

                    // ── 6. Asset Cache Strategy ──
                    let has_hashed = data.get("hasHashedFilenames").and_then(|v| v.as_bool()).unwrap_or(false);
                    let _main_cached = data.get("mainDartCached").and_then(|v| v.as_bool()).unwrap_or(false);
                    let _wasm_cached = data.get("wasmCached").and_then(|v| v.as_bool()).unwrap_or(false);

                    metrics.push(MetricResult {
                        name: "Asset Cache Strategy".to_string(),
                        value: MetricValue::Text(if has_hashed { "Hash-based filenames".to_string() } else { "No content hashing".to_string() }),
                        unit: String::new(),
                        score: if has_hashed { Score::Good } else { Score::NeedsWork },
                        recommendation: if !has_hashed {
                            Some("Flutter assets don't use content-hashed filenames — enable with `--base-href` and ensure your hosting sets Cache-Control: immutable, max-age=31536000 for hashed assets".to_string())
                        } else { None },
                    });

                    // ── 7. Compile Target Detection ──
                    let compile_target = data.get("compileTarget").and_then(|v| v.as_str()).unwrap_or("unknown");
                    metrics.push(make_text_metric(
                        "Compile Target",
                        compile_target,
                        Score::Good,
                        match compile_target {
                            "dart2wasm" => Some("Using dart2wasm — smaller output, faster execution, requires WASM support in browser"),
                            "dart2js" => Some("Using dart2js — wider browser compatibility, larger output; consider dart2wasm for modern browsers"),
                            _ => None,
                        },
                    ));

                    // ── 8. URL Strategy ──
                    let hash_routing = data.get("hasHashRouting").and_then(|v| v.as_bool()).unwrap_or(false);
                    let _base_href = data.get("baseHref").and_then(|v| v.as_str()).unwrap_or("");

                    metrics.push(MetricResult {
                        name: "URL Strategy".to_string(),
                        value: MetricValue::Text(if hash_routing { "Hash (#/)".to_string() } else { "Path-based".to_string() }),
                        unit: String::new(),
                        score: if hash_routing { Score::NeedsWork } else { Score::Good },
                        recommendation: if hash_routing {
                            Some("Using hash-based URL strategy (#/) — hurts SEO and deep linking. Switch to `usePathUrlStrategy()` with proper server-side routing configuration".to_string())
                        } else { None },
                    });

                    // ── 9. SEO Readiness ──
                    let has_seo = data.get("hasSeoContent").and_then(|v| v.as_bool()).unwrap_or(false);
                    let has_noscript_fallback = data.get("hasNoscriptFallback").and_then(|v| v.as_bool()).unwrap_or(false);

                    metrics.push(MetricResult {
                        name: "SEO Readiness".to_string(),
                        value: MetricValue::Bool(has_seo),
                        unit: String::new(),
                        score: if has_seo { Score::Good } else { Score::Poor },
                        recommendation: if !has_seo {
                            Some("No SEO metadata detected — Flutter canvas apps are invisible to search engines. Add meta description, Open Graph tags, and <noscript> fallback content in index.html".to_string())
                        } else { None },
                    });

                    if !has_noscript_fallback {
                        metrics.push(MetricResult {
                            name: "Noscript Fallback".to_string(),
                            value: MetricValue::Bool(false),
                            unit: String::new(),
                            score: Score::NeedsWork,
                            recommendation: Some("No <noscript> fallback — add meaningful content for users/bots with JavaScript disabled".to_string()),
                        });
                    }

                    // ── 10. CanvasKit Source ──
                    let ck_source = data.get("canvaskitSource").and_then(|v| v.as_str()).unwrap_or("unknown");
                    if ck_source != "unknown" {
                        metrics.push(make_text_metric(
                            "CanvasKit Source",
                            ck_source,
                            Score::Good,
                            match ck_source {
                                "cdn" => Some("CanvasKit loaded from CDN — benefits from cross-site caching, may already be in user's browser cache"),
                                "self-hosted" => Some("CanvasKit self-hosted — full control over caching and availability; ensure proper Cache-Control headers"),
                                _ => None,
                            },
                        ));
                    }
                }
            }
        }

        // CDP metrics for heap/DOM
        let chrome_metrics = page.execute(GetMetricsParams::default()).await?;
        for metric in &chrome_metrics.result.metrics {
            match metric.name.as_str() {
                "JSHeapUsedSize" => {
                    let mut m = make_metric("JS Heap Used", metric.value, "bytes");
                    if metric.value > 50_000_000.0 {
                        m.recommendation = Some(
                            "JS heap >50MB — investigate memory leaks in Dart code or large asset caching"
                                .to_string(),
                        );
                    }
                    metrics.push(m);
                }
                "JSHeapTotalSize" => {
                    metrics.push(make_metric("JS Heap Total", metric.value, "bytes"));
                }
                "Nodes" => {
                    let mut m = make_metric("DOM Size", metric.value, "nodes");
                    // Flutter canvas apps should have very few DOM nodes
                    if metric.value < 200.0 {
                        m.recommendation =
                            Some("Low DOM node count confirms canvas-based rendering".to_string());
                        m.score = Score::Good;
                    }
                    metrics.push(m);
                }
                "JSEventListeners" => {
                    metrics.push(make_metric("Event Listeners", metric.value, "count"));
                }
                _ => {}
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
