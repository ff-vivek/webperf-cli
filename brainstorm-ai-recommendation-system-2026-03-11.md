# Brainstorm: AI-Enabled Recommendation System for WebPerf CLI
**Date**: 2026-03-11
**Type**: ideation + decision-making

## Central Question
How can we replace/augment the current static, rule-based recommendation system in webperf-cli with an AI-powered engine that generates contextual, prioritized, actionable performance improvement suggestions?

## Current System Analysis
The existing recommendation pipeline:
1. **Probes** hardcode recommendation strings per metric (e.g., "Enable Brotli or gzip compression")
2. **Thresholds** (`thresholds.rs`) score metrics as Good/NeedsWork/Poor
3. **`collect_recommendations()`** maps score to priority (Poor=HIGH, NeedsWork=MED, Good=LOW)
4. **Impact text** is generic: "Significant improvement expected for {metric_name}"
5. **No cross-metric intelligence** — each recommendation is isolated, no understanding of relationships

### Limitations
- Recommendations are **static strings** — same advice regardless of context
- No understanding of **metric correlations** (e.g., high TTFB + no CDN = suggest CDN, not just "improve TTFB")
- No **site-type awareness** (Flutter app vs. e-commerce vs. blog)
- No **prioritization intelligence** (can't say "fix this FIRST because it's blocking these 3 others")
- **Impact estimates are vague** — "Significant improvement" vs. actual projected gains
- No **tech-stack-specific** advice (Flutter-specific, React-specific, etc.)

## Mind Map

```
                         ┌─── What? (Scope & Definition)
                         │    ├─ Local AI (embedded model in CLI)
                         │    ├─ Cloud AI (API call to Claude/GPT)
                         │    ├─ Hybrid (rule engine + AI synthesis)
                         │    ├─ Template-based with AI ranking
                         │    └─ RAG over performance knowledge base
                         │
                         ├─── Why? (Value Proposition)
                         │    ├─ Context-aware recommendations
                         │    ├─ Cross-metric correlation insights
                         │    ├─ Tech-stack-specific advice
                         │    ├─ Quantified impact predictions
                         │    └─ Natural language explanations
                         │
[AI RECOMMENDATION       ├─── How? (Implementation Approaches)
 SYSTEM]                 │    ├─ Approach 1: Claude API post-analysis
                         │    ├─ Approach 2: Local rule engine + AI synthesis
                         │    ├─ Approach 3: Embedded knowledge graph
                         │    ├─ Approach 4: RAG over web-perf best practices
                         │    └─ Approach 5: Fine-tuned small model (local)
                         │
                         ├─── Who? (Users & Personas)
                         │    ├─ Solo developer (wants quick wins)
                         │    ├─ DevOps/CI pipeline (wants pass/fail + fix)
                         │    ├─ Performance team (wants deep analysis)
                         │    ├─ Non-technical stakeholder (wants summary)
                         │    └─ Flutter specialist (wants framework-specific)
                         │
                         ├─── Constraints
                         │    ├─ CLI tool — must work offline option
                         │    ├─ Speed — can't add 30s to analysis
                         │    ├─ Cost — API calls cost money per run
                         │    ├─ Privacy — sending site data to AI
                         │    └─ Rust — limited ML ecosystem
                         │
                         └─── Wild Cards
                              ├─ AI generates actual code patches
                              ├─ Competitive analysis ("sites like yours...")
                              ├─ Automated fix PRs via GitHub API
                              ├─ Learning from user's history over time
                              └─ Community-sourced recommendation DB
```

## Deep Dives

### Deep Dive 1: Implementation Approaches (Ranked)

#### Approach A: Claude API Post-Analysis (Recommended)
```
┌─────────────────────────────────────────────────────────┐
│  Probes run → Collect all metrics → Build context prompt │
│  → Call Claude API → Parse structured recommendations   │
│  → Display with priority/impact/code examples           │
└─────────────────────────────────────────────────────────┘
```
**How it works:**
1. All probes run as normal, collecting raw metrics
2. Build a structured context prompt containing:
   - All metric values + scores
   - Detected tech stack (Flutter, React, etc.)
   - Site type heuristics (SPA, MPA, e-commerce, blog)
   - Waterfall data (bottleneck chain)
   - Historical data (if available)
3. Send to Claude API with a system prompt encoding web performance expertise
4. Parse structured JSON response: `[{priority, recommendation, impact_estimate, code_example, dependencies}]`
5. Display as enhanced recommendation table

**Pros:** Most intelligent, adapts to any context, no training needed
**Cons:** Requires API key, costs per run, adds ~3-5s latency, privacy concern
**Cost:** ~$0.01-0.03 per analysis (input ~2K tokens, output ~1K tokens)

#### Approach B: Hybrid Rule Engine + AI Synthesis
```
┌───────────────────────────────────────────────────────────┐
│  Rule engine generates candidate recommendations          │
│  → Cross-correlation engine detects patterns              │
│  → AI synthesizes top-5 with explanations (optional)     │
└───────────────────────────────────────────────────────────┘
```
**How it works:**
1. Enhanced rule engine with dependency graph:
   - "If TTFB > 500ms AND no CDN detected → CDN recommendation (blocks: FCP, LCP)"
   - "If unused JS > 500KB AND Flutter detected → tree-shaking + deferred imports"
2. Cross-metric correlation matrix identifies root causes
3. Optional AI call to synthesize natural-language explanation

**Pros:** Works offline, fast, deterministic, AI is optional enhancement
**Cons:** Still limited by rules we write, maintenance burden
**Best for:** Default mode with AI as opt-in `--ai` flag

#### Approach C: Knowledge Graph + Reasoning
```
Performance metrics → Map to knowledge graph nodes
→ Traverse dependency edges → Find root causes
→ Generate fix chains with estimated impact
```
**Pros:** Explainable, offline, fast
**Cons:** Complex to build, rigid

### Deep Dive 2: AI Prompt Architecture

**System Prompt Structure:**
```
You are a web performance expert. Analyze these metrics and provide
actionable recommendations.

CONTEXT:
- Tech Stack: {flutter|react|vanilla|...}
- Site Type: {spa|mpa|ecommerce|blog|...}
- Overall Score: {score}/100 ({grade})

METRICS BY PROBE:
{structured metric dump}

WATERFALL (top 10 slowest):
{waterfall entries}

HISTORY (last 5 runs):
{trend data}

OUTPUT FORMAT: JSON array of recommendations with:
- priority: "critical" | "high" | "medium" | "low"
- title: short actionable title
- explanation: why this matters, specific to THIS site
- impact_estimate: projected score improvement (e.g., "+5-10 points")
- implementation: step-by-step fix
- code_example: optional code snippet
- dependencies: other recommendations that should be done first
- effort: "quick-win" | "moderate" | "significant"
```

### Deep Dive 3: Architecture Decision — Where Does AI Fit?

```
Current Pipeline:
  Probes → Metrics → Threshold Scoring → Static Recs → Display

Proposed Pipeline (Hybrid):
  Probes → Metrics → Threshold Scoring ─┬─→ Rule-based Recs (default)
                                         │
                                         └─→ AI Analysis (--ai flag)
                                              ├─ Context builder
                                              ├─ Claude API call
                                              ├─ Response parser
                                              └─ Enhanced display
```

**New CLI flags:**
- `--ai` — Enable AI-powered recommendations (requires ANTHROPIC_API_KEY)
- `--ai-model <model>` — Choose model (default: claude-sonnet-4-6)
- `--ai-detail <level>` — brief | standard | comprehensive

## Discussion Log

### Current System Gaps Identified:
1. **No cross-metric reasoning** — "Your TTFB is 2s" and "No CDN detected" are separate recs; AI would say "Deploy a CDN to cut your 2s TTFB by ~60%, which will also improve FCP and LCP"
2. **No dependency ordering** — Recommendations don't know which fixes unblock others
3. **No effort estimation** — All recs look equal; some are 5-minute fixes, others are weeks
4. **No tech-stack awareness** — Same advice for Flutter canvas app as for traditional HTML site
5. **No quantified impact** — "Significant improvement" vs. "Expected +15 point score increase"

### Key Design Decisions:
1. **AI should be opt-in** (`--ai` flag) — keeps CLI fast and free by default
2. **Rule engine should be enhanced regardless** — cross-metric correlation is valuable without AI
3. **API key via env var** — `ANTHROPIC_API_KEY` or `WEBPERF_AI_KEY`
4. **Caching** — Cache AI responses for identical metric profiles (save cost on re-runs)
5. **Fallback** — If API fails, fall back to enhanced rule-based recs gracefully

## Synthesis

### Key Insights
1. **Hybrid approach wins** — Enhanced rule engine as default + Claude API as `--ai` opt-in gives best of both worlds
2. **Cross-metric correlation** is the highest-value improvement even without AI — build a dependency graph of metrics
3. **Tech-stack detection already exists** (Flutter probe) — leverage it to customize recommendations
4. **The prompt is the product** — A well-crafted system prompt with structured metrics makes Claude incredibly effective at performance analysis
5. **Cost is negligible** — ~$0.02/run with Sonnet, acceptable for the value delivered

### Decision Points
- [ ] Which Claude model? (Sonnet for speed/cost, Opus for depth)
- [ ] Should AI recs replace or supplement rule-based recs?
- [ ] How to handle privacy concerns (site URLs, metrics sent to API)?
- [ ] Should we support non-Anthropic models (OpenAI, local Ollama)?
- [ ] Cache strategy: by URL, by metric fingerprint, or TTL-based?

### Next Steps (Prioritized)
1. **[Quick Win] Enhanced Rule Engine** — Add cross-metric correlation rules and dependency ordering to existing system
2. **[Core] AI Recommendation Module** — New `src/ai_recs.rs` with:
   - Context builder (metrics → prompt)
   - Claude API client (anthropic SDK or raw HTTP)
   - Response parser (JSON → enhanced Recommendation structs)
   - Cache layer
3. **[Core] CLI Integration** — Add `--ai`, `--ai-model`, `--ai-detail` flags
4. **[Enhancement] Tech-stack-specific prompts** — Different system prompts for Flutter vs. React vs. vanilla
5. **[Enhancement] Fix dependency graph** — "Do this BEFORE that" ordering
6. **[Future] Automated fix generation** — AI generates actual config/code changes
