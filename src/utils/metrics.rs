use crate::types::{MetricResult, MetricValue, Score};
use crate::utils::thresholds::get_threshold;

/// Create a numeric metric with automatic scoring from thresholds
pub fn make_metric(name: &str, value: f64, unit: &str) -> MetricResult {
    MetricResult {
        name: name.to_string(),
        value: MetricValue::Number(value),
        unit: unit.to_string(),
        score: score_from_threshold(name, value),
        recommendation: None,
    }
}

/// Create a numeric metric with a recommendation
pub fn make_metric_with_rec(name: &str, value: f64, unit: &str, recommendation: &str) -> MetricResult {
    let mut m = make_metric(name, value, unit);
    m.recommendation = Some(recommendation.to_string());
    m
}

/// Create a text metric
pub fn make_text_metric(name: &str, value: &str, score: Score, recommendation: Option<&str>) -> MetricResult {
    MetricResult {
        name: name.to_string(),
        value: MetricValue::Text(value.to_string()),
        unit: String::new(),
        score,
        recommendation: recommendation.map(String::from),
    }
}

/// Create a boolean metric
pub fn make_bool_metric(name: &str, value: bool, score: Score, recommendation: Option<&str>) -> MetricResult {
    MetricResult {
        name: name.to_string(),
        value: MetricValue::Bool(value),
        unit: String::new(),
        score,
        recommendation: recommendation.map(String::from),
    }
}

/// Compute score from threshold table
pub fn score_from_threshold(name: &str, value: f64) -> Score {
    if let Some(threshold) = get_threshold(name) {
        let s = threshold.score(value);
        if s >= 75.0 { Score::Good } else if s >= 50.0 { Score::NeedsWork } else { Score::Poor }
    } else {
        Score::Good
    }
}
