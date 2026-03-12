/// Threshold boundaries for scoring metrics
pub struct Threshold {
    pub good: f64,
    pub poor: f64,
    /// true = lower is better (latency), false = higher is better (FPS)
    pub lower_is_better: bool,
}

impl Threshold {
    pub fn score(&self, value: f64) -> f64 {
        if self.lower_is_better {
            if value <= self.good {
                100.0
            } else if value >= self.poor {
                0.0
            } else {
                100.0 * (self.poor - value) / (self.poor - self.good)
            }
        } else {
            // Higher is better (e.g., FPS, cache hit rate)
            if value >= self.good {
                100.0
            } else if value <= self.poor {
                0.0
            } else {
                100.0 * (value - self.poor) / (self.good - self.poor)
            }
        }
    }
}

/// Get threshold for a given metric name
pub fn get_threshold(metric_name: &str) -> Option<Threshold> {
    match metric_name {
        // Core Web Vitals (ms / score)
        "LCP" => Some(Threshold { good: 2500.0, poor: 4000.0, lower_is_better: true }),
        "INP" => Some(Threshold { good: 200.0, poor: 500.0, lower_is_better: true }),
        "CLS" => Some(Threshold { good: 0.1, poor: 0.25, lower_is_better: true }),

        // Loading Performance (ms)
        "TTFB" => Some(Threshold { good: 800.0, poor: 1800.0, lower_is_better: true }),
        "FCP" => Some(Threshold { good: 1800.0, poor: 3000.0, lower_is_better: true }),
        "Speed Index" => Some(Threshold { good: 3400.0, poor: 5800.0, lower_is_better: true }),
        "TTI" => Some(Threshold { good: 3800.0, poor: 7300.0, lower_is_better: true }),
        "TBT" => Some(Threshold { good: 200.0, poor: 600.0, lower_is_better: true }),

        // Network (ms / bytes)
        "DNS Lookup" => Some(Threshold { good: 50.0, poor: 200.0, lower_is_better: true }),
        "TLS Handshake" => Some(Threshold { good: 100.0, poor: 300.0, lower_is_better: true }),
        "Connection Time" => Some(Threshold { good: 100.0, poor: 500.0, lower_is_better: true }),
        "Page Weight" => Some(Threshold { good: 1_500_000.0, poor: 5_000_000.0, lower_is_better: true }),
        "HTTP Requests" => Some(Threshold { good: 30.0, poor: 80.0, lower_is_better: true }),

        // Resources (bytes)
        "JS Bundle Size" => Some(Threshold { good: 200_000.0, poor: 500_000.0, lower_is_better: true }),
        "CSS Size" => Some(Threshold { good: 50_000.0, poor: 150_000.0, lower_is_better: true }),
        "Image Count" => Some(Threshold { good: 10.0, poor: 30.0, lower_is_better: true }),
        "Third-party Scripts" => Some(Threshold { good: 3.0, poor: 10.0, lower_is_better: true }),

        // Runtime
        "FPS" => Some(Threshold { good: 55.0, poor: 30.0, lower_is_better: false }),
        "Long Tasks" => Some(Threshold { good: 2.0, poor: 8.0, lower_is_better: true }),
        // JS Heap thresholds are in the Flutter section below
        "DOM Size" => Some(Threshold { good: 800.0, poor: 3000.0, lower_is_better: true }),

        // Server
        "Server Response p95" => Some(Threshold { good: 200.0, poor: 600.0, lower_is_better: true }),
        "Error Rate" => Some(Threshold { good: 1.0, poor: 5.0, lower_is_better: true }),
        "Redirect Hops" => Some(Threshold { good: 1.0, poor: 3.0, lower_is_better: true }),

        // Critical Rendering Path
        "Render-Blocking Scripts" => Some(Threshold { good: 1.0, poor: 5.0, lower_is_better: true }),
        "Render-Blocking CSS" => Some(Threshold { good: 1.0, poor: 4.0, lower_is_better: true }),
        "Critical Path Depth" => Some(Threshold { good: 3.0, poor: 8.0, lower_is_better: true }),
        "Critical CSS Size" => Some(Threshold { good: 50_000.0, poor: 150_000.0, lower_is_better: true }),
        "Head Scripts" => Some(Threshold { good: 2.0, poor: 6.0, lower_is_better: true }),

        // Waterfall
        "Total Load Time" => Some(Threshold { good: 3000.0, poor: 8000.0, lower_is_better: true }),
        "Longest Resource" => Some(Threshold { good: 1000.0, poor: 3000.0, lower_is_better: true }),
        "Parallel Connections" => Some(Threshold { good: 6.0, poor: 2.0, lower_is_better: false }),

        // Coverage
        "JS Coverage Used" => Some(Threshold { good: 60.0, poor: 30.0, lower_is_better: false }),
        "CSS Coverage Used" => Some(Threshold { good: 50.0, poor: 20.0, lower_is_better: false }),
        "Unused JS" => Some(Threshold { good: 100_000.0, poor: 300_000.0, lower_is_better: true }),
        "Unused CSS" => Some(Threshold { good: 30_000.0, poor: 100_000.0, lower_is_better: true }),

        // Third-party impact
        "3P Total Size" => Some(Threshold { good: 100_000.0, poor: 500_000.0, lower_is_better: true }),
        "3P Request Count" => Some(Threshold { good: 5.0, poor: 20.0, lower_is_better: true }),
        "3P Blocking Time" => Some(Threshold { good: 200.0, poor: 800.0, lower_is_better: true }),

        // SEO
        "Title Length" => Some(Threshold { good: 60.0, poor: 80.0, lower_is_better: true }),
        "Description Length" => Some(Threshold { good: 160.0, poor: 200.0, lower_is_better: true }),
        "H1 Count" => Some(Threshold { good: 1.0, poor: 3.0, lower_is_better: true }),
        "Images Missing Alt" => Some(Threshold { good: 0.0, poor: 5.0, lower_is_better: true }),
        "Open Graph Tags" => Some(Threshold { good: 3.0, poor: 1.0, lower_is_better: false }),

        // Accessibility
        "Alt Text Coverage" => Some(Threshold { good: 90.0, poor: 50.0, lower_is_better: false }),
        "Form Labels" => Some(Threshold { good: 90.0, poor: 50.0, lower_is_better: false }),
        "Inputs Missing Labels" => Some(Threshold { good: 0.0, poor: 3.0, lower_is_better: true }),
        "Generic Link Text" => Some(Threshold { good: 0.0, poor: 5.0, lower_is_better: true }),
        "Empty Links" => Some(Threshold { good: 0.0, poor: 3.0, lower_is_better: true }),
        "Heading Levels Skipped" => Some(Threshold { good: 0.0, poor: 2.0, lower_is_better: true }),

        // Main Thread Breakdown
        "JS Scripting" => Some(Threshold { good: 2000.0, poor: 3500.0, lower_is_better: true }),
        "Task Duration" => Some(Threshold { good: 3000.0, poor: 5000.0, lower_is_better: true }),
        "Layout Duration" => Some(Threshold { good: 500.0, poor: 1500.0, lower_is_better: true }),
        "Style Recalculation" => Some(Threshold { good: 500.0, poor: 1500.0, lower_is_better: true }),

        // Stability
        "Stabilization Time" => Some(Threshold { good: 5000.0, poor: 15000.0, lower_is_better: true }),

        // Network Calls
        "Network Requests" => Some(Threshold { good: 30.0, poor: 80.0, lower_is_better: true }),
        "API Calls (fetch/XHR)" => Some(Threshold { good: 10.0, poor: 30.0, lower_is_better: true }),
        "Unique Domains" => Some(Threshold { good: 5.0, poor: 15.0, lower_is_better: true }),
        "3rd Party Domains" => Some(Threshold { good: 3.0, poor: 10.0, lower_is_better: true }),

        // Flutter Web specific
        "Canvas Render Time" => Some(Threshold { good: 2000.0, poor: 5000.0, lower_is_better: true }),
        "Flutter First Frame" => Some(Threshold { good: 2000.0, poor: 5000.0, lower_is_better: true }),
        "Flutter App Bundle" => Some(Threshold { good: 500_000.0, poor: 1_500_000.0, lower_is_better: true }),
        "CanvasKit WASM" => Some(Threshold { good: 2_000_000.0, poor: 4_000_000.0, lower_is_better: true }),
        "WASM Load Time" => Some(Threshold { good: 1000.0, poor: 3000.0, lower_is_better: true }),
        "CanvasKit JS Init" => Some(Threshold { good: 500.0, poor: 1500.0, lower_is_better: true }),
        "App Bundle Load Time" => Some(Threshold { good: 500.0, poor: 2000.0, lower_is_better: true }),
        "Font Payload" => Some(Threshold { good: 200_000.0, poor: 700_000.0, lower_is_better: true }),
        "Font Files" => Some(Threshold { good: 3.0, poor: 8.0, lower_is_better: true }),
        "Total Transfer" => Some(Threshold { good: 2_000_000.0, poor: 5_000_000.0, lower_is_better: true }),
        "DOM Complete" => Some(Threshold { good: 2000.0, poor: 5000.0, lower_is_better: true }),
        "Load Event" => Some(Threshold { good: 2000.0, poor: 5000.0, lower_is_better: true }),
        "JS Heap Used" => Some(Threshold { good: 50_000_000.0, poor: 150_000_000.0, lower_is_better: true }),
        "JS Heap Total" => Some(Threshold { good: 80_000_000.0, poor: 200_000_000.0, lower_is_better: true }),

        // WCAG Compliance
        "Contrast Failures" => Some(Threshold { good: 0.0, poor: 5.0, lower_is_better: true }),
        "Contrast Pass Rate" => Some(Threshold { good: 95.0, poor: 70.0, lower_is_better: false }),
        "Worst Contrast Ratio" => Some(Threshold { good: 4.5, poor: 3.0, lower_is_better: false }),
        "Small Touch Targets" => Some(Threshold { good: 0.0, poor: 5.0, lower_is_better: true }),
        "Missing Focus Indicators" => Some(Threshold { good: 0.0, poor: 3.0, lower_is_better: true }),
        "Auto-playing Media" => Some(Threshold { good: 0.0, poor: 1.0, lower_is_better: true }),
        "WCAG Criteria Passed" => Some(Threshold { good: 90.0, poor: 60.0, lower_is_better: false }),

        _ => None,
    }
}
