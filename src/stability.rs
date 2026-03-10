//! Smart stability detection for slow-loading apps (SPA, Flutter, heavy JS).
//!
//! Instead of fixed `sleep(5s)`, we inject a JS tracker that monitors:
//!   - pending network requests (fetch/XHR)
//!   - DOM mutations
//!   - long tasks
//!   - animation frames
//!
//! The page is considered "stable" when none of these fire for a quiet window.

use crate::screenshots::{self, CapturedScreenshot};
use chromiumoxide::page::Page;
use std::time::{Duration, Instant};

/// JavaScript injected to track page activity.
/// Must be injected BEFORE navigation (via addScriptToEvaluateOnNewDocument)
/// or immediately after navigation completes.
pub const STABILITY_TRACKER: &str = r#"
(() => {
    if (window.__stabilityTracker) return; // already injected
    window.__stabilityTracker = {
        lastActivityAt: Date.now(),
        pendingFetches: 0,
        domMutations: 0,
        longTasksSinceNav: 0,
        settled: false,
    };
    const t = window.__stabilityTracker;

    // Track fetch/XHR network activity
    const origFetch = window.fetch;
    window.fetch = function(...args) {
        t.pendingFetches++;
        t.lastActivityAt = Date.now();
        return origFetch.apply(this, args).finally(() => {
            t.pendingFetches = Math.max(0, t.pendingFetches - 1);
            t.lastActivityAt = Date.now();
        });
    };
    const origXhrOpen = XMLHttpRequest.prototype.open;
    const origXhrSend = XMLHttpRequest.prototype.send;
    XMLHttpRequest.prototype.open = function(...args) {
        this.__tracked = true;
        return origXhrOpen.apply(this, args);
    };
    XMLHttpRequest.prototype.send = function(...args) {
        if (this.__tracked) {
            t.pendingFetches++;
            t.lastActivityAt = Date.now();
            this.addEventListener('loadend', () => {
                t.pendingFetches = Math.max(0, t.pendingFetches - 1);
                t.lastActivityAt = Date.now();
            }, { once: true });
        }
        return origXhrSend.apply(this, args);
    };

    // Track DOM mutations
    try {
        const mo = new MutationObserver((mutations) => {
            t.domMutations += mutations.length;
            t.lastActivityAt = Date.now();
        });
        // Observe once body exists
        const startObserving = () => {
            if (document.body) {
                mo.observe(document.body, {
                    childList: true,
                    subtree: true,
                    attributes: true,
                    characterData: true,
                });
            } else {
                requestAnimationFrame(startObserving);
            }
        };
        startObserving();
    } catch(e) {}

    // Track long tasks
    try {
        new PerformanceObserver((list) => {
            t.longTasksSinceNav += list.getEntries().length;
            t.lastActivityAt = Date.now();
        }).observe({ type: 'longtask', buffered: true });
    } catch(e) {}

    // Track resource loading via PerformanceObserver
    try {
        new PerformanceObserver(() => {
            t.lastActivityAt = Date.now();
        }).observe({ type: 'resource', buffered: false });
    } catch(e) {}
})()
"#;

/// JavaScript to check current stability status.
/// Returns JSON: { stable, quietMs, pendingFetches, domMutations, longTasks }
const STABILITY_CHECK: &str = r#"
(() => {
    const t = window.__stabilityTracker;
    if (!t) return JSON.stringify({ stable: false, quietMs: 0, pendingFetches: 0, domMutations: 0, longTasks: 0 });
    const now = Date.now();
    const quietMs = now - t.lastActivityAt;
    const stable = t.pendingFetches === 0 && quietMs >= 1500;
    return JSON.stringify({
        stable,
        quietMs,
        pendingFetches: t.pendingFetches,
        domMutations: t.domMutations,
        longTasks: t.longTasksSinceNav,
    });
})()
"#;

/// Result of waiting for stability
#[derive(Debug)]
pub struct StabilityResult {
    /// Whether the page reached a stable state
    pub stabilized: bool,
    /// How long we waited for stability (ms)
    pub wait_ms: u64,
    /// How long the page was quiet when we declared stable (ms)
    pub quiet_ms: u64,
    /// Number of pending network requests when we gave up or declared stable
    pub pending_fetches: u64,
    /// Total DOM mutations observed
    pub dom_mutations: u64,
    /// Total long tasks observed
    pub long_tasks: u64,
    /// Screenshots captured during stability wait (filmstrip)
    pub screenshots: Vec<CapturedScreenshot>,
}

/// Wait for page stability with intelligent detection.
///
/// - `page`: the chromiumoxide Page to monitor
/// - `max_wait`: maximum time to wait before giving up
/// - `quiet_threshold_ms`: how long activity must be silent to declare stability (default: 1500ms)
/// - `probe_name`: used for screenshot filenames
/// - `probe_start`: the Instant when the probe began (for elapsed time in screenshots)
///
/// Call this AFTER navigation. The stability tracker JS must have been injected
/// before or immediately after navigation.
pub async fn wait_for_stability(
    page: &Page,
    max_wait: Duration,
    quiet_threshold_ms: u64,
    probe_name: &str,
    probe_start: &Instant,
) -> StabilityResult {
    let start = Instant::now();
    let mut captured: Vec<CapturedScreenshot> = Vec::new();

    // Inject the tracker in case it wasn't injected via addScriptToEvaluateOnNewDocument
    page.evaluate(STABILITY_TRACKER.to_string()).await.ok();

    // Update the quiet threshold in the tracker
    let update_threshold = format!(
        "if (window.__stabilityTracker) {{ window.__stabilityTracker._quietThreshold = {}; }}",
        quiet_threshold_ms
    );
    page.evaluate(update_threshold).await.ok();

    // Screenshot: initial load state
    if let Some(s) = screenshots::capture(page, "initial-load", probe_name, probe_start).await {
        captured.push(s);
    }

    // Minimum wait: at least 2s to let initial resources start loading
    tokio::time::sleep(Duration::from_secs(2)).await;

    // Screenshot: after minimum wait
    if let Some(s) = screenshots::capture(page, "after-min-wait", probe_name, probe_start).await {
        captured.push(s);
    }

    let mut last_result = StabilityResult {
        stabilized: false,
        wait_ms: 0,
        quiet_ms: 0,
        pending_fetches: 0,
        dom_mutations: 0,
        long_tasks: 0,
        screenshots: Vec::new(),
    };

    // Track screenshot interval — capture every ~2s during polling
    let mut last_screenshot_at = Instant::now();
    let screenshot_interval = Duration::from_secs(2);
    let mut poll_count = 0u32;

    // Poll for stability
    loop {
        let elapsed = start.elapsed();
        if elapsed >= max_wait {
            last_result.wait_ms = elapsed.as_millis() as u64;
            // Screenshot: timeout
            if let Some(s) = screenshots::capture(page, "timeout", probe_name, probe_start).await {
                captured.push(s);
            }
            break;
        }

        if let Ok(result) = page.evaluate(STABILITY_CHECK.to_string()).await {
            if let Some(json_str) = result.value().and_then(|v| v.as_str()) {
                if let Ok(data) = serde_json::from_str::<serde_json::Value>(json_str) {
                    let stable = data.get("stable").and_then(|v| v.as_bool()).unwrap_or(false);
                    let quiet_ms = data.get("quietMs").and_then(|v| v.as_u64()).unwrap_or(0);
                    let pending = data.get("pendingFetches").and_then(|v| v.as_u64()).unwrap_or(0);
                    let dom_muts = data.get("domMutations").and_then(|v| v.as_u64()).unwrap_or(0);
                    let long_tasks = data.get("longTasks").and_then(|v| v.as_u64()).unwrap_or(0);

                    last_result = StabilityResult {
                        stabilized: stable && quiet_ms >= quiet_threshold_ms,
                        wait_ms: elapsed.as_millis() as u64,
                        quiet_ms,
                        pending_fetches: pending,
                        dom_mutations: dom_muts,
                        long_tasks,
                        screenshots: Vec::new(), // filled at end
                    };

                    if last_result.stabilized {
                        // Screenshot: stable
                        if let Some(s) = screenshots::capture(page, "stabilized", probe_name, probe_start).await {
                            captured.push(s);
                        }
                        break;
                    }
                }
            }
        }

        // Periodic filmstrip screenshot
        poll_count += 1;
        if last_screenshot_at.elapsed() >= screenshot_interval {
            let label = format!("loading-{}", poll_count);
            if let Some(s) = screenshots::capture(page, &label, probe_name, probe_start).await {
                captured.push(s);
            }
            last_screenshot_at = Instant::now();
        }

        tokio::time::sleep(Duration::from_millis(250)).await;
    }

    // Final grace period — collect any last-second vitals updates
    tokio::time::sleep(Duration::from_millis(500)).await;
    last_result.wait_ms = start.elapsed().as_millis() as u64;

    // Final screenshot
    if let Some(s) = screenshots::capture(page, "final", probe_name, probe_start).await {
        captured.push(s);
    }

    last_result.screenshots = captured;
    last_result
}
