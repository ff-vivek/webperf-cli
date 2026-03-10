# WebPerf CLI — Feature Roadmap

**Current Version**: v0.2.0
**Last Updated**: 2026-03-10

---

## Current Capabilities

### 10 Parallel Probes

| Probe | Category | Status | Key Metrics |
|-------|----------|--------|-------------|
| Network | Network & Transfer | ✅ Done | TTFB, DNS, TCP, TLS, compression, HTTP version, security headers |
| Resource | Resources | ✅ Done | JS/CSS size & count, images (lazy/modern/srcset), fonts, preloads, DOM size, HTTP requests |
| Server | Server & Infrastructure | ✅ Done | Response time p50/p95, error rate, redirects, cache headers, ETag, CDN detection |
| Browser | Core Web Vitals & Runtime | ✅ Done | LCP, CLS, INP, FCP, FPS, memory, DOM nodes, long tasks, skeleton/shimmer detection |
| Critical Path | Critical Rendering Path | ✅ Done | Render-blocking JS/CSS, critical path depth, deferred/async/module scripts, inline critical CSS, DNS prefetch, preconnect |
| Waterfall | Network Waterfall | ✅ Done | Full resource timing via CDP, DNS/connect/TLS/wait/download breakdown, ASCII waterfall with color-coded segments |
| Coverage | Unused Code Detection | ✅ Done | JS + CSS coverage via CDP Profiler, total/used/unused bytes, largest unused script identification |
| Third-Party | Third-Party Analysis | ✅ Done | 3P domain categorization (analytics/ads/social), request count, size, blocking time, top 5 by impact |
| Geographic | Geographic Performance | ✅ Done | 10 region profiles, CDP network throttling, simulated TTFB/LCP/CLS/load times per region |
| Lighthouse | Lighthouse Comparison | ✅ Done | Lighthouse CLI integration, performance/a11y/best-practices/SEO scores, CWV correlation |

### CLI Features

| Feature | Status | Flag |
|---------|--------|------|
| Single URL analysis | ✅ Done | `webperf <url>` |
| JSON output | ✅ Done | `--json` |
| Selective probes | ✅ Done | `--probes network,browser` |
| Score budget / CI gate | ✅ Done | `--budget 80` (exit 1 if below) |
| Save to file | ✅ Done | `--output report.json` |
| Custom timeout | ✅ Done | `--timeout 60` |
| Multi-page crawl | ✅ Done | `--crawl --depth 2 --max-pages 5` |
| Auto https:// prefix | ✅ Done | `webperf example.com` |
| Geographic simulation | ✅ Done | `--region us-east,eu-west,ap-south` |
| Lighthouse correlation | ✅ Done | `--lighthouse` |
| Config file support | ✅ Done | `--config webperf.toml` or auto-detect |
| HTML report output | ✅ Done | `--format html --output report.html` |

### Architecture

| Feature | Status |
|---------|--------|
| Probe trait + registry | ✅ Done |
| Shared `make_metric` utility | ✅ Done |
| Event-driven orchestrator | ✅ Done |
| Real-time streaming renderer | ✅ Done |
| Isolated Chrome instances (tempfile) | ✅ Done |
| Timestamp + metadata on results | ✅ Done |
| Graceful degradation (Promise.allSettled pattern) | ✅ Done |

---

## Phase 1: Quick Wins (High Value, Low Effort)

| Feature | Status | Description |
|---------|--------|-------------|
| Probe trait + registry | ✅ Done | Replaced hardcoded spawn blocks with `Vec<Box<dyn Probe>>` loop |
| Deduplicate `make_metric` | ✅ Done | Shared `utils/metrics.rs` used by all probes |
| Config file (`webperf.toml`) | ✅ Done | TOML config for thresholds, default timeout, probe selection, device profiles, regions, lighthouse |
| HTML report output | ✅ Done | `--format html` generates a self-contained dark-themed HTML report |
| Exit code budget | ✅ Done | `--budget <score>` exits with code 1 for CI integration |
| Selective probe execution | ✅ Done | `--probes network,browser` runs only specified probes |

---

## Phase 2: Medium Effort, High Value

| Feature | Status | Description |
|---------|--------|-------------|
| Mobile emulation | ⬜ Todo | `--device mobile` — viewport 375x812, mobile UA, touch, DPR 3 |
| Network throttling | ✅ Done | `--throttle slow3g\|fast3g\|4g\|cable` via CDP Network.emulateNetworkConditions — applied to all CDP-based probes |
| Comparison mode | ⬜ Todo | `webperf a.com b.com --compare` — side-by-side table with deltas |
| SEO probe | ✅ Done | Title, description, viewport, OG/Twitter, structured data, robots.txt, sitemap, canonical, hreflang, headings, alt text, links |
| Accessibility probe | ✅ Done | Alt text, form labels, ARIA landmarks, heading hierarchy, lang, skip-to-content, focus indicators, link text quality |
| Weighted scoring | ✅ Done | CWV/Flutter = 3x, Network/Waterfall/CRP = 2x, Server/Coverage = 1.5x, others = 1x |
| Watch mode | ✅ Done | `--watch N` — clears screen, re-runs every N seconds, shows score trend from history |
| Historical tracking | ✅ Done | Auto-saves to `~/.webperf/history/<domain>/`, `--history` shows sparklines + trends |
| Flutter Web probe | ✅ Done | Auto-detected; canvas render time, renderer detection, WASM/font/bundle analysis (see Phase 3) |

---

## Phase 3: Ambitious / Long-Term

| Feature | Status | Description |
|---------|--------|-------------|
| Critical rendering path | ✅ Done | Detect render-blocking CSS/JS, critical path depth, inline CSS check |
| Network waterfall | ✅ Done | Full resource timing, ASCII waterfall with DNS/connect/TLS/wait/download segments |
| Unused code detection | ✅ Done | JS + CSS coverage via CDP Profiler, identifies largest unused bundles |
| Third-party impact | ✅ Done | Domain categorization, size/time/request analysis, top 5 ranking |
| Multi-page crawl | ✅ Done | `--crawl --depth N --max-pages N` with aggregated summary & common issues |
| Geographic simulation | ✅ Done | `--region us-east,eu-west,ap-south` with CDP network throttling per region (10 regions) |
| Lighthouse correlation | ✅ Done | `--lighthouse` runs Lighthouse CLI alongside, shows LH scores + CWV for comparison |

---

## Tech Stack

| Concern | Choice |
|---------|--------|
| Language | Rust (edition 2021) |
| Runtime | Tokio async |
| Browser automation | chromiumoxide (CDP) |
| HTTP client | reqwest (gzip/brotli/rustls) |
| HTML parsing | scraper (cheerio-like) |
| CLI framework | clap (derive) |
| Terminal UI | colored + comfy-table + indicatif |
| TLS inspection | rustls + tokio-rustls |
| Serialization | serde + serde_json |

---

## Project Structure

```
webperf-cli/
├── Cargo.toml
├── ROADMAP.md
├── src/
│   ├── main.rs              # CLI entry, arg parsing, routing, watch mode
│   ├── types.rs             # Core types: Probe, MetricResult, WaterfallEntry, CrawlResult
│   ├── orchestrator.rs      # Trait-based parallel probe runner with events
│   ├── renderer.rs          # Real-time terminal UI, summary table, waterfall, weighted scoring
│   ├── crawler.rs           # Multi-page crawl with link discovery + aggregation
│   ├── config.rs            # TOML config loader (webperf.toml)
│   ├── throttle.rs          # Network throttling profiles (slow3g/fast3g/4g/cable)
│   ├── history.rs           # Historical tracking with sparklines + trend analysis
│   ├── html_report.rs       # Self-contained HTML report generator
│   ├── probes/
│   │   ├── mod.rs           # Probe trait + default_probes() registry (12 probes)
│   │   ├── network.rs       # HTTP-level: TTFB, DNS, TLS, compression, security
│   │   ├── resource.rs      # HTML parsing: JS/CSS/images/fonts/preloads
│   │   ├── server.rs        # Multi-request: response time, cache, CDN, redirects
│   │   ├── browser.rs       # CDP: Core Web Vitals, FPS, memory, perceived perf
│   │   ├── critical_path.rs # Render-blocking analysis, defer/async detection
│   │   ├── waterfall.rs     # CDP resource timing → ASCII waterfall diagram
│   │   ├── coverage.rs      # CDP Profiler: JS/CSS usage coverage
│   │   ├── third_party.rs   # 3P domain analysis, categorization, impact ranking
│   │   ├── geo.rs           # Geographic simulation with 10 region profiles + CDP throttling
│   │   ├── lighthouse.rs    # Lighthouse CLI integration + score correlation
│   │   ├── flutter.rs       # Flutter Web: canvas detection, WASM/font/bundle analysis, auto-detect
│   │   ├── seo.rs           # SEO: title, meta, OG, Twitter, robots.txt, sitemap, hreflang
│   │   └── accessibility.rs # a11y: alt text, ARIA, headings, lang, focus, labels, links
│   └── utils/
│       ├── mod.rs
│       ├── metrics.rs       # Shared make_metric, score_from_threshold
│       ├── thresholds.rs    # Scoring thresholds for all metrics (70+ thresholds)
│       └── format.rs        # Byte/duration formatting
```
