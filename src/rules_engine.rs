use std::collections::HashMap;

use crate::types::{MetricValue, ProbeResult, Score};
use colored::*;

/// An enhanced recommendation produced by cross-metric correlation analysis.
#[derive(Debug, Clone, serde::Serialize)]
pub struct EnhancedRecommendation {
    /// "critical", "high", "medium", "low"
    pub priority: String,
    /// Short actionable title (also used as a dependency key)
    pub title: String,
    /// Detailed explanation of the issue and remediation steps
    pub message: String,
    /// Human-readable estimate, e.g. "+5-10 points"
    pub expected_impact: String,
    /// "quick-win", "moderate", "significant"
    pub effort: String,
    /// "performance", "seo", "accessibility", "security"
    pub category: String,
    /// Titles of prerequisite recommendations that should be addressed first
    pub depends_on: Vec<String>,
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

/// Flattened view of a single metric extracted from probe results.
struct MetricEntry {
    probe: String,
    name: String,
    value: MetricValue,
    score: Score,
}

/// Collect every metric from every probe into a flat list keyed by lowercase
/// metric name for easy lookup.
fn collect_metrics(probes: &[ProbeResult]) -> HashMap<String, Vec<MetricEntry>> {
    let mut map: HashMap<String, Vec<MetricEntry>> = HashMap::new();
    for p in probes {
        for m in &p.metrics {
            let key = m.name.to_lowercase();
            map.entry(key).or_default().push(MetricEntry {
                probe: p.probe_name.clone(),
                name: m.name.clone(),
                value: m.value.clone(),
                score: m.score.clone(),
            });
        }
    }
    map
}

/// Return the first numeric value for `key`, if present.
fn num(metrics: &HashMap<String, Vec<MetricEntry>>, key: &str) -> Option<f64> {
    metrics.get(key).and_then(|entries| {
        entries.iter().find_map(|e| match &e.value {
            MetricValue::Number(n) => Some(*n),
            _ => None,
        })
    })
}

/// Return the first boolean value for `key`, if present.
fn flag(metrics: &HashMap<String, Vec<MetricEntry>>, key: &str) -> Option<bool> {
    metrics.get(key).and_then(|entries| {
        entries.iter().find_map(|e| match &e.value {
            MetricValue::Bool(b) => Some(*b),
            _ => None,
        })
    })
}

/// Return the first text value for `key`, if present.
fn text(metrics: &HashMap<String, Vec<MetricEntry>>, key: &str) -> Option<String> {
    metrics.get(key).and_then(|entries| {
        entries.iter().find_map(|e| match &e.value {
            MetricValue::Text(s) => Some(s.clone()),
            _ => None,
        })
    })
}

/// True when the metric exists and its score is Poor.
fn is_poor(metrics: &HashMap<String, Vec<MetricEntry>>, key: &str) -> bool {
    metrics
        .get(key)
        .map(|entries| entries.iter().any(|e| e.score == Score::Poor))
        .unwrap_or(false)
}

/// True when the metric exists and its score is Poor or NeedsWork.
fn is_not_good(metrics: &HashMap<String, Vec<MetricEntry>>, key: &str) -> bool {
    metrics
        .get(key)
        .map(|entries| {
            entries
                .iter()
                .any(|e| e.score == Score::Poor || e.score == Score::NeedsWork)
        })
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Tech-stack detection
// ---------------------------------------------------------------------------

/// Detect the dominant technology from probe names and metric hints.
///
/// Returns one of: `"flutter"`, `"react"`, `"angular"`, `"vue"`, or `"generic"`.
pub fn detect_tech_stack(probes: &[ProbeResult]) -> String {
    let blob: String = probes
        .iter()
        .map(|p| {
            let metric_text: String = p
                .metrics
                .iter()
                .map(|m| {
                    let val = match &m.value {
                        MetricValue::Text(s) => s.clone(),
                        _ => String::new(),
                    };
                    format!("{} {}", m.name, val)
                })
                .collect::<Vec<_>>()
                .join(" ");
            format!("{} {} {}", p.probe_name, p.category, metric_text)
        })
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();

    if blob.contains("flutter") {
        "flutter".into()
    } else if blob.contains("react") || blob.contains("next.js") || blob.contains("nextjs") {
        "react".into()
    } else if blob.contains("angular") {
        "angular".into()
    } else if blob.contains("vue") || blob.contains("nuxt") {
        "vue".into()
    } else {
        "generic".into()
    }
}

// ---------------------------------------------------------------------------
// Correlation rules
// ---------------------------------------------------------------------------

/// Run all cross-metric correlation rules and return matching recommendations.
fn run_correlation_rules(
    metrics: &HashMap<String, Vec<MetricEntry>>,
    tech_stack: &str,
) -> Vec<EnhancedRecommendation> {
    let mut recs: Vec<EnhancedRecommendation> = Vec::new();

    // ── Performance correlations ──────────────────────────────────────────

    // 1. High TTFB + No CDN
    let high_ttfb = num(metrics, "ttfb").map_or(false, |v| v > 800.0) || is_poor(metrics, "ttfb");
    let no_cdn = flag(metrics, "cdn_detected")
        .map_or(true, |b| !b);

    if high_ttfb && no_cdn {
        let no_compression = flag(metrics, "compression_enabled").map_or(false, |b| !b);
        if no_compression {
            // 2. High TTFB + No compression → fix compression first
            recs.push(EnhancedRecommendation {
                priority: "critical".into(),
                title: "Enable compression first, then consider CDN".into(),
                message: "TTFB is above 800 ms and response compression is disabled. \
                          Enabling gzip/Brotli compression will reduce transfer sizes \
                          immediately. Once compression is in place, adding a CDN will \
                          further reduce latency."
                    .into(),
                expected_impact: "+10-25 points".into(),
                effort: "quick-win".into(),
                category: "performance".into(),
                depends_on: vec![],
            });

            recs.push(EnhancedRecommendation {
                priority: "critical".into(),
                title: "Deploy a CDN".into(),
                message: "Time-to-first-byte is high and no CDN was detected. A CDN \
                          caches assets at edge locations closer to users, dramatically \
                          reducing TTFB."
                    .into(),
                expected_impact: "+10-20 points".into(),
                effort: "moderate".into(),
                category: "performance".into(),
                depends_on: vec!["Enable compression first, then consider CDN".into()],
            });
        } else {
            recs.push(EnhancedRecommendation {
                priority: "critical".into(),
                title: "Deploy a CDN".into(),
                message: "Time-to-first-byte exceeds 800 ms and no CDN was detected. \
                          Serving assets through a CDN will move content closer to end \
                          users and significantly cut TTFB."
                    .into(),
                expected_impact: "+10-20 points".into(),
                effort: "moderate".into(),
                category: "performance".into(),
                depends_on: vec![],
            });
        }
    }

    // 3. Large JS bundle + Low JS coverage
    let large_js = num(metrics, "total_js_bytes")
        .or_else(|| num(metrics, "js_bundle_size"))
        .map_or(false, |v| v > 500_000.0);
    let low_coverage = num(metrics, "js_coverage")
        .or_else(|| num(metrics, "js_coverage_percent"))
        .map_or(false, |v| v < 60.0);
    if large_js && low_coverage {
        recs.push(EnhancedRecommendation {
            priority: "high".into(),
            title: "Code-split unused JavaScript".into(),
            message: "The JavaScript bundle exceeds 500 KB and less than 60% of the \
                      code is actually used on this page. Use dynamic import() and \
                      route-based code splitting to ship only what each page needs."
                .into(),
            expected_impact: "+5-15 points".into(),
            effort: "moderate".into(),
            category: "performance".into(),
            depends_on: vec![],
        });
    }

    // 4. Render-blocking scripts + High FCP
    let many_blocking = num(metrics, "render_blocking_scripts")
        .or_else(|| num(metrics, "render_blocking_resources"))
        .map_or(false, |v| v >= 3.0);
    let high_fcp = is_poor(metrics, "fcp")
        || is_poor(metrics, "first_contentful_paint")
        || num(metrics, "fcp").map_or(false, |v| v > 2500.0);
    if many_blocking && high_fcp {
        recs.push(EnhancedRecommendation {
            priority: "critical".into(),
            title: "Defer render-blocking resources".into(),
            message: "Multiple render-blocking scripts are delaying First Contentful \
                      Paint. Add defer or async to non-critical scripts and inline \
                      critical CSS."
                .into(),
            expected_impact: "+10-20 points".into(),
            effort: "moderate".into(),
            category: "performance".into(),
            depends_on: vec![],
        });
    }

    // 5. High CLS + No explicit image dimensions
    let high_cls = is_not_good(metrics, "cls")
        || is_not_good(metrics, "cumulative_layout_shift")
        || num(metrics, "cls").map_or(false, |v| v > 0.1);
    let no_img_dims = flag(metrics, "images_have_dimensions")
        .map_or(false, |b| !b)
        || num(metrics, "images_missing_dimensions").map_or(false, |v| v > 0.0);
    if high_cls && no_img_dims {
        recs.push(EnhancedRecommendation {
            priority: "high".into(),
            title: "Add width/height to images".into(),
            message: "Cumulative Layout Shift is elevated and images lack explicit \
                      width and height attributes, causing the browser to reflow the \
                      page once images load. Adding dimensions or using CSS aspect-ratio \
                      prevents layout shifts."
                .into(),
            expected_impact: "+5-10 points".into(),
            effort: "quick-win".into(),
            category: "performance".into(),
            depends_on: vec![],
        });
    }

    // 6. Long tasks + High TBT
    let many_long_tasks = num(metrics, "long_tasks")
        .or_else(|| num(metrics, "long_task_count"))
        .map_or(false, |v| v >= 5.0);
    let high_tbt = is_poor(metrics, "tbt")
        || is_poor(metrics, "total_blocking_time")
        || num(metrics, "tbt").map_or(false, |v| v > 300.0);
    if many_long_tasks && high_tbt {
        recs.push(EnhancedRecommendation {
            priority: "high".into(),
            title: "Break up long tasks with requestIdleCallback".into(),
            message: "There are many main-thread long tasks (>50 ms each) pushing \
                      Total Blocking Time above acceptable levels. Use \
                      requestIdleCallback, setTimeout chunking, or Web Workers to \
                      break heavy work into smaller pieces."
                .into(),
            expected_impact: "+5-15 points".into(),
            effort: "moderate".into(),
            category: "performance".into(),
            depends_on: vec![],
        });
    }

    // 7. Large unused JS + Flutter
    let large_unused_js = num(metrics, "unused_js_bytes")
        .or_else(|| num(metrics, "unused_javascript"))
        .map_or(false, |v| v > 200_000.0);
    if large_unused_js && tech_stack == "flutter" {
        recs.push(EnhancedRecommendation {
            priority: "high".into(),
            title: "Use deferred imports and tree-shaking in Flutter".into(),
            message: "A large amount of unused JavaScript was detected in a Flutter \
                      web build. Use Dart deferred imports (deferred as) to lazy-load \
                      routes and ensure tree-shaking is active (--release --tree-shake-icons)."
                .into(),
            expected_impact: "+5-15 points".into(),
            effort: "moderate".into(),
            category: "performance".into(),
            depends_on: vec![],
        });
    }

    // 8. High font payload + Many font files
    let high_font_payload = num(metrics, "total_font_bytes")
        .or_else(|| num(metrics, "font_size"))
        .map_or(false, |v| v > 200_000.0);
    let many_fonts = num(metrics, "font_file_count")
        .or_else(|| num(metrics, "font_files"))
        .map_or(false, |v| v >= 4.0);
    if high_font_payload && many_fonts {
        recs.push(EnhancedRecommendation {
            priority: "medium".into(),
            title: "Subset fonts and remove unused icon packs".into(),
            message: "Font payloads are large and multiple font files were loaded. \
                      Use font-subsetting tools (e.g. glyphhanger, pyftsubset) to \
                      include only required characters and drop unused icon font \
                      weights."
                .into(),
            expected_impact: "+3-8 points".into(),
            effort: "moderate".into(),
            category: "performance".into(),
            depends_on: vec![],
        });
    }

    // 9. No service worker + Flutter
    let no_sw = flag(metrics, "service_worker")
        .or_else(|| flag(metrics, "service_worker_detected"))
        .map_or(true, |b| !b);
    if no_sw && tech_stack == "flutter" {
        recs.push(EnhancedRecommendation {
            priority: "high".into(),
            title: "Enable Flutter service worker for caching".into(),
            message: "No service worker was detected in this Flutter web app. Flutter \
                      ships a built-in service worker (flutter_service_worker.js) that \
                      caches the app shell and assets for instant repeat loads. Ensure \
                      it is registered in index.html."
                .into(),
            expected_impact: "+5-10 points".into(),
            effort: "quick-win".into(),
            category: "performance".into(),
            depends_on: vec![],
        });
    }

    // 10. High 3P blocking time + Many 3P scripts
    let high_3p_blocking = num(metrics, "third_party_blocking_time")
        .or_else(|| num(metrics, "3p_blocking_time"))
        .map_or(false, |v| v > 250.0);
    let many_3p = num(metrics, "third_party_scripts")
        .or_else(|| num(metrics, "3p_script_count"))
        .map_or(false, |v| v >= 5.0);
    if high_3p_blocking && many_3p {
        recs.push(EnhancedRecommendation {
            priority: "high".into(),
            title: "Audit and lazy-load third-party scripts".into(),
            message: "Third-party scripts are contributing significant main-thread \
                      blocking time. Audit each third-party tag, remove any that are \
                      unused, and lazy-load non-critical ones (e.g. analytics, chat \
                      widgets) after user interaction."
                .into(),
            expected_impact: "+5-15 points".into(),
            effort: "moderate".into(),
            category: "performance".into(),
            depends_on: vec![],
        });
    }

    // 11. Large images + no lazy loading
    let large_images = num(metrics, "total_image_bytes")
        .or_else(|| num(metrics, "image_size"))
        .map_or(false, |v| v > 1_000_000.0);
    let no_lazy = flag(metrics, "lazy_loading_images")
        .map_or(false, |b| !b)
        || num(metrics, "offscreen_images").map_or(false, |v| v > 3.0);
    if large_images && no_lazy {
        recs.push(EnhancedRecommendation {
            priority: "high".into(),
            title: "Lazy-load offscreen images".into(),
            message: "Total image weight exceeds 1 MB and offscreen images are not \
                      deferred. Add loading=\"lazy\" to images below the fold to \
                      save bandwidth and speed up initial render."
                .into(),
            expected_impact: "+5-10 points".into(),
            effort: "quick-win".into(),
            category: "performance".into(),
            depends_on: vec![],
        });
    }

    // 12. No preconnect hints + many third-party origins
    let no_preconnect = flag(metrics, "preconnect_hints")
        .map_or(false, |b| !b)
        || num(metrics, "preconnect_count").map_or(false, |v| v == 0.0);
    let many_origins = num(metrics, "third_party_origins")
        .or_else(|| num(metrics, "external_origins"))
        .map_or(false, |v| v >= 4.0);
    if no_preconnect && many_origins {
        recs.push(EnhancedRecommendation {
            priority: "medium".into(),
            title: "Add preconnect hints for critical third-party origins".into(),
            message: "Multiple external origins are loaded but no <link rel=preconnect> \
                      hints exist. Preconnecting to critical origins (fonts, APIs, CDNs) \
                      saves 100-300 ms per origin."
                .into(),
            expected_impact: "+3-5 points".into(),
            effort: "quick-win".into(),
            category: "performance".into(),
            depends_on: vec![],
        });
    }

    // 13. No HTTP/2 or HTTP/3
    let old_protocol = text(metrics, "protocol")
        .map_or(false, |p| p.contains("1.1") || p.contains("http/1"));
    let many_requests = num(metrics, "total_requests")
        .or_else(|| num(metrics, "request_count"))
        .map_or(false, |v| v > 40.0);
    if old_protocol && many_requests {
        recs.push(EnhancedRecommendation {
            priority: "medium".into(),
            title: "Upgrade to HTTP/2 or HTTP/3".into(),
            message: "The site is served over HTTP/1.1 with a high number of requests. \
                      HTTP/2 multiplexing eliminates head-of-line blocking and reduces \
                      connection overhead for sites with many assets."
                .into(),
            expected_impact: "+3-8 points".into(),
            effort: "moderate".into(),
            category: "performance".into(),
            depends_on: vec![],
        });
    }

    // ── SEO correlations ──────────────────────────────────────────────────

    // 14. No viewport + No H1 + Short title
    let no_viewport = flag(metrics, "has_viewport_meta")
        .map_or(false, |b| !b)
        || flag(metrics, "viewport_meta").map_or(false, |b| !b);
    let no_h1 = flag(metrics, "has_h1").map_or(false, |b| !b)
        || num(metrics, "h1_count").map_or(false, |v| v == 0.0);
    let short_title = num(metrics, "title_length").map_or(false, |v| v < 30.0)
        || is_poor(metrics, "title");
    if no_viewport || (no_h1 && short_title) {
        recs.push(EnhancedRecommendation {
            priority: "high".into(),
            title: "Fix fundamental SEO issues".into(),
            message: "Core SEO elements are missing or insufficient: viewport meta tag, \
                      H1 heading, or page title. These are baseline requirements for \
                      search engine indexability and mobile usability."
                .into(),
            expected_impact: "+5-10 points".into(),
            effort: "quick-win".into(),
            category: "seo".into(),
            depends_on: vec![],
        });
    }

    // 15. No structured data + No canonical
    let no_structured = flag(metrics, "has_structured_data")
        .map_or(false, |b| !b)
        || flag(metrics, "structured_data").map_or(false, |b| !b);
    let no_canonical = flag(metrics, "has_canonical")
        .map_or(false, |b| !b)
        || flag(metrics, "canonical_url").map_or(false, |b| !b);
    if no_structured && no_canonical {
        recs.push(EnhancedRecommendation {
            priority: "medium".into(),
            title: "Add structured data and canonical URLs".into(),
            message: "Neither JSON-LD structured data nor a canonical URL were found. \
                      Structured data enables rich snippets in search results; a \
                      canonical URL prevents duplicate-content penalties."
                .into(),
            expected_impact: "+3-8 points".into(),
            effort: "moderate".into(),
            category: "seo".into(),
            depends_on: vec!["Fix fundamental SEO issues".into()],
        });
    }

    // 16. Missing meta description
    let no_meta_desc = flag(metrics, "has_meta_description").map_or(false, |b| !b)
        || is_poor(metrics, "meta_description");
    if no_meta_desc {
        recs.push(EnhancedRecommendation {
            priority: "medium".into(),
            title: "Add a compelling meta description".into(),
            message: "No meta description was detected. A well-written meta description \
                      (120-160 characters) improves click-through rates from search \
                      result pages."
                .into(),
            expected_impact: "+2-5 points".into(),
            effort: "quick-win".into(),
            category: "seo".into(),
            depends_on: vec![],
        });
    }

    // ── Accessibility correlations ────────────────────────────────────────

    // 17. Missing lang + No skip link + No ARIA landmarks
    let no_lang = flag(metrics, "has_lang")
        .or_else(|| flag(metrics, "html_lang"))
        .map_or(false, |b| !b);
    let no_skip = flag(metrics, "has_skip_link")
        .or_else(|| flag(metrics, "skip_link"))
        .map_or(false, |b| !b);
    let no_landmarks = flag(metrics, "has_aria_landmarks")
        .or_else(|| flag(metrics, "aria_landmarks"))
        .map_or(false, |b| !b);
    if no_lang && no_skip && no_landmarks {
        recs.push(EnhancedRecommendation {
            priority: "high".into(),
            title: "Fix accessibility foundations".into(),
            message: "The page is missing lang attribute, skip-navigation link, and \
                      ARIA landmarks. These three together form the baseline for \
                      screen-reader navigability and WCAG 2.1 compliance."
                .into(),
            expected_impact: "+5-10 points".into(),
            effort: "quick-win".into(),
            category: "accessibility".into(),
            depends_on: vec![],
        });
    }

    // 18. Small touch targets + Missing focus indicators
    let small_targets = is_not_good(metrics, "touch_target_size")
        || num(metrics, "small_touch_targets").map_or(false, |v| v > 0.0);
    let no_focus = flag(metrics, "focus_indicators")
        .or_else(|| flag(metrics, "visible_focus"))
        .map_or(false, |b| !b);
    if small_targets && no_focus {
        recs.push(EnhancedRecommendation {
            priority: "high".into(),
            title: "Improve interactive element accessibility".into(),
            message: "Touch targets are too small and keyboard focus indicators are \
                      missing. Increase tap targets to at least 48x48 px and ensure \
                      all interactive elements show a visible focus ring."
                .into(),
            expected_impact: "+3-8 points".into(),
            effort: "moderate".into(),
            category: "accessibility".into(),
            depends_on: vec!["Fix accessibility foundations".into()],
        });
    }

    // 19. Low color contrast
    let low_contrast = is_not_good(metrics, "color_contrast")
        || num(metrics, "contrast_issues").map_or(false, |v| v > 0.0);
    if low_contrast {
        recs.push(EnhancedRecommendation {
            priority: "medium".into(),
            title: "Fix color contrast issues".into(),
            message: "Some text does not meet WCAG AA contrast ratios (4.5:1 for normal \
                      text, 3:1 for large text). Adjust foreground or background colors \
                      to ensure readability for users with low vision."
                .into(),
            expected_impact: "+2-5 points".into(),
            effort: "quick-win".into(),
            category: "accessibility".into(),
            depends_on: vec![],
        });
    }

    // ── Security correlations ─────────────────────────────────────────────

    // 20. Missing security headers + No HTTPS redirect
    let missing_sec_headers = flag(metrics, "has_security_headers")
        .map_or(false, |b| !b)
        || num(metrics, "missing_security_headers").map_or(false, |v| v >= 2.0)
        || is_poor(metrics, "security_headers");
    let no_https_redirect = flag(metrics, "https_redirect")
        .or_else(|| flag(metrics, "http_to_https"))
        .map_or(false, |b| !b);
    if missing_sec_headers && no_https_redirect {
        recs.push(EnhancedRecommendation {
            priority: "high".into(),
            title: "Harden security headers".into(),
            message: "Multiple security headers are absent and HTTP-to-HTTPS redirect \
                      is not configured. At minimum add Strict-Transport-Security, \
                      X-Content-Type-Options, and Content-Security-Policy headers, \
                      and enforce HTTPS redirect."
                .into(),
            expected_impact: "+5-10 points".into(),
            effort: "moderate".into(),
            category: "security".into(),
            depends_on: vec![],
        });
    }

    // 21. Mixed content
    let mixed_content = flag(metrics, "mixed_content")
        .map_or(false, |b| b)
        || num(metrics, "mixed_content_count").map_or(false, |v| v > 0.0);
    if mixed_content {
        recs.push(EnhancedRecommendation {
            priority: "high".into(),
            title: "Eliminate mixed content".into(),
            message: "The page loads some sub-resources over insecure HTTP while the \
                      page itself is on HTTPS. Browsers may block these requests. \
                      Update all resource URLs to use HTTPS."
                .into(),
            expected_impact: "+3-5 points".into(),
            effort: "quick-win".into(),
            category: "security".into(),
            depends_on: vec!["Harden security headers".into()],
        });
    }

    // ── Flutter-specific correlations ─────────────────────────────────────

    if tech_stack == "flutter" {
        // 22. CanvasKit renderer + Large WASM
        let canvaskit = text(metrics, "renderer")
            .map_or(false, |r| r.to_lowercase().contains("canvaskit"));
        let large_wasm = num(metrics, "wasm_size")
            .or_else(|| num(metrics, "canvaskit_wasm_bytes"))
            .map_or(false, |v| v > 1_500_000.0);
        if canvaskit && large_wasm {
            recs.push(EnhancedRecommendation {
                priority: "high".into(),
                title: "Consider HTML renderer for content-heavy pages".into(),
                message: "CanvasKit renderer ships a large WASM binary (>1.5 MB). For \
                          content-heavy, text-oriented pages the HTML renderer has much \
                          smaller initial payload. Use --web-renderer html for these \
                          routes or auto mode for adaptive rendering."
                    .into(),
                expected_impact: "+5-15 points".into(),
                effort: "moderate".into(),
                category: "performance".into(),
                depends_on: vec![],
            });
        }

        // 23. High app bundle + Many font files (Flutter)
        let high_bundle = num(metrics, "app_bundle_size")
            .or_else(|| num(metrics, "total_js_bytes"))
            .map_or(false, |v| v > 2_000_000.0);
        if high_bundle && many_fonts {
            recs.push(EnhancedRecommendation {
                priority: "high".into(),
                title: "Tree-shake Material icons, subset fonts".into(),
                message: "Flutter app bundle is large and multiple font files are loaded. \
                          Build with --tree-shake-icons to strip unused Material Icons \
                          glyphs, and subset any custom fonts to only the characters used."
                    .into(),
                expected_impact: "+5-10 points".into(),
                effort: "quick-win".into(),
                category: "performance".into(),
                depends_on: vec![],
            });
        }

        // 24. No service worker (Flutter-specific variant, broader trigger)
        if no_sw {
            // Only add if the generic flutter SW rec wasn't already added
            let already_has_sw_rec = recs
                .iter()
                .any(|r| r.title.contains("Flutter service worker"));
            if !already_has_sw_rec {
                recs.push(EnhancedRecommendation {
                    priority: "medium".into(),
                    title: "Add flutter_service_worker for offline and caching".into(),
                    message: "No service worker was detected. Flutter's generated \
                              flutter_service_worker.js provides offline support and \
                              asset caching out of the box. Make sure the service worker \
                              registration in index.html is not commented out."
                        .into(),
                    expected_impact: "+3-8 points".into(),
                    effort: "quick-win".into(),
                    category: "performance".into(),
                    depends_on: vec![],
                });
            }
        }

        // 25. High canvas render time
        let high_canvas = num(metrics, "canvas_render_time")
            .or_else(|| num(metrics, "paint_time"))
            .map_or(false, |v| v > 100.0);
        if high_canvas {
            recs.push(EnhancedRecommendation {
                priority: "medium".into(),
                title: "Optimize widget tree depth, avoid excessive rebuilds".into(),
                message: "Canvas render time is elevated. In Flutter, deeply nested \
                          widget trees and unnecessary rebuilds cause extra paint work. \
                          Use const constructors, RepaintBoundary, and the Flutter \
                          DevTools rebuild tracker to identify hot rebuild paths."
                    .into(),
                expected_impact: "+3-8 points".into(),
                effort: "significant".into(),
                category: "performance".into(),
                depends_on: vec![],
            });
        }
    }

    recs
}

// ---------------------------------------------------------------------------
// Dependency-aware sorting
// ---------------------------------------------------------------------------

/// Assign a numeric priority rank: critical=0, high=1, medium=2, low=3.
fn priority_rank(p: &str) -> u8 {
    match p {
        "critical" => 0,
        "high" => 1,
        "medium" => 2,
        "low" => 3,
        _ => 4,
    }
}

/// Simple topological-ish sort: recommendations whose titles appear in another
/// recommendation's `depends_on` list are moved earlier. This is combined with
/// priority ordering so that critical items still surface first when there are
/// no dependency conflicts.
fn sort_by_dependency_and_priority(recs: &mut Vec<EnhancedRecommendation>) {
    // Build a set of all titles for quick lookup.
    let titles: HashMap<String, usize> = recs
        .iter()
        .enumerate()
        .map(|(i, r)| (r.title.clone(), i))
        .collect();

    // For each rec, compute a depth in the dependency chain.
    let mut depth: HashMap<String, usize> = HashMap::new();

    fn compute_depth(
        title: &str,
        recs: &[EnhancedRecommendation],
        titles: &HashMap<String, usize>,
        depth: &mut HashMap<String, usize>,
        visited: &mut Vec<String>,
    ) -> usize {
        if let Some(&d) = depth.get(title) {
            return d;
        }
        // Guard against cycles.
        if visited.contains(&title.to_string()) {
            return 0;
        }
        visited.push(title.to_string());

        let d = if let Some(&idx) = titles.get(title) {
            let rec = &recs[idx];
            if rec.depends_on.is_empty() {
                0
            } else {
                rec.depends_on
                    .iter()
                    .map(|dep| compute_depth(dep, recs, titles, depth, visited) + 1)
                    .max()
                    .unwrap_or(0)
            }
        } else {
            0
        };
        depth.insert(title.to_string(), d);
        d
    }

    for title in titles.keys() {
        let mut visited = Vec::new();
        compute_depth(title, recs, &titles, &mut depth, &mut visited);
    }

    // Sort: first by dependency depth (prerequisites first = lower depth),
    // then by priority rank, then alphabetically by title for determinism.
    recs.sort_by(|a, b| {
        let da = depth.get(&a.title).copied().unwrap_or(0);
        let db = depth.get(&b.title).copied().unwrap_or(0);
        // Items with *lower* depth (prerequisites) come first among same
        // priority level. But critical items still beat medium prerequisites.
        let pa = priority_rank(&a.priority);
        let pb = priority_rank(&b.priority);

        pa.cmp(&pb)
            .then(da.cmp(&db))
            .then(a.title.cmp(&b.title))
    });
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Generate a prioritized, dependency-ordered list of recommendations by
/// correlating metrics across all probes.
///
/// `probes`     - the collected probe results from an analysis run.
/// `tech_stack` - the detected (or user-supplied) technology stack identifier.
///
/// Returns recommendations sorted by priority then estimated impact, with
/// prerequisite recommendations ordered before the items that depend on them.
pub fn generate_enhanced_recommendations(
    probes: &[ProbeResult],
    tech_stack: &str,
) -> Vec<EnhancedRecommendation> {
    let metrics = collect_metrics(probes);
    let mut recs = run_correlation_rules(&metrics, tech_stack);
    sort_by_dependency_and_priority(&mut recs);
    recs
}

/// Pretty-print enhanced recommendations to terminal.
pub fn print_enhanced_recommendations(recs: &[EnhancedRecommendation]) {
    if recs.is_empty() {
        return;
    }

    println!(
        "\n  {} {}\n",
        "▸".cyan(),
        "Cross-Metric Insights (enhanced rule engine)".white().bold()
    );

    for (i, rec) in recs.iter().enumerate() {
        let priority_colored = match rec.priority.as_str() {
            "critical" => format!("[CRITICAL]").red().bold(),
            "high" => format!("[HIGH]").truecolor(255, 140, 0).bold(),
            "medium" => format!("[MED]").yellow().bold(),
            "low" => format!("[LOW]").dimmed().bold(),
            _ => format!("[{}]", rec.priority.to_uppercase()).dimmed(),
        };

        let effort_tag = match rec.effort.as_str() {
            "quick-win" => "quick-win".green(),
            "moderate" => "moderate".yellow(),
            "significant" => "significant".red(),
            _ => rec.effort.normal(),
        };

        println!(
            "  {}. {} {} {} [{}]",
            (i + 1).to_string().dimmed(),
            priority_colored,
            rec.title.white().bold(),
            format!("({})", effort_tag).dimmed(),
            rec.category.dimmed()
        );
        println!("     {}", rec.message);
        println!(
            "     {} {}",
            "Impact:".dimmed(),
            rec.expected_impact.green()
        );
        if !rec.depends_on.is_empty() {
            println!(
                "     {} Do first: {}",
                "⚠".yellow(),
                rec.depends_on.join(", ").dimmed()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{MetricResult, MetricValue, ProbeResult, Score};

    fn metric(name: &str, value: MetricValue, score: Score) -> MetricResult {
        MetricResult {
            name: name.to_string(),
            value,
            unit: String::new(),
            score,
            recommendation: None,
        }
    }

    fn probe(name: &str, metrics: Vec<MetricResult>) -> ProbeResult {
        ProbeResult {
            probe_name: name.to_string(),
            category: "test".to_string(),
            metrics,
            duration_ms: 0,
            error: None,
        }
    }

    #[test]
    fn test_detect_tech_stack_flutter() {
        let probes = vec![probe(
            "flutter",
            vec![metric("renderer", MetricValue::Text("canvaskit".into()), Score::Good)],
        )];
        assert_eq!(detect_tech_stack(&probes), "flutter");
    }

    #[test]
    fn test_detect_tech_stack_react() {
        let probes = vec![probe(
            "bundle",
            vec![metric("framework", MetricValue::Text("React 18".into()), Score::Good)],
        )];
        assert_eq!(detect_tech_stack(&probes), "react");
    }

    #[test]
    fn test_detect_tech_stack_generic() {
        let probes = vec![probe(
            "server",
            vec![metric("ttfb", MetricValue::Number(200.0), Score::Good)],
        )];
        assert_eq!(detect_tech_stack(&probes), "generic");
    }

    #[test]
    fn test_high_ttfb_no_cdn_generates_deploy_cdn() {
        let probes = vec![probe(
            "server",
            vec![
                metric("ttfb", MetricValue::Number(1200.0), Score::Poor),
                metric("cdn_detected", MetricValue::Bool(false), Score::Poor),
                metric("compression_enabled", MetricValue::Bool(true), Score::Good),
            ],
        )];
        let recs = generate_enhanced_recommendations(&probes, "generic");
        assert!(recs.iter().any(|r| r.title == "Deploy a CDN"));
    }

    #[test]
    fn test_compression_dependency_ordering() {
        let probes = vec![probe(
            "server",
            vec![
                metric("ttfb", MetricValue::Number(1200.0), Score::Poor),
                metric("cdn_detected", MetricValue::Bool(false), Score::Poor),
                metric("compression_enabled", MetricValue::Bool(false), Score::Poor),
            ],
        )];
        let recs = generate_enhanced_recommendations(&probes, "generic");
        let titles: Vec<&str> = recs.iter().map(|r| r.title.as_str()).collect();
        let comp_idx = titles
            .iter()
            .position(|t| t.contains("compression"))
            .expect("compression rec should exist");
        let cdn_idx = titles
            .iter()
            .position(|t| *t == "Deploy a CDN")
            .expect("CDN rec should exist");
        assert!(
            comp_idx < cdn_idx,
            "compression rec should come before CDN rec"
        );
    }

    #[test]
    fn test_flutter_specific_recs() {
        let probes = vec![probe(
            "flutter",
            vec![
                metric("renderer", MetricValue::Text("canvaskit".into()), Score::Good),
                metric("wasm_size", MetricValue::Number(2_000_000.0), Score::Poor),
                metric("service_worker", MetricValue::Bool(false), Score::Poor),
            ],
        )];
        let recs = generate_enhanced_recommendations(&probes, "flutter");
        assert!(recs.iter().any(|r| r.title.contains("HTML renderer")));
        assert!(recs.iter().any(|r| r.title.contains("service worker") || r.title.contains("Service worker")));
    }

    #[test]
    fn test_empty_probes_no_panic() {
        let recs = generate_enhanced_recommendations(&[], "generic");
        assert!(recs.is_empty());
    }

    #[test]
    fn test_priority_ordering() {
        let probes = vec![probe(
            "mixed",
            vec![
                metric("ttfb", MetricValue::Number(1200.0), Score::Poor),
                metric("cdn_detected", MetricValue::Bool(false), Score::Poor),
                metric("compression_enabled", MetricValue::Bool(true), Score::Good),
                metric("has_meta_description", MetricValue::Bool(false), Score::Poor),
            ],
        )];
        let recs = generate_enhanced_recommendations(&probes, "generic");
        assert!(recs.len() >= 2);
        // critical should come before medium
        assert_eq!(recs[0].priority, "critical");
    }
}
