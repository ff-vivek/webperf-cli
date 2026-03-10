use crate::types::{AnalysisResult, MetricValue};
use crate::utils::thresholds::get_threshold;
use colored::*;
use comfy_table::{
    modifiers::UTF8_ROUND_CORNERS, presets::UTF8_FULL, Cell, Color as TableColor,
    ContentArrangement, Table,
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::f64::consts::PI;

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// Configuration for an A/B comparison run.
pub struct AbConfig {
    pub url_a: String,
    pub url_b: String,
    pub iterations: usize,
    pub probes: Option<Vec<String>>,
    pub timeout: u64,
    pub json_mode: bool,
}

/// Top-level result of an A/B comparison.
#[derive(Debug, Clone, Serialize)]
pub struct AbResult {
    pub url_a: String,
    pub url_b: String,
    pub iterations: usize,
    pub metrics: Vec<AbMetricComparison>,
    pub overall: AbOverall,
}

/// Comparison of a single metric between A and B.
#[derive(Debug, Clone, Serialize)]
pub struct AbMetricComparison {
    pub probe: String,
    pub metric: String,
    pub unit: String,
    pub a: AbStats,
    pub b: AbStats,
    pub delta: f64,
    pub delta_pct: f64,
    pub significant: bool,
    pub p_value: f64,
    pub direction: AbDirection,
}

/// Descriptive statistics for one side of the comparison.
#[derive(Debug, Clone, Serialize)]
pub struct AbStats {
    pub mean: f64,
    pub median: f64,
    pub p95: f64,
    pub stddev: f64,
    pub min: f64,
    pub max: f64,
    pub values: Vec<f64>,
}

/// Whether B is better, worse, or the same relative to A.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AbDirection {
    Better,
    Worse,
    Same,
}

impl std::fmt::Display for AbDirection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AbDirection::Better => write!(f, "better"),
            AbDirection::Worse => write!(f, "worse"),
            AbDirection::Same => write!(f, "same"),
        }
    }
}

/// High-level summary of the A/B comparison.
#[derive(Debug, Clone, Serialize)]
pub struct AbOverall {
    pub improved: usize,
    pub regressed: usize,
    pub unchanged: usize,
    pub total: usize,
    pub score_a_mean: f64,
    pub score_b_mean: f64,
}

// ---------------------------------------------------------------------------
// Core analysis
// ---------------------------------------------------------------------------

/// Analyze collected results from repeated runs of URL A and URL B.
///
/// The caller is responsible for running the iterations and passing in the
/// `Vec<AnalysisResult>` for each side. This function extracts all numeric
/// metrics, computes descriptive statistics, performs Welch's t-test, and
/// determines whether each metric improved, regressed, or stayed the same.
pub fn analyze_ab(results_a: Vec<AnalysisResult>, results_b: Vec<AnalysisResult>) -> AbResult {
    let url_a = results_a
        .first()
        .map(|r| r.url.clone())
        .unwrap_or_default();
    let url_b = results_b
        .first()
        .map(|r| r.url.clone())
        .unwrap_or_default();
    let iterations = results_a.len().max(results_b.len());

    // Collect numeric metric values keyed by (probe_name, metric_name, unit).
    let values_a = extract_numeric_metrics(&results_a);
    let values_b = extract_numeric_metrics(&results_b);

    // Union of all metric keys observed across both sides.
    let mut all_keys: Vec<(String, String, String)> = values_a.keys().cloned().collect();
    for key in values_b.keys() {
        if !all_keys.contains(key) {
            all_keys.push(key.clone());
        }
    }
    all_keys.sort();

    let mut comparisons: Vec<AbMetricComparison> = Vec::with_capacity(all_keys.len());

    for (probe, metric, unit) in &all_keys {
        let a_vals = values_a
            .get(&(probe.clone(), metric.clone(), unit.clone()))
            .cloned()
            .unwrap_or_default();
        let b_vals = values_b
            .get(&(probe.clone(), metric.clone(), unit.clone()))
            .cloned()
            .unwrap_or_default();

        if a_vals.is_empty() || b_vals.is_empty() {
            continue;
        }

        let stats_a = compute_stats(&a_vals);
        let stats_b = compute_stats(&b_vals);

        let delta = stats_b.mean - stats_a.mean;
        let delta_pct = if stats_a.mean.abs() > f64::EPSILON {
            (delta / stats_a.mean) * 100.0
        } else {
            0.0
        };

        let (t_stat, df) = welch_t_test(&a_vals, &b_vals);
        let p_value = t_distribution_p_value(t_stat, df);

        let significant = p_value < 0.05 && a_vals.len() >= 2 && b_vals.len() >= 2;

        let direction = determine_direction(metric, delta, significant);

        comparisons.push(AbMetricComparison {
            probe: probe.clone(),
            metric: metric.clone(),
            unit: unit.clone(),
            a: stats_a,
            b: stats_b,
            delta,
            delta_pct,
            significant,
            p_value,
            direction,
        });
    }

    let improved = comparisons
        .iter()
        .filter(|c| c.direction == AbDirection::Better)
        .count();
    let regressed = comparisons
        .iter()
        .filter(|c| c.direction == AbDirection::Worse)
        .count();
    let unchanged = comparisons
        .iter()
        .filter(|c| c.direction == AbDirection::Same)
        .count();

    let score_a_mean = mean_of(
        &results_a
            .iter()
            .map(|r| r.overall_score)
            .collect::<Vec<_>>(),
    );
    let score_b_mean = mean_of(
        &results_b
            .iter()
            .map(|r| r.overall_score)
            .collect::<Vec<_>>(),
    );

    AbResult {
        url_a,
        url_b,
        iterations,
        metrics: comparisons,
        overall: AbOverall {
            improved,
            regressed,
            unchanged,
            total: improved + regressed + unchanged,
            score_a_mean,
            score_b_mean,
        },
    }
}

// ---------------------------------------------------------------------------
// Pretty-printed output
// ---------------------------------------------------------------------------

/// Render A/B comparison results as a colored terminal table.
pub fn print_ab_results(result: &AbResult) {
    println!();
    println!(
        "  {}",
        "A/B Performance Comparison".cyan().bold()
    );
    println!(
        "  {} {} (A) vs {} (B)",
        "URLs:".white().bold(),
        result.url_a.cyan().underline(),
        result.url_b.cyan().underline(),
    );
    println!(
        "  {} {} iterations per URL",
        "Runs:".white().bold(),
        result.iterations,
    );
    println!("{}", "─".repeat(100).dimmed());

    if result.metrics.is_empty() {
        println!(
            "  {} No numeric metrics found to compare.",
            "!".yellow().bold()
        );
        return;
    }

    // Group comparisons by probe for readability.
    let mut by_probe: BTreeMap<&str, Vec<&AbMetricComparison>> = BTreeMap::new();
    for cmp in &result.metrics {
        by_probe.entry(&cmp.probe).or_default().push(cmp);
    }

    for (probe_name, comparisons) in &by_probe {
        println!(
            "\n  {} {}",
            "▸".white().bold(),
            probe_name.white().bold(),
        );

        let mut table = Table::new();
        table
            .load_preset(UTF8_FULL)
            .apply_modifier(UTF8_ROUND_CORNERS)
            .set_content_arrangement(ContentArrangement::Dynamic);

        table.set_header(vec![
            Cell::new("Metric"),
            Cell::new("A (mean +/- sd)"),
            Cell::new("B (mean +/- sd)"),
            Cell::new("Delta"),
            Cell::new("Delta %"),
            Cell::new("p-value"),
            Cell::new("Sig?"),
            Cell::new("Verdict"),
        ]);

        for cmp in comparisons {
            let a_str = format_mean_sd(cmp.a.mean, cmp.a.stddev, &cmp.unit);
            let b_str = format_mean_sd(cmp.b.mean, cmp.b.stddev, &cmp.unit);
            let delta_str = format_delta(cmp.delta, &cmp.unit);
            let pct_str = format!("{:+.1}%", cmp.delta_pct);
            let p_str = if cmp.p_value < 0.001 {
                "<0.001".to_string()
            } else {
                format!("{:.3}", cmp.p_value)
            };
            let sig_str = if cmp.significant { "yes" } else { "no" };

            let verdict_str = match cmp.direction {
                AbDirection::Better => "BETTER",
                AbDirection::Worse => "WORSE",
                AbDirection::Same => "same",
            };

            let row_color = match cmp.direction {
                AbDirection::Better => Some(TableColor::Green),
                AbDirection::Worse => Some(TableColor::Red),
                AbDirection::Same => None,
            };

            let verdict_cell = if let Some(color) = row_color {
                Cell::new(verdict_str).fg(color)
            } else {
                Cell::new(verdict_str)
            };

            let delta_cell = if let Some(color) = row_color {
                Cell::new(&delta_str).fg(color)
            } else {
                Cell::new(&delta_str)
            };

            let pct_cell = if let Some(color) = row_color {
                Cell::new(&pct_str).fg(color)
            } else {
                Cell::new(&pct_str)
            };

            table.add_row(vec![
                Cell::new(&cmp.metric),
                Cell::new(&a_str),
                Cell::new(&b_str),
                delta_cell,
                pct_cell,
                Cell::new(&p_str),
                Cell::new(sig_str),
                verdict_cell,
            ]);
        }

        println!("{table}");
    }

    // Summary
    println!("{}", "─".repeat(100).dimmed());
    println!();

    let improved_str = format!("{} improved", result.overall.improved).green().bold();
    let regressed_str = format!("{} regressed", result.overall.regressed).red().bold();
    let unchanged_str = format!("{} unchanged", result.overall.unchanged).dimmed();
    println!(
        "  {} {}, {}, {}",
        "Summary:".white().bold(),
        improved_str,
        regressed_str,
        unchanged_str,
    );

    let score_delta = result.overall.score_b_mean - result.overall.score_a_mean;
    let score_color = if score_delta > 2.0 {
        "green"
    } else if score_delta < -2.0 {
        "red"
    } else {
        "white"
    };

    let score_line = format!(
        "  {} A={:.1}  B={:.1}  (delta {:+.1})",
        "Overall Score:".white().bold(),
        result.overall.score_a_mean,
        result.overall.score_b_mean,
        score_delta,
    );

    match score_color {
        "green" => println!("{}", score_line.green()),
        "red" => println!("{}", score_line.red()),
        _ => println!("{}", score_line),
    }

    println!(
        "  {} p < 0.05 denotes statistical significance",
        "Note:".dimmed(),
    );
    println!();
}

/// Print A/B results as JSON to stdout.
pub fn print_ab_json(result: &AbResult) {
    if let Ok(json) = serde_json::to_string_pretty(result) {
        println!("{}", json);
    }
}

// ---------------------------------------------------------------------------
// Metric extraction helpers
// ---------------------------------------------------------------------------

type MetricKey = (String, String, String); // (probe_name, metric_name, unit)

fn extract_numeric_metrics(
    results: &[AnalysisResult],
) -> BTreeMap<MetricKey, Vec<f64>> {
    let mut map: BTreeMap<MetricKey, Vec<f64>> = BTreeMap::new();

    for result in results {
        for probe in &result.probes {
            if probe.error.is_some() {
                continue;
            }
            for metric in &probe.metrics {
                // Skip internal/hidden metrics.
                if metric.name.starts_with("__") {
                    continue;
                }
                if let MetricValue::Number(value) = &metric.value {
                    let key = (
                        probe.probe_name.clone(),
                        metric.name.clone(),
                        metric.unit.clone(),
                    );
                    map.entry(key).or_default().push(*value);
                }
            }
        }
    }

    map
}

// ---------------------------------------------------------------------------
// Descriptive statistics
// ---------------------------------------------------------------------------

fn compute_stats(values: &[f64]) -> AbStats {
    let n = values.len();
    assert!(n > 0, "compute_stats requires at least one value");

    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let mean = mean_of(values);
    let median = percentile_sorted(&sorted, 50.0);
    let p95 = percentile_sorted(&sorted, 95.0);
    let min = sorted[0];
    let max = sorted[n - 1];

    let variance = if n > 1 {
        values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n as f64 - 1.0)
    } else {
        0.0
    };
    let stddev = variance.sqrt();

    AbStats {
        mean,
        median,
        p95,
        stddev,
        min,
        max,
        values: values.to_vec(),
    }
}

fn mean_of(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.iter().sum::<f64>() / values.len() as f64
}

fn percentile_sorted(sorted: &[f64], pct: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let rank = (pct / 100.0) * (sorted.len() as f64 - 1.0);
    let lower = rank.floor() as usize;
    let upper = rank.ceil() as usize;
    let frac = rank - rank.floor();
    if upper >= sorted.len() {
        sorted[sorted.len() - 1]
    } else {
        sorted[lower] * (1.0 - frac) + sorted[upper] * frac
    }
}

// ---------------------------------------------------------------------------
// Welch's t-test
// ---------------------------------------------------------------------------

/// Perform Welch's t-test on two independent samples.
///
/// Returns `(t_statistic, degrees_of_freedom)`.
/// If either sample has fewer than 2 observations or zero variance, returns
/// `(0.0, 1.0)` as a safe fallback (p-value will be ~1.0).
fn welch_t_test(a: &[f64], b: &[f64]) -> (f64, f64) {
    let n_a = a.len() as f64;
    let n_b = b.len() as f64;

    if a.len() < 2 || b.len() < 2 {
        return (0.0, 1.0);
    }

    let mean_a = mean_of(a);
    let mean_b = mean_of(b);

    let var_a = a.iter().map(|v| (v - mean_a).powi(2)).sum::<f64>() / (n_a - 1.0);
    let var_b = b.iter().map(|v| (v - mean_b).powi(2)).sum::<f64>() / (n_b - 1.0);

    let se = var_a / n_a + var_b / n_b;

    if se < f64::EPSILON {
        // Zero variance on both sides -- samples are identical.
        return (0.0, (n_a + n_b - 2.0).max(1.0));
    }

    let t = (mean_a - mean_b) / se.sqrt();

    // Welch-Satterthwaite degrees of freedom
    let df_num = se.powi(2);
    let df_den = (var_a / n_a).powi(2) / (n_a - 1.0) + (var_b / n_b).powi(2) / (n_b - 1.0);

    let df = if df_den < f64::EPSILON {
        1.0
    } else {
        (df_num / df_den).max(1.0)
    };

    (t, df)
}

// ---------------------------------------------------------------------------
// t-distribution CDF (two-tailed p-value)
// ---------------------------------------------------------------------------

/// Approximate two-tailed p-value for a t-statistic with `df` degrees of
/// freedom. Uses the regularized incomplete beta function.
fn t_distribution_p_value(t: f64, df: f64) -> f64 {
    if !t.is_finite() || !df.is_finite() || df < 1.0 {
        return 1.0;
    }

    let x = df / (df + t * t);
    let p = regularized_incomplete_beta(df / 2.0, 0.5, x);

    // Two-tailed: p already represents 2 * (one-tail below |t|), since
    // I_x(a, b) gives the CDF evaluated at x.
    p.clamp(0.0, 1.0)
}

/// Regularized incomplete beta function I_x(a, b) using a continued-fraction
/// expansion (Lentz's algorithm). Good for the range of parameters we encounter
/// in t-tests with small to moderate sample sizes.
fn regularized_incomplete_beta(a: f64, b: f64, x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }

    // Use the symmetry relation if x > (a+1)/(a+b+2) for better convergence.
    if x > (a + 1.0) / (a + b + 2.0) {
        return 1.0 - regularized_incomplete_beta(b, a, 1.0 - x);
    }

    let ln_prefix = a * x.ln() + b * (1.0 - x).ln() - ln_beta(a, b) - a.ln();
    let prefix = ln_prefix.exp();

    // Continued fraction (Lentz's method)
    let max_iter = 200;
    let epsilon = 1e-14;
    let tiny = 1e-30;

    let mut c = 1.0;
    let mut d = 1.0 / (1.0 - (a + b) * x / (a + 1.0)).max(tiny);
    let mut h = d;

    for m in 1..=max_iter {
        let m_f = m as f64;

        // Even step: d_{2m}
        let numerator_even = m_f * (b - m_f) * x / ((a + 2.0 * m_f - 1.0) * (a + 2.0 * m_f));
        d = 1.0 / (1.0 + numerator_even * d).max(tiny);
        c = (1.0 + numerator_even / c).max(tiny);
        h *= d * c;

        // Odd step: d_{2m+1}
        let numerator_odd = -((a + m_f) * (a + b + m_f)) * x
            / ((a + 2.0 * m_f) * (a + 2.0 * m_f + 1.0));
        d = 1.0 / (1.0 + numerator_odd * d).max(tiny);
        c = (1.0 + numerator_odd / c).max(tiny);
        let delta = d * c;
        h *= delta;

        if (delta - 1.0).abs() < epsilon {
            break;
        }
    }

    (prefix * h).clamp(0.0, 1.0)
}

/// Natural log of the Beta function B(a, b) via the log-gamma function.
fn ln_beta(a: f64, b: f64) -> f64 {
    ln_gamma(a) + ln_gamma(b) - ln_gamma(a + b)
}

/// Lanczos approximation of the log-gamma function.
fn ln_gamma(x: f64) -> f64 {
    // Coefficients for g = 7, n = 9 (from numerical recipes / Lanczos)
    const COEFFICIENTS: [f64; 9] = [
        0.99999999999980993,
        676.5203681218851,
        -1259.1392167224028,
        771.32342877765313,
        -176.61502916214059,
        12.507343278686905,
        -0.13857109526572012,
        9.9843695780195716e-6,
        1.5056327351493116e-7,
    ];

    if x < 0.5 {
        // Reflection formula
        let ln_pi = PI.ln();
        return ln_pi - (PI * x).sin().ln() - ln_gamma(1.0 - x);
    }

    let x = x - 1.0;
    let mut a = COEFFICIENTS[0];
    let t = x + 7.5; // g + 0.5

    for (i, &coeff) in COEFFICIENTS.iter().enumerate().skip(1) {
        a += coeff / (x + i as f64);
    }

    0.5 * (2.0 * PI).ln() + (t).ln() * (x + 0.5) - t + a.ln()
}

// ---------------------------------------------------------------------------
// Direction determination
// ---------------------------------------------------------------------------

/// Decide if the delta represents an improvement, regression, or no change.
///
/// Uses `get_threshold` to find out whether lower or higher values are better
/// for the given metric. If no threshold is known, falls back to
/// lower-is-better (the common case for timing / size metrics).
fn determine_direction(metric_name: &str, delta: f64, significant: bool) -> AbDirection {
    if !significant {
        return AbDirection::Same;
    }

    let lower_is_better = get_threshold(metric_name)
        .map(|t| t.lower_is_better)
        .unwrap_or(true); // default: lower is better

    if delta.abs() < f64::EPSILON {
        AbDirection::Same
    } else if lower_is_better {
        // B < A means delta < 0 => improvement
        if delta < 0.0 {
            AbDirection::Better
        } else {
            AbDirection::Worse
        }
    } else {
        // Higher is better: B > A means delta > 0 => improvement
        if delta > 0.0 {
            AbDirection::Better
        } else {
            AbDirection::Worse
        }
    }
}

// ---------------------------------------------------------------------------
// Formatting helpers
// ---------------------------------------------------------------------------

fn format_mean_sd(mean: f64, stddev: f64, unit: &str) -> String {
    match unit {
        "ms" => format!(
            "{} +/- {}",
            format_duration_compact(mean),
            format_duration_compact(stddev),
        ),
        "bytes" => format!(
            "{} +/- {}",
            format_bytes_compact(mean),
            format_bytes_compact(stddev),
        ),
        _ => format!("{:.2} +/- {:.2}", mean, stddev),
    }
}

fn format_delta(delta: f64, unit: &str) -> String {
    let sign = if delta >= 0.0 { "+" } else { "" };
    match unit {
        "ms" => format!("{}{}", sign, format_duration_compact(delta)),
        "bytes" => format!("{}{}", sign, format_bytes_compact(delta)),
        _ => format!("{}{:.2}", sign, delta),
    }
}

fn format_duration_compact(ms: f64) -> String {
    let abs = ms.abs();
    let sign = if ms < 0.0 { "-" } else { "" };
    if abs >= 1000.0 {
        format!("{}{:.2}s", sign, abs / 1000.0)
    } else {
        format!("{}{:.1}ms", sign, abs)
    }
}

fn format_bytes_compact(bytes: f64) -> String {
    let abs = bytes.abs();
    let sign = if bytes < 0.0 { "-" } else { "" };
    if abs >= 1_000_000.0 {
        format!("{}{:.1}MB", sign, abs / 1_000_000.0)
    } else if abs >= 1_000.0 {
        format!("{}{:.1}KB", sign, abs / 1_000.0)
    } else {
        format!("{}{:.0}B", sign, abs)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mean_of() {
        assert!((mean_of(&[1.0, 2.0, 3.0]) - 2.0).abs() < 1e-10);
        assert_eq!(mean_of(&[]), 0.0);
    }

    #[test]
    fn test_percentile() {
        let sorted = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        assert!((percentile_sorted(&sorted, 50.0) - 3.0).abs() < 1e-10);
        assert!((percentile_sorted(&sorted, 0.0) - 1.0).abs() < 1e-10);
        assert!((percentile_sorted(&sorted, 100.0) - 5.0).abs() < 1e-10);
    }

    #[test]
    fn test_compute_stats() {
        let vals = vec![10.0, 20.0, 30.0, 40.0, 50.0];
        let stats = compute_stats(&vals);
        assert!((stats.mean - 30.0).abs() < 1e-10);
        assert!((stats.median - 30.0).abs() < 1e-10);
        assert!((stats.min - 10.0).abs() < 1e-10);
        assert!((stats.max - 50.0).abs() < 1e-10);
    }

    #[test]
    fn test_welch_t_identical() {
        let a = vec![5.0, 5.0, 5.0, 5.0];
        let b = vec![5.0, 5.0, 5.0, 5.0];
        let (t, _df) = welch_t_test(&a, &b);
        assert!((t).abs() < 1e-10, "Identical samples should yield t=0");
    }

    #[test]
    fn test_welch_t_different() {
        let a = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        let b = vec![10.0, 11.0, 12.0, 13.0, 14.0];
        let (t, df) = welch_t_test(&a, &b);
        // Means are clearly separated, so |t| should be large.
        assert!(t.abs() > 5.0, "Well-separated samples should yield large |t|");
        assert!(df > 1.0);
    }

    #[test]
    fn test_p_value_identical() {
        let p = t_distribution_p_value(0.0, 10.0);
        assert!(
            (p - 1.0).abs() < 0.01,
            "t=0 should give p ~1.0, got {}",
            p
        );
    }

    #[test]
    fn test_p_value_large_t() {
        let p = t_distribution_p_value(10.0, 20.0);
        assert!(p < 0.001, "Very large |t| should give very small p, got {}", p);
    }

    #[test]
    fn test_direction_lower_is_better() {
        // LCP: lower is better. If B < A (delta < 0) => Better.
        assert_eq!(determine_direction("LCP", -100.0, true), AbDirection::Better);
        assert_eq!(determine_direction("LCP", 100.0, true), AbDirection::Worse);
        assert_eq!(determine_direction("LCP", -100.0, false), AbDirection::Same);
    }

    #[test]
    fn test_direction_higher_is_better() {
        // FPS: higher is better. If B > A (delta > 0) => Better.
        assert_eq!(determine_direction("FPS", 5.0, true), AbDirection::Better);
        assert_eq!(determine_direction("FPS", -5.0, true), AbDirection::Worse);
    }

    #[test]
    fn test_ln_gamma_known_values() {
        // Gamma(1) = 1, ln(1) = 0
        assert!((ln_gamma(1.0)).abs() < 1e-10);
        // Gamma(2) = 1, ln(1) = 0
        assert!((ln_gamma(2.0)).abs() < 1e-10);
        // Gamma(5) = 24, ln(24) ~ 3.178
        assert!((ln_gamma(5.0) - 24.0_f64.ln()).abs() < 1e-8);
    }
}
