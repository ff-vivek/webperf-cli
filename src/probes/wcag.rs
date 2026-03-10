use crate::probes::Probe;
use crate::stability;
use crate::types::{MetricResult, MetricValue, ProbeResult, Score};
use crate::utils::metrics::{make_bool_metric, make_metric, make_text_metric};
use anyhow::Result;
use async_trait::async_trait;
use chromiumoxide::browser::{Browser, BrowserConfig};
use chromiumoxide::cdp::browser_protocol::page::AddScriptToEvaluateOnNewDocumentParams;
use futures::StreamExt;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// WCAG conformance levels
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WcagLevel {
    A,
    AA,
    AAA,
}

impl std::fmt::Display for WcagLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WcagLevel::A => write!(f, "A"),
            WcagLevel::AA => write!(f, "AA"),
            WcagLevel::AAA => write!(f, "AAA"),
        }
    }
}

// ---------------------------------------------------------------------------
// Probe
// ---------------------------------------------------------------------------

pub struct WcagProbe {
    level: WcagLevel,
}

impl WcagProbe {
    pub fn new(level: WcagLevel) -> Self {
        Self { level }
    }
}

#[async_trait]
impl Probe for WcagProbe {
    fn name(&self) -> &str {
        "WCAG Compliance"
    }
    fn category(&self) -> &str {
        "WCAG Compliance"
    }
    fn timeout_secs(&self) -> u64 {
        60
    }

    async fn run(&self, url: &str) -> Result<ProbeResult> {
        let start = Instant::now();
        let mut metrics: Vec<MetricResult> = Vec::new();

        // -----------------------------------------------------------------
        // Launch headless browser
        // -----------------------------------------------------------------
        let user_data = tempfile::tempdir()?;
        let (mut browser, mut handler) = Browser::launch(
            BrowserConfig::builder()
                .no_sandbox()
                .arg("--disable-gpu")
                .arg("--headless=new")
                .user_data_dir(user_data.path())
                .window_size(1920, 1080)
                .build()
                .map_err(|e| anyhow::anyhow!("{}", e))?,
        )
        .await?;

        let handle = tokio::spawn(async move {
            while let Some(_event) = handler.next().await {}
        });

        let page = browser.new_page("about:blank").await?;

        // Inject stability tracker before navigation
        page.execute(AddScriptToEvaluateOnNewDocumentParams::new(
            stability::STABILITY_TRACKER.to_string(),
        ))
        .await?;

        page.goto(url).await?;

        // Wait for the page to stabilise
        let _stability = stability::wait_for_stability(
            &page,
            Duration::from_secs(20),
            1500,
            self.name(),
            &start,
        )
        .await;

        // -----------------------------------------------------------------
        // 1. Contrast ratio (SC 1.4.3 / 1.4.6)
        // -----------------------------------------------------------------
        let contrast_js = r#"
        (() => {
            function luminance(r, g, b) {
                const [rs, gs, bs] = [r, g, b].map(c => {
                    c = c / 255;
                    return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
                });
                return 0.2126 * rs + 0.7152 * gs + 0.0722 * bs;
            }

            function parseColor(str) {
                const m = str.match(/rgba?\((\d+),\s*(\d+),\s*(\d+)/);
                if (!m) return null;
                return { r: +m[1], g: +m[2], b: +m[3] };
            }

            function isTransparent(c) {
                if (!c) return true;
                if (c === 'transparent' || c === 'rgba(0, 0, 0, 0)') return true;
                const m = c.match(/rgba\(\d+,\s*\d+,\s*\d+,\s*([\d.]+)\)/);
                return m && parseFloat(m[1]) === 0;
            }

            function effectiveBg(el) {
                let current = el;
                while (current && current !== document.documentElement) {
                    const bg = getComputedStyle(current).backgroundColor;
                    if (!isTransparent(bg)) return bg;
                    current = current.parentElement;
                }
                return 'rgb(255, 255, 255)';
            }

            function contrastRatio(l1, l2) {
                const lighter = Math.max(l1, l2);
                const darker  = Math.min(l1, l2);
                return (lighter + 0.05) / (darker + 0.05);
            }

            const selectors = 'p,span,a,h1,h2,h3,h4,h5,h6,li,td,th,label,button,figcaption,blockquote,cite,em,strong,small,b,i,u,mark,summary,dt,dd';
            const elements = document.querySelectorAll(selectors);

            let total = 0, passAA = 0, passAAA = 0;
            let worstRatio = Infinity, worstSelector = '';
            const failures = [];

            for (const el of elements) {
                const text = (el.textContent || '').trim();
                if (!text) continue;

                const style = getComputedStyle(el);
                if (style.display === 'none' || style.visibility === 'hidden' || style.opacity === '0') continue;

                const fg = parseColor(style.color);
                const bg = parseColor(effectiveBg(el));
                if (!fg || !bg) continue;

                total++;
                const fgL = luminance(fg.r, fg.g, fg.b);
                const bgL = luminance(bg.r, bg.g, bg.b);
                const ratio = contrastRatio(fgL, bgL);

                const fontSize = parseFloat(style.fontSize);
                const isBold = parseInt(style.fontWeight, 10) >= 700 || style.fontWeight === 'bold';
                const isLarge = fontSize >= 24 || (fontSize >= 18.66 && isBold);

                const aaThreshold  = isLarge ? 3   : 4.5;
                const aaaThreshold = isLarge ? 4.5 : 7;

                if (ratio >= aaThreshold)  passAA++;
                if (ratio >= aaaThreshold) passAAA++;

                if (ratio < worstRatio) {
                    worstRatio = ratio;
                    const tag = el.tagName.toLowerCase();
                    const id = el.id ? '#' + el.id : '';
                    const cls = el.className && typeof el.className === 'string'
                        ? '.' + el.className.trim().split(/\s+/).slice(0, 2).join('.')
                        : '';
                    worstSelector = tag + id + cls;
                }

                if (ratio < aaThreshold && failures.length < 5) {
                    failures.push({
                        selector: el.tagName.toLowerCase() + (el.id ? '#' + el.id : ''),
                        ratio: Math.round(ratio * 100) / 100,
                        required: aaThreshold
                    });
                }
            }

            return JSON.stringify({
                total,
                passAA,
                passAAA,
                worstRatio: worstRatio === Infinity ? null : Math.round(worstRatio * 100) / 100,
                worstSelector,
                failures
            });
        })()
        "#;

        if let Ok(result) = page.evaluate(contrast_js).await {
            if let Some(json_str) = result.value().and_then(|v| v.as_str()) {
                if let Ok(data) = serde_json::from_str::<serde_json::Value>(json_str) {
                    let total = data.get("total").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let pass_aa = data.get("passAA").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let pass_aaa = data.get("passAAA").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let worst = data.get("worstRatio").and_then(|v| v.as_f64());
                    let worst_sel = data
                        .get("worstSelector")
                        .and_then(|v| v.as_str())
                        .unwrap_or("N/A");

                    let aa_pct = if total > 0.0 { pass_aa / total * 100.0 } else { 100.0 };
                    let aaa_pct = if total > 0.0 { pass_aaa / total * 100.0 } else { 100.0 };

                    metrics.push(make_metric("Contrast: Elements Checked", total, "count"));

                    let aa_score = if aa_pct >= 100.0 {
                        Score::Good
                    } else if aa_pct >= 80.0 {
                        Score::NeedsWork
                    } else {
                        Score::Poor
                    };
                    metrics.push(MetricResult {
                        name: "1.4.3 Contrast (Minimum) — AA Pass Rate".to_string(),
                        value: MetricValue::Number(round2(aa_pct)),
                        unit: "%".to_string(),
                        score: aa_score,
                        recommendation: if aa_pct < 100.0 {
                            Some(format!(
                                "{} of {} text elements fail AA contrast (4.5:1). Increase foreground/background contrast.",
                                (total - pass_aa) as u32,
                                total as u32
                            ))
                        } else {
                            None
                        },
                    });

                    if self.level == WcagLevel::AAA {
                        let aaa_score = if aaa_pct >= 100.0 {
                            Score::Good
                        } else if aaa_pct >= 80.0 {
                            Score::NeedsWork
                        } else {
                            Score::Poor
                        };
                        metrics.push(MetricResult {
                            name: "1.4.6 Contrast (Enhanced) — AAA Pass Rate".to_string(),
                            value: MetricValue::Number(round2(aaa_pct)),
                            unit: "%".to_string(),
                            score: aaa_score,
                            recommendation: if aaa_pct < 100.0 {
                                Some(format!(
                                    "{} of {} text elements fail AAA contrast (7:1).",
                                    (total - pass_aaa) as u32,
                                    total as u32
                                ))
                            } else {
                                None
                            },
                        });
                    }

                    if let Some(wr) = worst {
                        metrics.push(make_text_metric(
                            "Contrast: Worst Ratio",
                            &format!("{}:1 on <{}>", wr, worst_sel),
                            if wr >= 4.5 {
                                Score::Good
                            } else if wr >= 3.0 {
                                Score::NeedsWork
                            } else {
                                Score::Poor
                            },
                            None,
                        ));
                    }
                }
            }
        }

        // -----------------------------------------------------------------
        // 2. Focus indicators (SC 2.4.7 Focus Visible)
        // -----------------------------------------------------------------
        let focus_js = r#"
        (async () => {
            const interactiveSelectors = 'a[href],button,input,select,textarea,[tabindex]:not([tabindex="-1"]),[role="button"],[role="link"],[role="tab"],[role="menuitem"]';
            const elements = Array.from(document.querySelectorAll(interactiveSelectors));

            let total = 0, noIndicator = 0;
            const problemElements = [];

            for (const el of elements.slice(0, 100)) {
                const style = getComputedStyle(el);
                if (style.display === 'none' || style.visibility === 'hidden') continue;
                total++;

                const beforeOutline = style.outline;
                const beforeBoxShadow = style.boxShadow;
                const beforeBorderColor = style.borderColor;

                el.focus({ preventScroll: true });
                await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));

                const afterStyle = getComputedStyle(el);
                const afterOutline = afterStyle.outline;
                const afterBoxShadow = afterStyle.boxShadow;
                const afterBorderColor = afterStyle.borderColor;

                const outlineChanged = beforeOutline !== afterOutline
                    && afterOutline !== 'none'
                    && afterOutline !== '0px none rgb(0, 0, 0)'
                    && !afterOutline.startsWith('0px');
                const shadowChanged = beforeBoxShadow !== afterBoxShadow
                    && afterBoxShadow !== 'none';
                const borderChanged = beforeBorderColor !== afterBorderColor;

                if (!outlineChanged && !shadowChanged && !borderChanged) {
                    noIndicator++;
                    if (problemElements.length < 5) {
                        const tag = el.tagName.toLowerCase();
                        const id = el.id ? '#' + el.id : '';
                        problemElements.push(tag + id);
                    }
                }

                el.blur();
            }

            return JSON.stringify({ total, noIndicator, problemElements });
        })()
        "#;

        if let Ok(result) = page.evaluate(focus_js).await {
            if let Some(json_str) = result.value().and_then(|v| v.as_str()) {
                if let Ok(data) = serde_json::from_str::<serde_json::Value>(json_str) {
                    let total = data.get("total").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let no_ind = data.get("noIndicator").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let problems: Vec<String> = data
                        .get("problemElements")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|v| v.as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default();

                    let pct = if total > 0.0 {
                        (total - no_ind) / total * 100.0
                    } else {
                        100.0
                    };

                    let score = if no_ind == 0.0 {
                        Score::Good
                    } else if pct >= 80.0 {
                        Score::NeedsWork
                    } else {
                        Score::Poor
                    };

                    metrics.push(MetricResult {
                        name: "2.4.7 Focus Visible — Pass Rate".to_string(),
                        value: MetricValue::Number(round2(pct)),
                        unit: "%".to_string(),
                        score: score.clone(),
                        recommendation: if no_ind > 0.0 {
                            Some(format!(
                                "{} of {} interactive elements have no visible focus indicator. Examples: {}. Add :focus-visible styles.",
                                no_ind as u32,
                                total as u32,
                                problems.join(", ")
                            ))
                        } else {
                            None
                        },
                    });

                    metrics.push(make_metric(
                        "Focus: Interactive Elements Checked",
                        total,
                        "count",
                    ));
                }
            }
        }

        // -----------------------------------------------------------------
        // 3. Motion / animation (SC 2.3.3 Animation from Interactions)
        // -----------------------------------------------------------------
        let motion_js = r#"
        (() => {
            const prefersReduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

            let animationCount = 0;
            let transitionCount = 0;
            let hasMotionMediaQuery = false;

            const sheets = document.styleSheets;
            try {
                for (const sheet of sheets) {
                    try {
                        const rules = sheet.cssRules || sheet.rules;
                        if (!rules) continue;
                        for (const rule of rules) {
                            if (rule.type === CSSRule.KEYFRAMES_RULE) animationCount++;
                            if (rule.type === CSSRule.MEDIA_RULE &&
                                rule.conditionText &&
                                rule.conditionText.includes('prefers-reduced-motion')) {
                                hasMotionMediaQuery = true;
                            }
                        }
                    } catch(e) { /* cross-origin */ }
                }
            } catch(e) {}

            const allEls = document.querySelectorAll('*');
            for (const el of Array.from(allEls).slice(0, 500)) {
                const style = getComputedStyle(el);
                if (style.animationName && style.animationName !== 'none') animationCount++;
                if (style.transitionProperty && style.transitionProperty !== 'all' && style.transitionProperty !== 'none') {
                    const dur = parseFloat(style.transitionDuration);
                    if (dur > 0) transitionCount++;
                }
            }

            return JSON.stringify({ prefersReduced, animationCount, transitionCount, hasMotionMediaQuery });
        })()
        "#;

        if let Ok(result) = page.evaluate(motion_js).await {
            if let Some(json_str) = result.value().and_then(|v| v.as_str()) {
                if let Ok(data) = serde_json::from_str::<serde_json::Value>(json_str) {
                    let anim_count = data.get("animationCount").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let trans_count = data.get("transitionCount").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let has_mq = data
                        .get("hasMotionMediaQuery")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);

                    let has_animations = anim_count > 0.0 || trans_count > 0.0;
                    let score = if !has_animations {
                        Score::Good
                    } else if has_mq {
                        Score::Good
                    } else {
                        Score::NeedsWork
                    };

                    metrics.push(make_text_metric(
                        "2.3.3 Animation from Interactions",
                        &format!(
                            "{} animations, {} transitions detected{}",
                            anim_count as u32,
                            trans_count as u32,
                            if has_mq {
                                " (prefers-reduced-motion respected)"
                            } else {
                                ""
                            }
                        ),
                        score,
                        if has_animations && !has_mq {
                            Some("Animations detected but no prefers-reduced-motion media query found. Add @media (prefers-reduced-motion: reduce) to disable or reduce animations.")
                        } else {
                            None
                        },
                    ));

                    metrics.push(make_bool_metric(
                        "2.3.3 prefers-reduced-motion Supported",
                        has_mq,
                        if has_mq || !has_animations {
                            Score::Good
                        } else {
                            Score::Poor
                        },
                        None,
                    ));
                }
            }
        }

        // -----------------------------------------------------------------
        // 4. Touch target sizes (SC 2.5.5 / 2.5.8)
        // -----------------------------------------------------------------
        let target_js = r#"
        (() => {
            const selectors = 'a[href],button,input:not([type="hidden"]),select,textarea,[role="button"],[onclick],[role="link"],[role="tab"],[role="menuitem"]';
            const elements = document.querySelectorAll(selectors);
            let total = 0, below44 = 0, below24 = 0;
            const tooSmall = [];

            for (const el of elements) {
                const style = getComputedStyle(el);
                if (style.display === 'none' || style.visibility === 'hidden') continue;

                const rect = el.getBoundingClientRect();
                if (rect.width === 0 && rect.height === 0) continue;
                total++;

                const w = rect.width;
                const h = rect.height;

                if (w < 44 || h < 44) {
                    below44++;
                    if (w < 24 || h < 24) below24++;
                    if (tooSmall.length < 5) {
                        const tag = el.tagName.toLowerCase();
                        const id = el.id ? '#' + el.id : '';
                        tooSmall.push({ selector: tag + id, width: Math.round(w), height: Math.round(h) });
                    }
                }
            }

            return JSON.stringify({ total, below44, below24, tooSmall });
        })()
        "#;

        if let Ok(result) = page.evaluate(target_js).await {
            if let Some(json_str) = result.value().and_then(|v| v.as_str()) {
                if let Ok(data) = serde_json::from_str::<serde_json::Value>(json_str) {
                    let total = data.get("total").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let below44 = data.get("below44").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let below24 = data.get("below24").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let examples: Vec<String> = data
                        .get("tooSmall")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|v| {
                                    let sel = v.get("selector")?.as_str()?;
                                    let w = v.get("width")?.as_f64()?;
                                    let h = v.get("height")?.as_f64()?;
                                    Some(format!("{} ({}x{}px)", sel, w as u32, h as u32))
                                })
                                .collect()
                        })
                        .unwrap_or_default();

                    let pct_ok = if total > 0.0 {
                        (total - below44) / total * 100.0
                    } else {
                        100.0
                    };

                    // SC 2.5.8 (AA in WCAG 2.2) — minimum 24x24
                    // SC 2.5.5 (AAA) — minimum 44x44
                    let aa_score = if below24 == 0.0 {
                        Score::Good
                    } else if below24 / total < 0.2 {
                        Score::NeedsWork
                    } else {
                        Score::Poor
                    };

                    metrics.push(make_metric("Touch Targets: Elements Checked", total, "count"));

                    metrics.push(MetricResult {
                        name: "2.5.8 Target Size (Minimum) — Below 24x24px".to_string(),
                        value: MetricValue::Number(below24),
                        unit: "count".to_string(),
                        score: aa_score,
                        recommendation: if below24 > 0.0 {
                            Some(format!(
                                "{} interactive elements are below 24x24px minimum. Examples: {}",
                                below24 as u32,
                                examples.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
                            ))
                        } else {
                            None
                        },
                    });

                    let aaa_score = if below44 == 0.0 {
                        Score::Good
                    } else if pct_ok >= 80.0 {
                        Score::NeedsWork
                    } else {
                        Score::Poor
                    };

                    metrics.push(MetricResult {
                        name: "2.5.5 Target Size (Enhanced) — Below 44x44px".to_string(),
                        value: MetricValue::Number(below44),
                        unit: "count".to_string(),
                        score: if self.level == WcagLevel::AAA {
                            aaa_score
                        } else {
                            // At AA level, 44px is aspirational, so soften scoring
                            if below44 == 0.0 { Score::Good } else { Score::NeedsWork }
                        },
                        recommendation: if below44 > 0.0 {
                            Some(format!(
                                "{} of {} interactive elements are below the 44x44px enhanced target. Increase padding or min-height/min-width.",
                                below44 as u32,
                                total as u32
                            ))
                        } else {
                            None
                        },
                    });
                }
            }
        }

        // -----------------------------------------------------------------
        // 5. ARIA role validation (SC 4.1.2 Name, Role, Value)
        // -----------------------------------------------------------------
        let aria_js = r#"
        (() => {
            const validRoles = new Set([
                'alert','alertdialog','application','article','banner','blockquote','button',
                'caption','cell','checkbox','code','columnheader','combobox','command',
                'comment','complementary','composite','contentinfo','definition','deletion',
                'dialog','directory','document','emphasis','feed','figure','form','generic',
                'grid','gridcell','group','heading','img','input','insertion','landmark',
                'link','list','listbox','listitem','log','main','mark','marquee','math',
                'menu','menubar','menuitem','menuitemcheckbox','menuitemradio','meter',
                'navigation','none','note','option','paragraph','presentation','progressbar',
                'radio','radiogroup','range','region','roletype','row','rowgroup','rowheader',
                'scrollbar','search','searchbox','section','sectionhead','select','separator',
                'slider','spinbutton','status','strong','structure','subscript','suggestion',
                'superscript','switch','tab','table','tablist','tabpanel','term','textbox',
                'time','timer','toolbar','tooltip','tree','treegrid','treeitem','widget','window'
            ]);

            const elements = document.querySelectorAll('[role]');
            let total = 0, invalid = 0;
            const invalidRoles = [];

            for (const el of elements) {
                total++;
                const role = (el.getAttribute('role') || '').trim().toLowerCase();
                if (!role) continue;

                // A role attribute can have multiple space-separated tokens
                for (const r of role.split(/\s+/)) {
                    if (!validRoles.has(r)) {
                        invalid++;
                        if (invalidRoles.length < 5) {
                            const tag = el.tagName.toLowerCase();
                            invalidRoles.push({ selector: tag, role: r });
                        }
                        break;
                    }
                }
            }

            // Check for required ARIA properties
            let missingRequired = 0;
            const requiredProps = {
                checkbox: ['aria-checked'],
                combobox: ['aria-expanded'],
                slider: ['aria-valuenow'],
                spinbutton: ['aria-valuenow'],
                scrollbar: ['aria-valuenow', 'aria-controls'],
                switch: ['aria-checked'],
                meter: ['aria-valuenow'],
                radio: ['aria-checked'],
                separator: [],
                tablist: [],
            };

            for (const el of elements) {
                const role = (el.getAttribute('role') || '').trim().toLowerCase();
                const props = requiredProps[role];
                if (!props || props.length === 0) continue;
                for (const prop of props) {
                    if (!el.hasAttribute(prop)) {
                        missingRequired++;
                        break;
                    }
                }
            }

            return JSON.stringify({ total, invalid, invalidRoles, missingRequired });
        })()
        "#;

        if let Ok(result) = page.evaluate(aria_js).await {
            if let Some(json_str) = result.value().and_then(|v| v.as_str()) {
                if let Ok(data) = serde_json::from_str::<serde_json::Value>(json_str) {
                    let total = data.get("total").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let invalid = data.get("invalid").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let missing_req = data
                        .get("missingRequired")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let bad_roles: Vec<String> = data
                        .get("invalidRoles")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|v| {
                                    let sel = v.get("selector")?.as_str()?;
                                    let role = v.get("role")?.as_str()?;
                                    Some(format!("<{} role=\"{}\">", sel, role))
                                })
                                .collect()
                        })
                        .unwrap_or_default();

                    metrics.push(make_metric("ARIA: Elements with role", total, "count"));

                    let role_score = if invalid == 0.0 {
                        Score::Good
                    } else {
                        Score::Poor
                    };
                    metrics.push(MetricResult {
                        name: "4.1.2 Name, Role, Value — Invalid Roles".to_string(),
                        value: MetricValue::Number(invalid),
                        unit: "count".to_string(),
                        score: role_score,
                        recommendation: if invalid > 0.0 {
                            Some(format!(
                                "{} invalid ARIA role(s) found: {}. Use valid WAI-ARIA role values.",
                                invalid as u32,
                                bad_roles.join(", ")
                            ))
                        } else {
                            None
                        },
                    });

                    let req_score = if missing_req == 0.0 {
                        Score::Good
                    } else {
                        Score::Poor
                    };
                    metrics.push(MetricResult {
                        name: "4.1.2 ARIA Required Properties Missing".to_string(),
                        value: MetricValue::Number(missing_req),
                        unit: "count".to_string(),
                        score: req_score,
                        recommendation: if missing_req > 0.0 {
                            Some(format!(
                                "{} element(s) with ARIA roles missing required properties (e.g., aria-checked for checkbox). Add required ARIA attributes.",
                                missing_req as u32
                            ))
                        } else {
                            None
                        },
                    });
                }
            }
        }

        // -----------------------------------------------------------------
        // 6. Auto-playing media (SC 1.4.2 Audio Control)
        // -----------------------------------------------------------------
        let media_js = r#"
        (() => {
            const audios = document.querySelectorAll('audio');
            const videos = document.querySelectorAll('video');
            let autoplaying = 0;
            let noControls = 0;
            const details = [];

            for (const el of [...audios, ...videos]) {
                const isAutoplay = el.autoplay || el.hasAttribute('autoplay');
                const isMuted = el.muted || el.hasAttribute('muted');
                const hasControls = el.controls || el.hasAttribute('controls');

                if (isAutoplay && !isMuted) {
                    autoplaying++;
                    details.push(el.tagName.toLowerCase() + (el.id ? '#' + el.id : '') + ' (unmuted autoplay)');
                }
                if (!hasControls) {
                    noControls++;
                }
            }

            // Also check for iframe-embedded players (YouTube, Vimeo, etc.)
            const iframes = document.querySelectorAll('iframe[src]');
            for (const iframe of iframes) {
                const src = (iframe.src || '').toLowerCase();
                if ((src.includes('youtube') || src.includes('vimeo') || src.includes('dailymotion'))
                    && src.includes('autoplay=1') && !src.includes('mute=1')) {
                    autoplaying++;
                    details.push('iframe: ' + src.split('?')[0].slice(0, 60));
                }
            }

            return JSON.stringify({ autoplaying, noControls, total: audios.length + videos.length, details });
        })()
        "#;

        if let Ok(result) = page.evaluate(media_js).await {
            if let Some(json_str) = result.value().and_then(|v| v.as_str()) {
                if let Ok(data) = serde_json::from_str::<serde_json::Value>(json_str) {
                    let autoplaying = data.get("autoplaying").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let no_controls = data.get("noControls").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let total = data.get("total").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let details: Vec<String> = data
                        .get("details")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|v| v.as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default();

                    if total > 0.0 || autoplaying > 0.0 {
                        let ap_score = if autoplaying == 0.0 {
                            Score::Good
                        } else {
                            Score::Poor
                        };

                        metrics.push(MetricResult {
                            name: "1.4.2 Audio Control — Auto-playing Media".to_string(),
                            value: MetricValue::Number(autoplaying),
                            unit: "count".to_string(),
                            score: ap_score,
                            recommendation: if autoplaying > 0.0 {
                                Some(format!(
                                    "Found {} auto-playing unmuted media element(s): {}. Auto-playing audio must be muted or have a mechanism to pause/stop. WCAG SC 1.4.2.",
                                    autoplaying as u32,
                                    details.join("; ")
                                ))
                            } else {
                                None
                            },
                        });

                        if no_controls > 0.0 {
                            metrics.push(MetricResult {
                                name: "1.4.2 Media Without Controls".to_string(),
                                value: MetricValue::Number(no_controls),
                                unit: "count".to_string(),
                                score: Score::Poor,
                                recommendation: Some(
                                    "Add the controls attribute to all <audio> and <video> elements so users can pause, stop, and adjust volume."
                                        .to_string(),
                                ),
                            });
                        }
                    } else {
                        metrics.push(make_text_metric(
                            "1.4.2 Audio Control",
                            "No media elements detected",
                            Score::Good,
                            None,
                        ));
                    }
                }
            }
        }

        // -----------------------------------------------------------------
        // 7. Color-only information conveyance (SC 1.4.1 Use of Color)
        // -----------------------------------------------------------------
        let color_only_js = r#"
        (() => {
            let issues = 0;
            const details = [];

            // Check links that rely solely on color (no underline, no border, no icon)
            const links = document.querySelectorAll('a[href]');
            let colorOnlyLinks = 0;
            for (const link of links) {
                const style = getComputedStyle(link);
                if (style.display === 'none' || style.visibility === 'hidden') continue;

                const hasUnderline = style.textDecorationLine.includes('underline');
                const hasBorder = parseFloat(style.borderBottomWidth) > 0
                    && style.borderBottomStyle !== 'none';
                const hasIcon = link.querySelector('svg, img, i, .icon, [class*="icon"]');
                const hasFontWeight = parseInt(style.fontWeight, 10) >= 700;

                if (!hasUnderline && !hasBorder && !hasIcon && !hasFontWeight) {
                    colorOnlyLinks++;
                    if (details.length < 3) {
                        const text = (link.textContent || '').trim().slice(0, 30);
                        details.push('link: "' + text + '"');
                    }
                }
            }

            if (colorOnlyLinks > 0) {
                issues += colorOnlyLinks;
            }

            // Check required form fields with no asterisk or icon — only color
            const requiredInputs = document.querySelectorAll('input[required], select[required], textarea[required]');
            let colorOnlyRequired = 0;
            for (const input of requiredInputs) {
                // Look for a visible label with an asterisk or (required) text
                const id = input.id;
                let labelEl = id ? document.querySelector('label[for="' + id + '"]') : null;
                if (!labelEl) labelEl = input.closest('label');
                if (labelEl) {
                    const labelText = labelEl.textContent || '';
                    if (!labelText.includes('*') && !labelText.toLowerCase().includes('required')) {
                        colorOnlyRequired++;
                    }
                }
            }
            if (colorOnlyRequired > 0) issues += colorOnlyRequired;

            // Check error messages — if class contains "error" but only color distinguishes it
            const errorEls = document.querySelectorAll('[class*="error"], [class*="danger"], [class*="invalid"]');
            let colorOnlyErrors = 0;
            for (const el of errorEls) {
                const style = getComputedStyle(el);
                if (style.display === 'none' || style.visibility === 'hidden') continue;
                const text = (el.textContent || '').trim();
                if (!text) continue;

                // If there is no icon, no border, and no font-weight change, it might be color-only
                const hasIcon = el.querySelector('svg, img, i, .icon, [class*="icon"], [aria-hidden]');
                const hasBorder = parseFloat(style.borderLeftWidth) > 2 || parseFloat(style.borderWidth) > 1;
                if (!hasIcon && !hasBorder) colorOnlyErrors++;
            }
            if (colorOnlyErrors > 0) issues += colorOnlyErrors;

            return JSON.stringify({
                issues,
                colorOnlyLinks,
                colorOnlyRequired,
                colorOnlyErrors,
                details
            });
        })()
        "#;

        if let Ok(result) = page.evaluate(color_only_js).await {
            if let Some(json_str) = result.value().and_then(|v| v.as_str()) {
                if let Ok(data) = serde_json::from_str::<serde_json::Value>(json_str) {
                    let issues = data.get("issues").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let col_links = data
                        .get("colorOnlyLinks")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let col_required = data
                        .get("colorOnlyRequired")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    let col_errors = data
                        .get("colorOnlyErrors")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);

                    let score = if issues == 0.0 {
                        Score::Good
                    } else if issues <= 3.0 {
                        Score::NeedsWork
                    } else {
                        Score::Poor
                    };

                    let mut parts = Vec::new();
                    if col_links > 0.0 {
                        parts.push(format!("{} color-only links", col_links as u32));
                    }
                    if col_required > 0.0 {
                        parts.push(format!(
                            "{} required fields without non-color indicator",
                            col_required as u32
                        ));
                    }
                    if col_errors > 0.0 {
                        parts.push(format!("{} color-only error messages", col_errors as u32));
                    }

                    let summary = if parts.is_empty() {
                        "No color-only information conveyance detected".to_string()
                    } else {
                        parts.join(", ")
                    };

                    metrics.push(make_text_metric(
                        "1.4.1 Use of Color",
                        &summary,
                        score,
                        if issues > 0.0 {
                            Some("Do not use color as the sole means of conveying information. Add text labels, icons, underlines, patterns, or other visual cues alongside color.")
                        } else {
                            None
                        },
                    ));
                }
            }
        }

        // -----------------------------------------------------------------
        // Build summary
        // -----------------------------------------------------------------
        let summary = build_summary(&self.level, &metrics);
        metrics.insert(
            0,
            make_text_metric("WCAG 2.1 Summary", &summary.text, summary.score, None),
        );

        // -----------------------------------------------------------------
        // Teardown
        // -----------------------------------------------------------------
        browser.close().await?;
        handle.abort();

        let duration_ms = start.elapsed().as_millis();
        Ok(ProbeResult {
            probe_name: self.name().to_string(),
            category: self.category().to_string(),
            metrics,
            duration_ms,
            error: None,
        })
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

struct Summary {
    text: String,
    score: Score,
}

/// Scan all metrics and tally pass / fail / needs-review to produce a one-line
/// summary such as:
///   "WCAG 2.1 AA: 12/15 criteria checked, 10 pass, 2 fail, 3 need review"
fn build_summary(level: &WcagLevel, metrics: &[MetricResult]) -> Summary {
    let mut checked: u32 = 0;
    let mut pass: u32 = 0;
    let mut fail: u32 = 0;
    let mut needs_review: u32 = 0;

    for m in metrics {
        // Only count criterion-level metrics (those starting with an SC number)
        let name = &m.name;
        if !name.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
            continue;
        }

        checked += 1;
        match m.score {
            Score::Good => pass += 1,
            Score::NeedsWork => needs_review += 1,
            Score::Poor => fail += 1,
        }
    }

    let overall = if fail == 0 && needs_review == 0 {
        Score::Good
    } else if fail == 0 {
        Score::NeedsWork
    } else {
        Score::Poor
    };

    Summary {
        text: format!(
            "WCAG 2.1 {}: {}/{} criteria checked, {} pass, {} fail, {} need review",
            level, checked, checked, pass, fail, needs_review
        ),
        score: overall,
    }
}
