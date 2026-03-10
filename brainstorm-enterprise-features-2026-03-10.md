# Brainstorm: Enterprise Features for WebPerf CLI
**Date**: 2026-03-10
**Type**: ideation / exploration

## Central Question
What enterprise-grade features should webperf-cli offer to make it valuable for large organizations, DevOps teams, and performance engineering workflows?

## Current State
WebPerf CLI v0.2.0 already has:
- 12 probes (Network, Browser, Resources, Server, CRP, Waterfall, Coverage, 3P, SEO, Accessibility, Flutter, Lighthouse)
- Smart stability detection for slow-loading apps
- Screenshot filmstrip capture
- Network throttling (slow3g, fast3g, 4g, cable)
- Watch mode (live dashboard)
- Historical tracking with sparklines
- Multi-page crawl mode
- HTML/JSON/text output
- Performance budgets (CI exit codes)
- Config file support (webperf.toml)
- Geographic region simulation (emulated via CDP, now with stability detection)
- Weighted scoring system

## Mind Map

```
                          ┌─── CI/CD Integration (PR comments, GitHub Actions, checks)
                          │
                          ├─── Team & Collaboration (dashboards, baselines, ownership)
                          │
  [ENTERPRISE WEBPERF]    ├─── Reporting (PDF, executive summaries, trend analytics)
                          │
                          ├─── Multi-Environment (staging vs prod, A/B deploy diffs)
                          │
                          ├─── Compliance (WCAG audits, SLA monitoring, audit trails)
                          │
                          ├─── Scale (distributed agents, cloud runners, parallel)
                          │
                          └─── Wild Cards (AI recommendations, competitive benchmarks,
                                          carbon footprint, RUM correlation)
```

---

## Deep Dive 1: Compliance & Governance

### 1.1 WCAG Compliance Auditing (Enhanced Accessibility)
**What**: Extend current 10-heuristic `AccessibilityProbe` into full WCAG 2.1/2.2 compliance auditor
**CLI**: `webperf https://example.com --wcag` (defaults AA) / `--wcag=aaa`
**Details**:
- Map findings to WCAG success criteria (e.g., "1.1.1 Non-text Content")
- Conformance level reporting (A/AA/AAA)
- CDP-based dynamic checks: `getComputedStyle` for actual contrast ratios
- Structured violations report with remediation links
- Output: "WCAG 2.1 AA: 28/35 criteria passed, 4 failed, 3 need manual review"
**Effort**: Large
**Dependencies**: None

### 1.2 Performance Budgets with Policy Enforcement
**What**: Extend `--budget` (single score) into granular per-metric budgets with severity
**CLI**: `webperf https://example.com --budget-file budgets.toml --budget-strict`
**Config**:
```toml
[budgets]
overall_score = 80
lcp_ms = 2500
js_bundle_bytes = 200000
third_party_count = 5
[budgets.severity]
lcp_ms = "critical"        # Fails CI
js_bundle_bytes = "warning" # Warns only
```
**Details**:
- `BudgetConfig` with `HashMap<String, BudgetRule>` (threshold, operator, severity)
- Post-analysis evaluation: `budget::evaluate(analysis, config) -> Vec<BudgetViolation>`
- Exit code 1 on critical violations; JSON includes `budget_violations` array
**Effort**: Small
**Dependencies**: None

### 1.3 Audit Trail & Compliance Reporting
**What**: Timestamped audit records with environment metadata and tamper detection
**CLI**: `webperf https://example.com --audit [--audit-dir ./audits]`
**Subcommands**: `webperf audit list`, `webperf audit export --format sarif`
**Details**:
- `AuditRecord`: extends `AnalysisResult` with run_id (uuid), runner metadata (user, hostname, CI job ID), environment info, SHA-256 result hash
- Storage: `~/.webperf/audits/<domain>/<run_id>.json`
- SARIF output for GitHub Security tab integration
- Compliance HTML report: violations + timestamps + runner info + PASS/FAIL status
- Auto-detect CI: `GITHUB_ACTIONS`, `GITLAB_CI`, `JENKINS_URL`, etc.
**Effort**: Medium
**Dependencies**: Feature 1.2 (budget violations feed into reports)

### 1.4 SLA Monitoring & Alerting
**What**: Define SLAs over sliding windows, alert on breach
**CLI**: `webperf https://example.com --sla sla.toml --alert-webhook https://hooks.slack.com/...`
**Config**:
```toml
[[sla]]
metric = "LCP"
target = 2500
aggregation = "p95"
window = 10    # last 10 runs
severity = "critical"
```
**Details**:
- `sla::check(rules, history_entries) -> Vec<SlaViolation>`
- Computes aggregations (p50/p95/avg/min) over history window
- Webhook alerting via reqwest (Slack, Teams, custom)
- `webperf sla check` subcommand for checking without running new analysis
**Effort**: Medium
**Dependencies**: Enriched history (needs per-metric data, not just scores)

### 1.5 Team/Project Tags
**What**: Tag runs with project, team, owner metadata for filtering
**CLI**: `webperf https://example.com --tag team=frontend --tag project=checkout`
**Details**:
- Repeatable `--tag key=value` CLI arg
- Stored in `HistoryEntry` and `AuditRecord`
- Filter history: `webperf history --filter team=frontend`
- Default tags in `webperf.toml`: `tags = { team = "platform" }`
**Effort**: Small
**Dependencies**: None

---

## Deep Dive 2: Multi-Environment Testing

### 2.1 Environment-Aware Configuration & Profiles
**What**: Named environment profiles with URL + settings
**CLI**: `webperf --env staging` / `webperf --env staging --env production --compare`
**Config**:
```toml
[environments.staging]
url = "https://staging.example.com"
budget = 75
throttle = "4g"
tags = { env = "staging" }

[environments.production]
url = "https://www.example.com"
budget = 80
throttle = "cable"
```
**Effort**: Small
**Dependencies**: None (foundation for all other multi-env features)

### 2.2 Baseline Management (Golden Baselines)
**What**: Lock a run as "golden baseline", compare future runs against it
**CLI**:
```
webperf https://example.com --save-baseline production-v2.1
webperf https://example.com --baseline production-v2.1
webperf baseline list / show / delete
```
**Details**:
- Baselines stored as `~/.webperf/baselines/<name>.json` (full AnalysisResult)
- `baseline::diff(baseline, current) -> BaselineDiff` with per-metric deltas
- Color-coded comparison table (green=improvement, red=regression)
- JSON output includes `baseline_comparison` object
**Effort**: Medium
**Dependencies**: Feature 2.1

### 2.3 Environment Comparison Reports (Diff Reports)
**What**: Run against two URLs/environments, produce side-by-side diff
**CLI**:
```
webperf compare https://staging.example.com https://www.example.com
webperf compare --env staging --env production --format html
webperf compare --env staging --env production --fail-on-regression
```
**Details**:
- `ComparisonResult`: left + right analysis results + per-metric diffs
- `MetricDiff`: delta, delta_pct, direction (Better/Worse/Same) using threshold directionality
- `--fail-on-regression` exits 1 if any metric regresses >10%
- Side-by-side text/HTML rendering
**Effort**: Medium
**Dependencies**: Feature 2.1, 2.2

### 2.4 Deploy-Triggered CI Integration
**What**: CI-optimized mode with baseline comparison, PR comments, platform annotations
**CLI**:
```
webperf https://example.com --save-baseline pre-deploy-$(git rev-parse --short HEAD)
webperf https://example.com --baseline pre-deploy-abc1234 --ci github --pr-comment
```
**Details**:
- `--ci github`: `::error::` / `::warning::` annotations + `$GITHUB_STEP_SUMMARY`
- `--ci gitlab`: GitLab performance report JSON (merge request widget)
- `--ci generic`: JUnit XML (universal CI support)
- `--pr-comment`: GitHub API post with markdown perf diff table (needs GITHUB_TOKEN)
**Effort**: Large
**Dependencies**: Features 2.2, 2.3

### 2.5 A/B Deployment Comparison (Statistical)
**What**: Run N iterations against two URLs, statistical significance testing
**CLI**: `webperf ab https://blue.example.com https://green.example.com --iterations 5`
**Details**:
- Per-metric statistics: mean, median, p95, stddev
- Welch's t-test for significance
- Output: "LCP: A=2100ms +/-200ms, B=2800ms +/-150ms, diff=+700ms (p<0.05, SIGNIFICANT)"
**Effort**: Large
**Dependencies**: Features 2.1, 2.3

---

## Prioritization Matrix

| Priority | Feature | Value | Effort | Quick Win? |
|----------|---------|-------|--------|-----------|
| **1** | 1.2 Performance Budgets | Very High | Small | YES |
| **2** | 2.1 Environment Profiles | High | Small | YES |
| **3** | 1.5 Team/Project Tags | Medium | Small | YES |
| **4** | 2.2 Baseline Management | Very High | Medium | |
| **5** | 2.3 Comparison Reports | Very High | Medium | |
| **6** | 1.3 Audit Trail | High | Medium | |
| **7** | 2.4 Deploy-Triggered CI | Very High | Large | |
| **8** | 1.4 SLA Monitoring | High | Medium | |
| **9** | 1.1 WCAG Compliance | High | Large | |
| **10** | 2.5 A/B Comparison | Medium | Large | |

## Architectural Prerequisite: Subcommands

Features 1.3, 2.2, 2.3, 2.4, 2.5 need subcommands. Refactor clap to:
```
webperf [url]                    # Default: analyze (backwards compatible)
webperf compare [url1] [url2]   # Diff reports
webperf baseline list|show|delete
webperf audit list|export
webperf sla check
webperf ab [url1] [url2]
```

Also: extract `run_single_analysis()` from main.rs to shared `analyze.rs` module.

---

## Discussion Log

### Session: 2026-03-10
- User selected **Compliance & Governance** and **Multi-Environment** for deep dive
- Also requested fixing any simulated/stub functions
- Exploration found only `geo.rs` was simulated (fixed 6s sleep, observers injected after navigation)
- **Fixed**: geo.rs now uses smart stability detection, `AddScriptToEvaluateOnNewDocument` for observers, modern Navigation Timing API, screenshot filmstrip support, and collects FCP/LCP/CLS/TBT/Long Tasks properly

## Synthesis

### Key Insights
1. **Three quick wins** (budgets, env profiles, tags) are all Small effort and unlock the entire enterprise story
2. **Baseline + Compare** are the core enterprise value — "did this deploy make things worse?"
3. **CI integration** (PR comments) is the highest single-value feature but depends on baseline + compare
4. **Subcommand refactor** is a prerequisite for 6 of the 10 features — do it early
5. **Only geo.rs was truly simulated** — the rest of the codebase is doing real measurement

### Decision Points
- Open-source vs paid enterprise tier?
- SaaS dashboard vs CLI-only?
- WCAG: build from scratch or integrate axe-core via CDP?

### Next Steps (Recommended Sprint Plan)
1. **Sprint 1 (Foundations)**: Budgets (1.2), Env Profiles (2.1), Tags (1.5), Subcommand refactor
2. **Sprint 2 (Core Enterprise)**: Baseline (2.2) + Compare (2.3)
3. **Sprint 3 (CI Pipeline)**: Audit Trail (1.3) + Deploy CI (2.4)
4. **Sprint 4 (Advanced)**: SLA (1.4), WCAG (1.1), A/B Testing (2.5)
