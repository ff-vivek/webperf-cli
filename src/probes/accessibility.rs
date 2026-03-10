use crate::probes::Probe;
use crate::types::{MetricResult, MetricValue, ProbeResult, Score};
use crate::utils::metrics::{make_bool_metric, make_metric_with_rec, make_text_metric};
use anyhow::Result;
use async_trait::async_trait;
use scraper::{Html, Selector};
use std::time::Instant;

pub struct AccessibilityProbe;

impl AccessibilityProbe {
    pub fn new() -> Self { Self }
}

#[async_trait]
impl Probe for AccessibilityProbe {
    fn name(&self) -> &str { "Accessibility" }
    fn category(&self) -> &str { "Accessibility (a11y)" }

    async fn run(&self, url: &str) -> Result<ProbeResult> {
        let start = Instant::now();

        let client = reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .timeout(std::time::Duration::from_secs(15))
            .build()?;

        let resp = client.get(url).send().await?;
        let html_text = resp.text().await?;
        let document = Html::parse_document(&html_text);

        let mut metrics = Vec::new();

        // 1. Image Alt Text
        check_image_alt(&document, &mut metrics);

        // 2. Form Labels
        check_form_labels(&document, &mut metrics);

        // 3. ARIA Landmarks
        check_aria_landmarks(&document, &mut metrics);

        // 4. Heading Hierarchy
        check_heading_hierarchy(&document, &mut metrics);

        // 5. Color Contrast Indicators
        check_color_contrast(&document, &mut metrics);

        // 6. Keyboard Navigation
        check_keyboard_navigation(&document, &mut metrics);

        // 7. Language Attribute
        check_language(&document, &mut metrics);

        // 8. Focus Indicators
        check_focus_indicators(&document, &html_text, &mut metrics);

        // 9. Link Text Quality
        check_link_text_quality(&document, &mut metrics);

        // 10. ARIA Attributes
        check_aria_attributes(&document, &mut metrics);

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

/// 1. Image Alt Text analysis
fn check_image_alt(document: &Html, metrics: &mut Vec<MetricResult>) {
    let img_sel = Selector::parse("img").unwrap();
    let mut total_images = 0u32;
    let mut missing_alt = 0u32;

    for el in document.select(&img_sel) {
        total_images += 1;
        let has_alt = el.value().attr("alt").is_some();
        if !has_alt {
            missing_alt += 1;
        }
    }

    let alt_pct = if total_images > 0 {
        ((total_images - missing_alt) as f64 / total_images as f64) * 100.0
    } else {
        100.0
    };

    metrics.push(MetricResult {
        name: "Images Total".to_string(),
        value: MetricValue::Number(total_images as f64),
        unit: "count".to_string(),
        score: Score::Good,
        recommendation: None,
    });

    let alt_score = if total_images == 0 {
        Score::Good
    } else if alt_pct >= 100.0 {
        Score::Good
    } else if alt_pct >= 50.0 {
        Score::NeedsWork
    } else {
        Score::Poor
    };

    metrics.push(MetricResult {
        name: "Images Missing Alt".to_string(),
        value: MetricValue::Number(missing_alt as f64),
        unit: "count".to_string(),
        score: alt_score.clone(),
        recommendation: if missing_alt > 0 {
            Some(format!(
                "Add descriptive alt attributes to all {} images missing them — essential for screen readers",
                missing_alt
            ))
        } else {
            None
        },
    });

    metrics.push(MetricResult {
        name: "Images with Alt Text".to_string(),
        value: MetricValue::Number(alt_pct),
        unit: "%".to_string(),
        score: alt_score,
        recommendation: None,
    });
}

/// 2. Form Labels analysis
fn check_form_labels(document: &Html, metrics: &mut Vec<MetricResult>) {
    let input_sel = Selector::parse("input:not([type='hidden']):not([type='submit']):not([type='button']):not([type='reset']):not([type='image'])").unwrap();
    let select_sel = Selector::parse("select").unwrap();
    let textarea_sel = Selector::parse("textarea").unwrap();
    let label_sel = Selector::parse("label[for]").unwrap();

    // Collect all label[for] targets
    let label_fors: Vec<String> = document
        .select(&label_sel)
        .filter_map(|el| el.value().attr("for").map(|s| s.to_string()))
        .collect();

    let mut total_inputs = 0u32;
    let mut missing_labels = 0u32;

    let check_element = |el: &scraper::ElementRef, total: &mut u32, missing: &mut u32| {
        *total += 1;
        let attrs = el.value();
        let id = attrs.attr("id").unwrap_or("");
        let has_label_for = !id.is_empty() && label_fors.contains(&id.to_string());
        let has_aria_label = attrs.attr("aria-label").is_some();
        let has_aria_labelledby = attrs.attr("aria-labelledby").is_some();
        let has_title = attrs.attr("title").is_some();

        // Check if wrapped in a <label> element
        // We approximate this by checking if any ancestor is a <label>
        // scraper doesn't have a direct parent check, so we check aria/label[for] primarily
        let is_labelled = has_label_for || has_aria_label || has_aria_labelledby || has_title;

        if !is_labelled {
            *missing += 1;
        }
    };

    for el in document.select(&input_sel) {
        check_element(&el, &mut total_inputs, &mut missing_labels);
    }
    for el in document.select(&select_sel) {
        check_element(&el, &mut total_inputs, &mut missing_labels);
    }
    for el in document.select(&textarea_sel) {
        check_element(&el, &mut total_inputs, &mut missing_labels);
    }

    metrics.push(MetricResult {
        name: "Form Inputs".to_string(),
        value: MetricValue::Number(total_inputs as f64),
        unit: "count".to_string(),
        score: Score::Good,
        recommendation: None,
    });

    let label_score = if total_inputs == 0 {
        Score::Good
    } else if missing_labels == 0 {
        Score::Good
    } else if (missing_labels as f64 / total_inputs as f64) < 0.5 {
        Score::NeedsWork
    } else {
        Score::Poor
    };

    metrics.push(MetricResult {
        name: "Inputs Missing Labels".to_string(),
        value: MetricValue::Number(missing_labels as f64),
        unit: "count".to_string(),
        score: label_score,
        recommendation: if missing_labels > 0 {
            Some("Associate labels with form inputs using <label for=\"id\">, aria-label, or aria-labelledby".to_string())
        } else {
            None
        },
    });
}

/// 3. ARIA Landmarks analysis
fn check_aria_landmarks(document: &Html, metrics: &mut Vec<MetricResult>) {
    let main_sel = Selector::parse("main, [role='main']").unwrap();
    let nav_sel = Selector::parse("nav, [role='navigation']").unwrap();
    let header_sel = Selector::parse("header, [role='banner']").unwrap();
    let footer_sel = Selector::parse("footer, [role='contentinfo']").unwrap();
    let role_sel = Selector::parse("[role]").unwrap();

    let has_main = document.select(&main_sel).next().is_some();
    let has_nav = document.select(&nav_sel).next().is_some();
    let has_header = document.select(&header_sel).next().is_some();
    let has_footer = document.select(&footer_sel).next().is_some();
    let role_count = document.select(&role_sel).count();

    let mut landmarks = Vec::new();
    if has_main { landmarks.push("main"); }
    if has_nav { landmarks.push("nav"); }
    if has_header { landmarks.push("banner/header"); }
    if has_footer { landmarks.push("contentinfo/footer"); }

    let landmark_score = if has_main && has_nav {
        Score::Good
    } else if has_main || has_nav {
        Score::NeedsWork
    } else {
        Score::Poor
    };

    let landmark_text = if landmarks.is_empty() {
        "None found".to_string()
    } else {
        landmarks.join(", ")
    };

    metrics.push(make_text_metric(
        "ARIA Landmarks",
        &landmark_text,
        landmark_score,
        if !has_main {
            Some("Add a <main> element or role=\"main\" to identify the primary content area")
        } else {
            None
        },
    ));

    metrics.push(MetricResult {
        name: "Elements with role Attribute".to_string(),
        value: MetricValue::Number(role_count as f64),
        unit: "count".to_string(),
        score: Score::Good,
        recommendation: None,
    });
}

/// 4. Heading Hierarchy analysis
fn check_heading_hierarchy(document: &Html, metrics: &mut Vec<MetricResult>) {
    let h1_sel = Selector::parse("h1").unwrap();
    let h2_sel = Selector::parse("h2").unwrap();
    let h3_sel = Selector::parse("h3").unwrap();
    let h4_sel = Selector::parse("h4").unwrap();
    let h5_sel = Selector::parse("h5").unwrap();
    let h6_sel = Selector::parse("h6").unwrap();

    let h1_count = document.select(&h1_sel).count();
    let h2_count = document.select(&h2_sel).count();
    let h3_count = document.select(&h3_sel).count();
    let h4_count = document.select(&h4_sel).count();
    let h5_count = document.select(&h5_sel).count();
    let h6_count = document.select(&h6_sel).count();

    let heading_counts = [h1_count, h2_count, h3_count, h4_count, h5_count, h6_count];

    // Check for skipped levels: if a heading level is used but the previous level is not
    let mut skipped_levels = Vec::new();
    let mut highest_used = 0;
    for (i, &count) in heading_counts.iter().enumerate() {
        if count > 0 {
            if highest_used > 0 && i > highest_used {
                // Check if any intermediate level is missing
                for gap in highest_used + 1..i {
                    if heading_counts[gap] == 0 {
                        skipped_levels.push(format!("H{}", gap + 1));
                    }
                }
            }
            highest_used = i;
        }
    }

    let h1_score = if h1_count == 1 {
        Score::Good
    } else if h1_count == 0 {
        Score::Poor
    } else {
        Score::NeedsWork
    };

    metrics.push(MetricResult {
        name: "H1 Count".to_string(),
        value: MetricValue::Number(h1_count as f64),
        unit: "count".to_string(),
        score: h1_score,
        recommendation: if h1_count == 0 {
            Some("Add exactly one <h1> element per page — it defines the main topic for search engines and screen readers".to_string())
        } else if h1_count > 1 {
            Some(format!("Found {} H1 elements — use exactly one <h1> per page for clear document structure", h1_count))
        } else {
            None
        },
    });

    let hierarchy_text = format!(
        "H1:{} H2:{} H3:{} H4:{} H5:{} H6:{}",
        h1_count, h2_count, h3_count, h4_count, h5_count, h6_count
    );

    let hierarchy_score = if skipped_levels.is_empty() {
        Score::Good
    } else {
        Score::NeedsWork
    };

    let hierarchy_rec = if !skipped_levels.is_empty() {
        Some(format!(
            "Skipped heading levels detected ({}). Use sequential heading levels (H1 > H2 > H3) for proper document outline",
            skipped_levels.join(", ")
        ))
    } else {
        None
    };
    metrics.push(make_text_metric(
        "Heading Hierarchy",
        &hierarchy_text,
        hierarchy_score,
        hierarchy_rec.as_deref(),
    ));
}

/// 5. Color Contrast Indicators
fn check_color_contrast(document: &Html, metrics: &mut Vec<MetricResult>) {
    let body_sel = Selector::parse("body").unwrap();
    let main_sel = Selector::parse("main").unwrap();

    let mut color_info = Vec::new();
    let mut can_determine = false;

    for sel in [&body_sel, &main_sel] {
        if let Some(el) = document.select(sel).next() {
            if let Some(style) = el.value().attr("style") {
                let style_lower = style.to_lowercase();
                if style_lower.contains("color:") || style_lower.contains("background") {
                    can_determine = true;
                    if style_lower.contains("color:") {
                        color_info.push("text color defined inline");
                    }
                    if style_lower.contains("background") {
                        color_info.push("background defined inline");
                    }
                }
            }
        }
    }

    let contrast_text = if can_determine {
        color_info.join(", ")
    } else {
        "Cannot determine from HTML alone — colors likely set in external CSS".to_string()
    };

    metrics.push(make_text_metric(
        "Color Contrast Indicators",
        &contrast_text,
        if can_determine { Score::NeedsWork } else { Score::NeedsWork },
        Some("Run a dedicated contrast checker (e.g., axe-core or Lighthouse) to verify WCAG 2.1 AA contrast ratios (4.5:1 for normal text, 3:1 for large text)"),
    ));
}

/// 6. Keyboard Navigation
fn check_keyboard_navigation(document: &Html, metrics: &mut Vec<MetricResult>) {
    let tabindex_sel = Selector::parse("[tabindex]").unwrap();
    let skip_link_sel = Selector::parse("a[href='#main'], a[href='#content'], a[href='#main-content'], a.skip-link, a.skip-to-content, a.skip-nav").unwrap();

    let mut total_tabindex = 0u32;
    let mut positive_tabindex = 0u32;

    for el in document.select(&tabindex_sel) {
        total_tabindex += 1;
        if let Some(val) = el.value().attr("tabindex") {
            if let Ok(n) = val.parse::<i32>() {
                if n > 0 {
                    positive_tabindex += 1;
                }
            }
        }
    }

    let has_skip_link = document.select(&skip_link_sel).next().is_some();

    metrics.push(MetricResult {
        name: "Tabindex Elements".to_string(),
        value: MetricValue::Number(total_tabindex as f64),
        unit: "count".to_string(),
        score: Score::Good,
        recommendation: None,
    });

    let positive_tab_score = if positive_tabindex == 0 {
        Score::Good
    } else {
        Score::Poor
    };

    metrics.push(MetricResult {
        name: "Positive Tabindex (anti-pattern)".to_string(),
        value: MetricValue::Number(positive_tabindex as f64),
        unit: "count".to_string(),
        score: positive_tab_score,
        recommendation: if positive_tabindex > 0 {
            Some(format!(
                "Remove positive tabindex values ({} found) — they override natural tab order and confuse keyboard users. Use tabindex=\"0\" or tabindex=\"-1\" instead",
                positive_tabindex
            ))
        } else {
            None
        },
    });

    metrics.push(make_bool_metric(
        "Skip-to-Content Link",
        has_skip_link,
        if has_skip_link { Score::Good } else { Score::NeedsWork },
        if !has_skip_link {
            Some("Add a skip-to-content link as the first focusable element so keyboard users can bypass navigation")
        } else {
            None
        },
    ));
}

/// 7. Language Attribute
fn check_language(document: &Html, metrics: &mut Vec<MetricResult>) {
    let html_sel = Selector::parse("html").unwrap();

    let lang = document
        .select(&html_sel)
        .next()
        .and_then(|el| el.value().attr("lang"))
        .map(|s| s.to_string());

    let has_lang = lang.is_some() && !lang.as_ref().unwrap().is_empty();

    let lang_text = if let Some(ref l) = lang {
        if l.is_empty() { "Empty lang attribute".to_string() } else { l.clone() }
    } else {
        "Missing".to_string()
    };

    metrics.push(make_text_metric(
        "HTML lang Attribute",
        &lang_text,
        if has_lang { Score::Good } else { Score::Poor },
        if !has_lang {
            Some("Add a lang attribute to <html> (e.g., <html lang=\"en\">) — required for screen readers and translation tools")
        } else {
            None
        },
    ));
}

/// 8. Focus Indicators
fn check_focus_indicators(document: &Html, _html_text: &str, metrics: &mut Vec<MetricResult>) {
    let style_sel = Selector::parse("[style]").unwrap();

    let mut outline_none_count = 0u32;

    for el in document.select(&style_sel) {
        if let Some(style) = el.value().attr("style") {
            let style_lower = style.to_lowercase().replace(' ', "");
            if style_lower.contains("outline:none") || style_lower.contains("outline:0") {
                outline_none_count += 1;
            }
        }
    }

    // Also check <style> blocks for outline:none on :focus
    let style_tag_sel = Selector::parse("style").unwrap();
    let mut css_outline_suppression = false;
    for el in document.select(&style_tag_sel) {
        let css_text = el.text().collect::<String>().to_lowercase();
        if css_text.contains(":focus") && (css_text.contains("outline:none") || css_text.contains("outline: none") || css_text.contains("outline:0") || css_text.contains("outline: 0")) {
            css_outline_suppression = true;
        }
    }

    let focus_score = if outline_none_count == 0 && !css_outline_suppression {
        Score::Good
    } else {
        Score::Poor
    };

    let focus_text = if outline_none_count > 0 && css_outline_suppression {
        format!("{} inline + CSS :focus suppression detected", outline_none_count)
    } else if outline_none_count > 0 {
        format!("{} elements with outline:none in inline style", outline_none_count)
    } else if css_outline_suppression {
        "CSS :focus outline suppression detected in <style> block".to_string()
    } else {
        "No outline suppression detected in inline styles".to_string()
    };

    metrics.push(make_text_metric(
        "Focus Indicator Suppression",
        &focus_text,
        focus_score,
        if outline_none_count > 0 || css_outline_suppression {
            Some("Never remove focus outlines without providing an alternative — keyboard users rely on visible focus indicators. Replace outline:none with a custom :focus-visible style")
        } else {
            None
        },
    ));
}

/// 9. Link Text Quality
fn check_link_text_quality(document: &Html, metrics: &mut Vec<MetricResult>) {
    let a_sel = Selector::parse("a").unwrap();

    let generic_phrases = [
        "click here", "read more", "here", "link", "more", "learn more",
        "this", "this link", "go", "see more", "details",
    ];

    let mut total_links = 0u32;
    let mut generic_text_links = 0u32;
    let mut empty_links = 0u32;

    for el in document.select(&a_sel) {
        total_links += 1;
        let text: String = el.text().collect::<String>().trim().to_lowercase();
        let has_aria_label = el.value().attr("aria-label").is_some();
        let has_img_child = Selector::parse("img")
            .ok()
            .map(|s| el.select(&s).next().is_some())
            .unwrap_or(false);

        if text.is_empty() && !has_aria_label && !has_img_child {
            empty_links += 1;
        } else if generic_phrases.contains(&text.as_str()) && !has_aria_label {
            generic_text_links += 1;
        }
    }

    metrics.push(MetricResult {
        name: "Total Links".to_string(),
        value: MetricValue::Number(total_links as f64),
        unit: "count".to_string(),
        score: Score::Good,
        recommendation: None,
    });

    let generic_score = if generic_text_links == 0 {
        Score::Good
    } else if generic_text_links <= 2 {
        Score::NeedsWork
    } else {
        Score::Poor
    };

    metrics.push(MetricResult {
        name: "Generic Link Text".to_string(),
        value: MetricValue::Number(generic_text_links as f64),
        unit: "count".to_string(),
        score: generic_score,
        recommendation: if generic_text_links > 0 {
            Some(format!(
                "Replace {} generic link(s) (\"click here\", \"read more\", etc.) with descriptive text that makes sense out of context",
                generic_text_links
            ))
        } else {
            None
        },
    });

    let empty_score = if empty_links == 0 {
        Score::Good
    } else {
        Score::Poor
    };

    metrics.push(MetricResult {
        name: "Empty Links".to_string(),
        value: MetricValue::Number(empty_links as f64),
        unit: "count".to_string(),
        score: empty_score,
        recommendation: if empty_links > 0 {
            Some(format!(
                "Fix {} empty link(s) — add visible text, aria-label, or an image with alt text so screen readers can announce the link purpose",
                empty_links
            ))
        } else {
            None
        },
    });
}

/// 10. ARIA Attributes
fn check_aria_attributes(document: &Html, metrics: &mut Vec<MetricResult>) {
    let role_sel = Selector::parse("[role]").unwrap();
    let aria_hidden_sel = Selector::parse("[aria-hidden='true']").unwrap();

    let aria_role_count = document.select(&role_sel).count();

    // Check for aria-hidden misuse on focusable elements
    let focusable_selectors = [
        "a[href]", "button", "input", "select", "textarea",
        "[tabindex]:not([tabindex='-1'])",
    ];

    let mut misused_aria_hidden = 0u32;

    for el in document.select(&aria_hidden_sel) {
        // Check if the aria-hidden element itself is focusable
        let tag = el.value().name();
        let has_href = el.value().attr("href").is_some();
        let tabindex = el.value().attr("tabindex");
        let is_focusable_tag = matches!(tag, "a" | "button" | "input" | "select" | "textarea");
        let has_positive_tabindex = tabindex
            .and_then(|v| v.parse::<i32>().ok())
            .map(|n| n >= 0)
            .unwrap_or(false);

        if (is_focusable_tag && (tag != "a" || has_href)) || has_positive_tabindex {
            misused_aria_hidden += 1;
            continue;
        }

        // Check if it contains focusable children
        for sel_str in &focusable_selectors {
            if let Ok(child_sel) = Selector::parse(sel_str) {
                if el.select(&child_sel).next().is_some() {
                    misused_aria_hidden += 1;
                    break;
                }
            }
        }
    }

    metrics.push(MetricResult {
        name: "ARIA Role Elements".to_string(),
        value: MetricValue::Number(aria_role_count as f64),
        unit: "count".to_string(),
        score: Score::Good,
        recommendation: None,
    });

    let misuse_score = if misused_aria_hidden == 0 {
        Score::Good
    } else {
        Score::Poor
    };

    metrics.push(MetricResult {
        name: "aria-hidden on Focusable".to_string(),
        value: MetricValue::Number(misused_aria_hidden as f64),
        unit: "count".to_string(),
        score: misuse_score,
        recommendation: if misused_aria_hidden > 0 {
            Some(format!(
                "Found {} element(s) with aria-hidden=\"true\" that are focusable or contain focusable children — this traps keyboard users. Remove aria-hidden or make the element non-focusable",
                misused_aria_hidden
            ))
        } else {
            None
        },
    });
}
