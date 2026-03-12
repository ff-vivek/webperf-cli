use serde::{Deserialize, Serialize};
use std::fmt;

/// Score classification for a metric
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Score {
    Good,
    NeedsWork,
    Poor,
}

impl fmt::Display for Score {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Score::Good => write!(f, "good"),
            Score::NeedsWork => write!(f, "needs-work"),
            Score::Poor => write!(f, "poor"),
        }
    }
}

/// A single metric measurement
#[derive(Debug, Clone, Serialize)]
pub struct MetricResult {
    pub name: String,
    pub value: MetricValue,
    pub unit: String,
    pub score: Score,
    pub recommendation: Option<String>,
}

/// Metric value can be numeric or textual
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum MetricValue {
    Number(f64),
    Text(String),
    Bool(bool),
}

impl fmt::Display for MetricValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MetricValue::Number(n) => {
                if *n >= 1_000_000.0 {
                    write!(f, "{:.1}MB", n / 1_000_000.0)
                } else if *n >= 1_000.0 {
                    write!(f, "{:.1}KB", n / 1_000.0)
                } else if n.fract() == 0.0 {
                    write!(f, "{}", *n as i64)
                } else {
                    write!(f, "{:.2}", n)
                }
            }
            MetricValue::Text(s) => write!(f, "{}", s),
            MetricValue::Bool(b) => write!(f, "{}", if *b { "yes" } else { "no" }),
        }
    }
}

/// Result from a single probe
#[derive(Debug, Clone, Serialize)]
pub struct ProbeResult {
    pub probe_name: String,
    pub category: String,
    pub metrics: Vec<MetricResult>,
    pub duration_ms: u128,
    pub error: Option<String>,
}

/// A screenshot captured during analysis
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenshotEntry {
    pub path: String,
    pub label: String,
    pub elapsed_ms: u64,
}

/// Overall analysis result
#[derive(Debug, Clone, Serialize)]
pub struct AnalysisResult {
    pub url: String,
    pub timestamp: String,
    pub probes: Vec<ProbeResult>,
    pub overall_score: f64,
    pub grade: String,
    pub recommendations: Vec<Recommendation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ai_recommendations: Option<Vec<crate::ai_recs::AiRecommendation>>,
    pub waterfall: Option<Vec<WaterfallEntry>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screenshots: Option<Vec<ScreenshotEntry>>,
}

/// A prioritized recommendation
#[derive(Debug, Clone, Serialize)]
pub struct Recommendation {
    pub priority: Priority,
    pub message: String,
    pub expected_impact: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    High,
    Medium,
    Low,
}

impl fmt::Display for Priority {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Priority::High => write!(f, "HIGH"),
            Priority::Medium => write!(f, "MED"),
            Priority::Low => write!(f, "LOW"),
        }
    }
}

/// A single entry in the network waterfall
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaterfallEntry {
    pub url: String,
    pub resource_type: String,
    pub start_ms: f64,
    pub dns_ms: f64,
    pub connect_ms: f64,
    pub tls_ms: f64,
    pub wait_ms: f64,
    pub download_ms: f64,
    pub total_ms: f64,
    pub size_bytes: f64,
    pub status: u16,
    pub is_third_party: bool,
}

/// Crawl result for multi-page mode
#[derive(Debug, Clone, Serialize)]
pub struct CrawlResult {
    pub pages: Vec<AnalysisResult>,
    pub summary: CrawlSummary,
}

/// Aggregated summary across crawled pages
#[derive(Debug, Clone, Serialize)]
pub struct CrawlSummary {
    pub total_pages: usize,
    pub avg_score: f64,
    pub avg_grade: String,
    pub common_issues: Vec<String>,
    pub worst_page: Option<String>,
    pub best_page: Option<String>,
}
