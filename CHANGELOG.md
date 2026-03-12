# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.0] - 2026-03-12

### Added

- **Core probes**: Network, Browser (Core Web Vitals), Resource, Server, Critical Path, Waterfall, Coverage, Third-Party, SEO, Accessibility
- **WCAG compliance audit** with A/AA/AAA levels
- **Flutter Web probe** with auto-detection
- **Lighthouse integration** for side-by-side comparison
- **Geographic simulation** with configurable regions
- **Screenshot capture** at page lifecycle moments
- **HTML report generation** — self-contained, shareable reports
- **A/B comparison** between two URLs with configurable iterations
- **Performance budgets** — CI-friendly exit code when score drops below threshold
- **Crawl mode** — follow internal links and analyze multiple pages
- **Network throttling** — slow3g, fast3g, 4g, cable presets
- **Watch mode** — live dashboard with configurable interval
- **History tracking** — track performance trends over time
- **AI-powered recommendations** via Claude API
- **Rules engine** with built-in performance best-practice checks
- **Config file support** (`webperf.toml`)
- **macOS desktop app** built with Flutter (visual interface for analysis)
- **Homebrew formula** for easy installation
- **CI/CD workflows** — PR checks, release automation, Homebrew tap updates
