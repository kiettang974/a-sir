//! Goodnotes-ready vector PDF exporter with customizable paper sizes and templates
//! (Cornell Notes, Meeting Notes, Product Planning, Dot Grid, Graph Paper) plus vector SVG diagrams.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoodnotesPdfOptions {
    pub title: String,
    pub template: String,
    pub page_size: String,
    pub orientation: String,
    pub include_diagram: bool,
    pub diagram_template: String,
    pub blank_template: bool,
    #[serde(default)]
    pub include_context_images: bool,
    #[serde(default)]
    pub sync_to_icloud: bool,
}

#[derive(Debug, Clone)]
pub struct EmbeddedImage {
    pub stem: String,
    pub data_uri: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoodnotesPdfResult {
    pub pdf_path: PathBuf,
    pub icloud_path: Option<PathBuf>,
}

fn page_dimensions_mm(page_size: &str, orientation: &str) -> Result<(f32, f32), String> {
    let (w, h) = match page_size {
        "a4" => (210.0, 297.0),
        "a5" => (148.0, 210.0),
        "letter" => (215.9, 279.4),
        "ipad_11" => (166.8, 238.8),
        "ipad_13" => (206.4, 275.2),
        other => return Err(format!("Khổ giấy không hỗ trợ: {other}")),
    };
    match orientation {
        "portrait" => Ok((w, h)),
        "landscape" => Ok((h, w)),
        other => Err(format!("Hướng giấy không hỗ trợ: {other}")),
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn strip_html(s: &str) -> String {
    let with_nl = s
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n");
    let mut out = String::with_capacity(with_nl.len());
    let mut in_tag = false;
    for ch in with_nl.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.trim().to_owned()
}

fn wrap_svg_lines(text: &str, max_chars: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for raw in text.lines() {
        let mut cur = String::new();
        for w in raw.split_whitespace() {
            if cur.is_empty() {
                cur.push_str(w);
            } else if cur.chars().count() + 1 + w.chars().count() <= max_chars {
                cur.push(' ');
                cur.push_str(w);
            } else {
                lines.push(cur);
                cur = w.to_owned();
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn render_diagram_svg(diagram: &Value) -> String {
    let active_key = diagram.get("activeKey").and_then(Value::as_str);
    let source = active_key
        .and_then(|k| diagram.get("variants").and_then(|v| v.get(k)))
        .unwrap_or(diagram);
    let elements = source
        .get("veElements")
        .or_else(|| diagram.get("veElements"))
        .and_then(Value::as_array);
    let Some(elements) = elements else {
        return r#"<div class="empty-diagram">Chưa có node sơ đồ để hiển thị.</div>"#.into();
    };

    let mut shapes: Vec<(&str, &Value)> = Vec::new();
    let mut arrows: Vec<&Value> = Vec::new();
    for el in elements {
        let t = el.get("t").and_then(Value::as_str).unwrap_or("");
        if matches!(t, "box" | "diamond") {
            if let Some(id) = el.get("id").and_then(Value::as_str) {
                shapes.push((id, el));
            }
        } else if t == "arrow" {
            arrows.push(el);
        }
    }
    if shapes.is_empty() {
        return r#"<div class="empty-diagram">Chưa có node sơ đồ để hiển thị.</div>"#.into();
    }

    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for (_, s) in &shapes {
        let x = s.get("x").and_then(Value::as_f64).unwrap_or(0.0);
        let y = s.get("y").and_then(Value::as_f64).unwrap_or(0.0);
        let w = s.get("w").and_then(Value::as_f64).unwrap_or(180.0);
        let h = s.get("h").and_then(Value::as_f64).unwrap_or(60.0);
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x + w);
        max_y = max_y.max(y + h);
    }
    let pad = 36.0;
    min_x -= pad;
    min_y -= pad;
    let vb_w = (max_x + pad - min_x).max(300.0);
    let vb_h = (max_y + pad - min_y).max(200.0);

    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{min_x:.1} {min_y:.1} {vb_w:.1} {vb_h:.1}" class="diagram-svg" preserveAspectRatio="xMidYMid meet"><defs><marker id="gn-arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M 0 1 L 10 5 L 0 9 z" fill="#334155"/></marker></defs>"##
    );

    let find_shape = |id: &str| shapes.iter().find(|(sid, _)| *sid == id).map(|(_, v)| *v);
    for arr in arrows {
        let Some(src) = arr.get("from").and_then(Value::as_str).and_then(find_shape) else {
            continue;
        };
        let Some(dst) = arr.get("to").and_then(Value::as_str).and_then(find_shape) else {
            continue;
        };
        let (sx0, sy0) = (
            src.get("x").and_then(Value::as_f64).unwrap_or(0.0),
            src.get("y").and_then(Value::as_f64).unwrap_or(0.0),
        );
        let (sw, sh) = (
            src.get("w").and_then(Value::as_f64).unwrap_or(180.0),
            src.get("h").and_then(Value::as_f64).unwrap_or(60.0),
        );
        let (dx0, dy0) = (
            dst.get("x").and_then(Value::as_f64).unwrap_or(0.0),
            dst.get("y").and_then(Value::as_f64).unwrap_or(0.0),
        );
        let (dw, dh) = (
            dst.get("w").and_then(Value::as_f64).unwrap_or(180.0),
            dst.get("h").and_then(Value::as_f64).unwrap_or(60.0),
        );
        let (sx, sy, dx, dy) = (sx0 + sw / 2.0, sy0 + sh / 2.0, dx0 + dw / 2.0, dy0 + dh / 2.0);
        let (x1, y1, x2, y2) = if (dy - sy).abs() >= (dx - sx).abs() {
            if dy > sy {
                (sx, sy0 + sh, dx, dy0)
            } else {
                (sx, sy0, dx, dy0 + dh)
            }
        } else if dx > sx {
            (sx0 + sw, sy, dx0, dy)
        } else {
            (sx0, sy, dx0 + dw, dy)
        };
        svg.push_str(&format!(
            r##"<line x1="{x1:.1}" y1="{y1:.1}" x2="{x2:.1}" y2="{y2:.1}" stroke="#334155" stroke-width="1.8" marker-end="url(#gn-arrow)"/>"##
        ));
        if let Some(lbl) = arr.get("label").and_then(Value::as_str).filter(|l| !l.is_empty()) {
            let (mx, my) = ((x1 + x2) / 2.0, (y1 + y2) / 2.0 - 6.0);
            svg.push_str(&format!(
                r##"<text x="{mx:.1}" y="{my:.1}" text-anchor="middle" font-size="11" font-family="-apple-system, Helvetica Neue, Arial, sans-serif" fill="#475569">{}</text>"##,
                esc(lbl)
            ));
        }
    }

    for (_, s) in &shapes {
        let x = s.get("x").and_then(Value::as_f64).unwrap_or(0.0);
        let y = s.get("y").and_then(Value::as_f64).unwrap_or(0.0);
        let w = s.get("w").and_then(Value::as_f64).unwrap_or(180.0);
        let h = s.get("h").and_then(Value::as_f64).unwrap_or(60.0);
        let t = s.get("t").and_then(Value::as_str).unwrap_or("box");
        let is_warn = s.get("color").and_then(Value::as_str) == Some("warn")
            || s.get("dashed").and_then(Value::as_bool).unwrap_or(false);
        let (stroke, fill, dash) = if is_warn {
            ("#C2410C", "#FFF7ED", r#" stroke-dasharray="6 4""#)
        } else {
            ("#1E3A5F", "#FFFFFF", "")
        };
        let max_chars = if t == "diamond" {
            let (cx, cy) = (x + w / 2.0, y + h / 2.0);
            svg.push_str(&format!(
                r#"<polygon points="{cx:.1},{y:.1} {:.1},{cy:.1} {cx:.1},{:.1} {x:.1},{cy:.1}" fill="{fill}" stroke="{stroke}" stroke-width="1.8"{dash}/>"#,
                x + w,
                y + h
            ));
            ((w / 10.0) as usize).max(12)
        } else {
            svg.push_str(&format!(
                r#"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" rx="8" ry="8" fill="{fill}" stroke="{stroke}" stroke-width="1.8"{dash}/>"#
            ));
            ((w / 8.5) as usize).max(16)
        };
        let lines = wrap_svg_lines(s.get("text").and_then(Value::as_str).unwrap_or(""), max_chars);
        let cx = x + w / 2.0;
        let line_h = 15.0;
        let start_y = y + h / 2.0 - ((lines.len().saturating_sub(1)) as f64 * line_h) / 2.0 + 4.0;
        for (idx, ln) in lines.iter().enumerate() {
            let ly = start_y + idx as f64 * line_h;
            svg.push_str(&format!(
                r##"<text x="{cx:.1}" y="{ly:.1}" text-anchor="middle" font-size="12" font-weight="500" font-family="-apple-system, Helvetica Neue, Arial, sans-serif" fill="#0F172A">{}</text>"##,
                esc(ln)
            ));
        }
    }
    svg.push_str("</svg>");
    svg
}

fn arr_or_empty<'a>(val: Option<&'a Value>, key: &str) -> &'a [Value] {
    val.and_then(|v| v.get(key))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn str_field<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

fn inline_images_for_text(
    text: &str,
    images: &[EmbeddedImage],
    used: &mut HashSet<String>,
) -> String {
    if images.is_empty() || text.is_empty() {
        return String::new();
    }
    let lowered = text.to_lowercase();
    let mut figs = String::new();
    for img in images {
        let key = img.stem.to_lowercase();
        if !key.is_empty() && lowered.contains(&key) {
            used.insert(key);
            figs.push_str(&format!(
                r#"<figure class="inline-slide"><img src="{}" alt="{}"/><figcaption>{}</figcaption></figure>"#,
                img.data_uri,
                esc(&img.stem),
                esc(&img.stem),
            ));
        }
    }
    if figs.is_empty() {
        String::new()
    } else {
        format!(r#"<div class="inline-slide-row">{figs}</div>"#)
    }
}

fn build_remaining_images_pages(
    diagram_template: &str,
    title: &str,
    images: &[EmbeddedImage],
    used: &HashSet<String>,
) -> String {
    let remaining: Vec<&EmbeddedImage> = images
        .iter()
        .filter(|img| !used.contains(&img.stem.to_lowercase()))
        .collect();
    if remaining.is_empty() {
        return String::new();
    }
    let cls = if diagram_template == "graph_paper" {
        "page-graph"
    } else {
        "page-dot"
    };
    let mut out = String::new();
    let total_chunks = remaining.len().div_ceil(4);
    for (idx, chunk) in remaining.chunks(4).enumerate() {
        let suffix = if total_chunks > 1 {
            format!(" ({})", idx + 1)
        } else {
            String::new()
        };
        let cards: String = chunk
            .iter()
            .map(|img| {
                format!(
                    r#"<figure class="slide-card"><img src="{}" alt="{}"/><figcaption>{}</figcaption></figure>"#,
                    img.data_uri,
                    esc(&img.stem),
                    esc(&img.stem),
                )
            })
            .collect();
        out.push_str(&format!(
            r#"<section class="page {cls} page-break"><div class="grid-header"><div class="grid-title">Slide &amp; Hình ảnh đính kèm{suffix}: {}</div><div class="grid-date"></div></div><div class="slide-grid">{cards}</div><div class="handwrite-hint">Khu vực chú thích lên slide (Apple Pencil)</div></section>"#,
            esc(title)
        ));
    }
    out
}

fn build_note_page(
    opts: &GoodnotesPdfOptions,
    note: Option<&Value>,
    diagram: Option<&Value>,
    images: &[EmbeddedImage],
    used: &mut HashSet<String>,
) -> String {
    let blank = opts.blank_template;
    let discussion = if blank { &[] } else { arr_or_empty(note, "discussion") };
    let rows = if blank { &[] } else { arr_or_empty(note, "rows") };
    let actions = if blank { &[] } else { arr_or_empty(note, "actions") };
    let pending = if blank { &[] } else { arr_or_empty(note, "pending") };
    let title_disp = if blank { String::new() } else { esc(&opts.title) };

    match opts.template.as_str() {
        "cornell" => {
            let mut table_rows = String::new();
            for r in rows {
                let raw_t = str_field(r, "title");
                let t = esc(raw_t);
                let agreed_plain = strip_html(str_field(r, "agreed"));
                let agreed = esc(&agreed_plain).replace('\n', "<br>");
                let sub = str_field(r, "note").trim();
                let sub_html = if sub.is_empty() {
                    String::new()
                } else {
                    format!(r#"<div class="note-block-sub">Ghi chú: {}</div>"#, esc(sub))
                };
                let ref_text = format!("{raw_t} {agreed_plain} {sub}");
                let inline_img = inline_images_for_text(&ref_text, images, used);
                table_rows.push_str(&format!(
                    r#"<tr class="cornell-row"><td class="cornell-cue-cell"><div class="cue-item">• {t}</div></td><td class="cornell-note-cell"><div class="note-block"><div class="note-block-title">{t}</div><div class="note-block-body">{agreed}</div>{sub_html}{inline_img}</div></td></tr>"#
                ));
            }
            for p in pending {
                let pt = esc(p.get("row").map(|r| str_field(r, "title")).unwrap_or(""));
                let reason = esc(str_field(p, "reason"));
                table_rows.push_str(&format!(
                    r#"<tr class="cornell-row"><td class="cornell-cue-cell"><div class="cue-item cue-warn">? {pt}</div></td><td class="cornell-note-cell"><div class="note-block note-pending"><div class="note-block-title">[Chờ xác nhận] {pt}</div><div class="note-block-body">{reason}</div></div></td></tr>"#
                ));
            }
            if blank || table_rows.is_empty() {
                table_rows = r#"<tr class="cornell-row cornell-blank-row"><td class="cornell-cue-cell">&nbsp;</td><td class="cornell-note-cell">&nbsp;</td></tr>"#.into();
            }
            let mut summary = String::new();
            for d in discussion.iter().take(3) {
                let d_str = d.as_str().unwrap_or("");
                let d_low = d_str.to_lowercase();
                let already_used = images
                    .iter()
                    .any(|im| d_low.contains(&im.stem.to_lowercase()) && used.contains(&im.stem.to_lowercase()));
                let inline_img = if already_used {
                    String::new()
                } else {
                    inline_images_for_text(d_str, images, used)
                };
                summary.push_str(&format!("<li>{}{inline_img}</li>", esc(d_str)));
            }
            for a in actions.iter().take(4) {
                summary.push_str(&format!(
                    r#"<li><span class="chk">☐</span> <b>Action:</b> {}</li>"#,
                    esc(str_field(a, "task"))
                ));
            }
            let summary_ul = if summary.is_empty() {
                String::new()
            } else {
                format!(r#"<ul class="compact-list">{summary}</ul>"#)
            };
            format!(
                r#"<section class="page page-cornell">
                  <div class="cornell-header">
                    <div class="cornell-title">CORNELL NOTES</div>
                    <div class="cornell-meta"><span><b>TOPIC:</b> {title_disp}</span><span><b>DATE:</b></span></div>
                  </div>
                  <table class="cornell-table">
                    <thead><tr><th class="col-header" style="width:28%">CUES / QUESTIONS</th><th class="col-header" style="width:72%">NOTES</th></tr></thead>
                    <tbody>{table_rows}</tbody>
                  </table>
                  <div class="cornell-summary"><div class="col-header">SUMMARY &amp; ACTION ITEMS</div><div class="summary-body">{summary_ul}</div></div>
                </section>"#
            )
        }
        "meeting_notes" => {
            let agenda: String = discussion
                .iter()
                .map(|d| format!("<li>{}</li>", esc(d.as_str().unwrap_or(""))))
                .collect();
            let act_html: String = actions
                .iter()
                .map(|a| {
                    let owner = a.get("owner").and_then(Value::as_str).unwrap_or("");
                    let badge = if owner.is_empty() {
                        String::new()
                    } else {
                        format!(r#" <span class="tag">{}</span>"#, esc(owner))
                    };
                    format!(
                        r#"<li><span class="chk">☐</span> {}{badge}</li>"#,
                        esc(str_field(a, "task"))
                    )
                })
                .collect();
            let mut notes = String::new();
            for (idx, r) in rows.iter().enumerate() {
                let raw_t = str_field(r, "title");
                let agreed_plain = strip_html(str_field(r, "agreed"));
                let agreed = esc(&agreed_plain).replace('\n', "<br>");
                let ref_text = format!("{raw_t} {agreed_plain} {}", str_field(r, "note"));
                let inline_img = inline_images_for_text(&ref_text, images, used);
                notes.push_str(&format!(
                    r#"<div class="mn-row"><div class="mn-row-title">{}. {}</div><div class="mn-row-body">{agreed}</div>{inline_img}</div>"#,
                    idx + 1,
                    esc(raw_t)
                ));
            }
            if !pending.is_empty() {
                notes.push_str(r#"<div class="mn-section-label">Điểm chờ xác nhận</div>"#);
                for p in pending {
                    let pt = esc(p.get("row").map(|r| str_field(r, "title")).unwrap_or(""));
                    notes.push_str(&format!(
                        r#"<div class="mn-row mn-pending"><b>• {pt}:</b> {}</div>"#,
                        esc(str_field(p, "reason"))
                    ));
                }
            }
            let agenda_ul = if agenda.is_empty() { String::new() } else { format!(r#"<ul class="compact-list">{agenda}</ul>"#) };
            let act_ul = if act_html.is_empty() { String::new() } else { format!(r#"<ul class="compact-list no-bullet">{act_html}</ul>"#) };
            format!(
                r#"<section class="page page-meeting">
                  <div class="mn-topbar"><div class="mn-title">Meeting Notes</div><div class="mn-meta">{title_disp}</div></div>
                  <div class="mn-upper">
                    <div class="mn-box"><div class="mn-box-head">Agenda / Key Discussion</div><div class="mn-box-body">{agenda_ul}</div></div>
                    <div class="mn-box"><div class="mn-box-head">Action Items</div><div class="mn-box-body">{act_ul}</div></div>
                  </div>
                  <div class="mn-notes-box"><div class="mn-box-head">Notes &amp; Decisions</div><div class="mn-notes-body ruled-area">{notes}</div></div>
                </section>"#
            )
        }
        "product_planning" => {
            let desc: String = discussion
                .iter()
                .map(|d| format!("<li>{}</li>", esc(d.as_str().unwrap_or(""))))
                .collect();
            let mut check_items: Vec<String> = actions
                .iter()
                .map(|a| str_field(a, "task").to_owned())
                .collect();
            if check_items.is_empty() {
                check_items = rows.iter().map(|r| str_field(r, "title").to_owned()).collect();
            }
            let mut checklist = String::new();
            let shown = check_items.len().min(10);
            for item in check_items.iter().take(shown) {
                checklist.push_str(&format!(
                    r#"<div class="pp-check-row"><span class="pp-circle">○</span><span>{}</span></div>"#,
                    esc(item)
                ));
            }
            for _ in shown..8 {
                checklist.push_str(r#"<div class="pp-check-row"><span class="pp-circle">○</span><span>&nbsp;</span></div>"#);
            }
            let assumptions = if blank { &[] } else { arr_or_empty(diagram, "assumptions") };
            let assump_html: String = assumptions
                .iter()
                .take(4)
                .map(|a| format!("<li>{}</li>", esc(a.as_str().unwrap_or(""))))
                .collect();
            let mut notes = String::new();
            for r in rows.iter().take(4) {
                notes.push_str(&format!(
                    "<b>{}:</b> {}<br>",
                    esc(str_field(r, "title")),
                    esc(&strip_html(str_field(r, "agreed")))
                ));
            }
            for p in pending.iter().take(3) {
                let pt = esc(p.get("row").map(|r| str_field(r, "title")).unwrap_or(""));
                notes.push_str(&format!("<b>[Pending] {pt}:</b> {}<br>", esc(str_field(p, "reason"))));
            }
            let desc_ul = if desc.is_empty() { String::new() } else { format!(r#"<ul class="compact-list">{desc}</ul>"#) };
            let assump_ul = if assump_html.is_empty() { String::new() } else { format!(r#"<ul class="compact-list">{assump_html}</ul>"#) };
            format!(
                r#"<section class="page page-product">
                  <div class="pp-title">PRODUCT PLANNER</div>
                  <div class="pp-meta"><span><b>PROJECT / TOPIC:</b> {title_disp}</span><span><b>DATE:</b></span></div>
                  <div class="pp-mid">
                    <div class="pp-left">
                      <div class="pp-card"><div class="pp-card-head">DESCRIPTION &amp; CONTEXT</div><div class="pp-card-body">{desc_ul}</div></div>
                      <div class="pp-card"><div class="pp-card-head">KEY ASSUMPTIONS</div><div class="pp-card-body">{assump_ul}</div></div>
                    </div>
                    <div class="pp-right">
                      <div class="pp-card pp-checklist-card"><div class="pp-card-head">CHECKLIST / ACTIONS</div><div class="pp-card-body">{checklist}</div></div>
                    </div>
                  </div>
                  <div class="pp-card pp-notes-card"><div class="pp-card-head">NOTES &amp; DECISIONS</div><div class="pp-card-body ruled-area-cream">{notes}</div></div>
                </section>"#
            )
        }
        other => {
            let cls = if other == "graph_paper" { "page-graph" } else { "page-dot" };
            let mut body = String::new();
            if !blank && (!discussion.is_empty() || !rows.is_empty() || !actions.is_empty()) {
                let mut inner = String::new();
                if !discussion.is_empty() {
                    let items: String = discussion
                        .iter()
                        .map(|d| format!("<li>{}</li>", esc(d.as_str().unwrap_or(""))))
                        .collect();
                    inner.push_str(&format!("<h3>Thảo luận chính</h3><ul>{items}</ul>"));
                }
                if !rows.is_empty() {
                    inner.push_str("<h3>Nội dung thống nhất</h3>");
                    for r in rows {
                        inner.push_str(&format!(
                            "<p><b>{}:</b> {}</p>",
                            esc(str_field(r, "title")),
                            esc(&strip_html(str_field(r, "agreed")))
                        ));
                    }
                }
                if !actions.is_empty() {
                    let items: String = actions
                        .iter()
                        .map(|a| format!("<li>☐ {}</li>", esc(str_field(a, "task"))))
                        .collect();
                    inner.push_str(&format!(r#"<h3>Action Items</h3><ul class="no-bullet">{items}</ul>"#));
                }
                body = format!(r#"<div class="grid-card">{inner}</div>"#);
            }
            let head_title = if blank { "TITLE:".into() } else { title_disp };
            format!(
                r#"<section class="page {cls}">
                  <div class="grid-header"><div class="grid-title">{head_title}</div><div class="grid-date">DATE:</div></div>
                  {body}
                </section>"#
            )
        }
    }
}

fn build_diagram_page(diagram_template: &str, title: &str, diagram: &Value) -> String {
    let cls = if diagram_template == "graph_paper" { "page-graph" } else { "page-dot" };
    let diag_title = diagram
        .get("title")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(title);
    let summary = diagram.get("summary").and_then(Value::as_str).unwrap_or("");
    let svg = render_diagram_svg(diagram);
    let unc = arr_or_empty(Some(diagram), "uncertainties");
    let unc_html = if unc.is_empty() {
        String::new()
    } else {
        let items: String = unc
            .iter()
            .map(|u| format!("<li><b>{}:</b> {}</li>", esc(str_field(u, "item")), esc(str_field(u, "reason"))))
            .collect();
        format!(r#"<div class="diag-unc"><b>Điểm cần xác nhận (nét đứt cam):</b><ul>{items}</ul></div>"#)
    };
    let summary_html = if summary.is_empty() {
        String::new()
    } else {
        format!(r#"<div class="diag-summary">{}</div>"#, esc(summary))
    };
    format!(
        r#"<section class="page {cls} page-break">
          <div class="grid-header"><div class="grid-title">Sơ đồ: {}</div><div class="grid-date"></div></div>
          {summary_html}
          <div class="diag-canvas">{svg}</div>
          {unc_html}
          <div class="handwrite-hint">Khu vực ghi chú / vẽ bổ sung (Apple Pencil)</div>
        </section>"#,
        esc(diag_title)
    )
}

fn find_browser() -> Result<PathBuf, String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(env_bin) = std::env::var("CHROME_BIN") {
        candidates.push(PathBuf::from(env_bin));
    }
    #[cfg(target_os = "macos")]
    {
        candidates.extend([
            PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
            PathBuf::from("/Applications/Brave Browser.app/Contents/MacOS/Brave Browser"),
            PathBuf::from("/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"),
            PathBuf::from("/Applications/Chromium.app/Contents/MacOS/Chromium"),
        ]);
    }
    #[cfg(target_os = "windows")]
    {
        candidates.extend([
            PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
            PathBuf::from(r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"),
            PathBuf::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
            PathBuf::from(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"),
        ]);
    }
    for path in candidates {
        if path.exists() {
            return Ok(path);
        }
    }
    Err("Không tìm thấy Google Chrome / Edge / Brave để xuất PDF. Hãy cài Chrome hoặc đặt biến CHROME_BIN.".into())
}

fn copy_to_icloud_goodnotes(pdf_path: &Path) -> Option<PathBuf> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)?;
    let candidates = [
        home.join("Library")
            .join("Mobile Documents")
            .join("com~apple~CloudDocs"),
        home.join("iCloudDrive"),
    ];
    let file_name = pdf_path.file_name()?;
    for root in candidates {
        if root.exists() {
            let dir = root.join("Goodnotes-Import");
            if fs::create_dir_all(&dir).is_ok() {
                let dest = dir.join(file_name);
                if fs::copy(pdf_path, &dest).is_ok() {
                    return Some(dest);
                }
            }
        }
    }
    None
}

pub fn export_pdf(
    opts: &GoodnotesPdfOptions,
    note_json: Option<&Value>,
    diagram_json: Option<&Value>,
    context_images: &[EmbeddedImage],
    output_pdf: &Path,
) -> Result<GoodnotesPdfResult, String> {
    let (w_mm, h_mm) = page_dimensions_mm(&opts.page_size, &opts.orientation)?;
    let active_images: &[EmbeddedImage] = if opts.blank_template || !opts.include_context_images {
        &[]
    } else {
        context_images
    };
    let mut used_images: HashSet<String> = HashSet::new();
    let mut pages = build_note_page(opts, note_json, diagram_json, active_images, &mut used_images);
    if opts.include_diagram && !opts.blank_template
        && let Some(diag) = diagram_json
    {
        pages.push_str(&build_diagram_page(&opts.diagram_template, &opts.title, diag));
    }
    if !active_images.is_empty() {
        pages.push_str(&build_remaining_images_pages(
            &opts.diagram_template,
            &opts.title,
            active_images,
            &used_images,
        ));
    }

    let doc = format!(
        r#"<!doctype html><html lang="vi"><head><meta charset="utf-8"><title>{}</title><style>
@page {{ size: {w_mm}mm {h_mm}mm; margin: 10mm 11mm; }}
* {{ box-sizing: border-box; }}
html, body {{ margin: 0; padding: 0; font-family: -apple-system, BlinkMacSystemFont, "Helvetica Neue", Arial, sans-serif; color: #1E293B; -webkit-print-color-adjust: exact; print-color-adjust: exact; }}
.page {{ width: 100%; position: relative; display: block; background: #FFFFFF; }}
.page-break {{ page-break-before: always; break-before: page; }}
.compact-list {{ margin: 0; padding-left: 16px; font-size: 9.5pt; line-height: 1.45; }}
.compact-list li {{ margin-bottom: 4px; }}
.no-bullet {{ list-style: none; padding-left: 0; }}
.chk {{ color: #2F5D46; font-weight: 700; margin-right: 4px; }}
.tag {{ display: inline-block; background: #E2E8F0; color: #334155; font-size: 8pt; padding: 1px 6px; border-radius: 4px; margin-left: 4px; }}
.ruled-area {{ background-image: repeating-linear-gradient(to bottom, transparent 0, transparent 7.2mm, #E2E8F0 7.2mm, #E2E8F0 7.5mm); }}
.ruled-area-cream {{ background-image: repeating-linear-gradient(to bottom, transparent 0, transparent 7.2mm, #E5DEC9 7.2mm, #E5DEC9 7.5mm); }}
.cornell-header {{ border-bottom: 1.5px solid #475569; padding-bottom: 4mm; margin-bottom: 3mm; }}
.cornell-title {{ text-align: center; font-size: 16pt; font-weight: 600; letter-spacing: 2px; margin-bottom: 3mm; }}
.cornell-meta {{ display: flex; justify-content: space-between; font-size: 9pt; color: #475569; }}
.cornell-table {{ width: 100%; border-collapse: collapse; table-layout: fixed; border: 1px solid #94A3B8; }}
.cornell-table thead {{ display: table-header-group; }}
.cornell-row {{ break-inside: avoid; page-break-inside: avoid; }}
.cornell-cue-cell {{ vertical-align: top; border-right: 1px solid #94A3B8; border-bottom: 1px solid #E2E8F0; padding: 3mm; background-image: repeating-linear-gradient(to bottom, transparent 0, transparent 7.2mm, #E2E8F0 7.2mm, #E2E8F0 7.5mm); }}
.cornell-note-cell {{ vertical-align: top; border-bottom: 1px solid #E2E8F0; padding: 3mm; background-image: repeating-linear-gradient(to bottom, transparent 0, transparent 7.2mm, #E2E8F0 7.2mm, #E2E8F0 7.5mm); }}
.cornell-blank-row td {{ height: 155mm; }}
.col-header {{ text-align: center; font-size: 8.5pt; font-weight: 700; letter-spacing: 1px; color: #334155; padding: 2mm; border-bottom: 1px solid #94A3B8; background: #F8FAFC; }}
.cue-item {{ font-size: 8.8pt; font-weight: 600; color: #1E3A5F; line-height: 1.35; }}
.cue-warn {{ color: #C2410C; }}
.note-block {{ background: rgba(255,255,255,0.94); padding: 2mm 2.5mm; border-left: 2.5px solid #2F5D46; border-radius: 2px; break-inside: avoid; page-break-inside: avoid; }}
.note-pending {{ border-left-color: #EA580C; background: rgba(255,247,237,0.95); }}
.note-block-title {{ font-size: 9.5pt; font-weight: 700; margin-bottom: 1mm; }}
.note-block-body {{ font-size: 9pt; line-height: 1.45; }}
.note-block-sub {{ font-size: 8pt; color: #64748B; margin-top: 1mm; }}
.cornell-summary {{ margin-top: 4mm; border: 1px solid #94A3B8; break-inside: avoid; page-break-inside: avoid; }}
.summary-body {{ padding: 3mm; min-height: 36mm; background-image: repeating-linear-gradient(to bottom, transparent 0, transparent 7.2mm, #E2E8F0 7.2mm, #E2E8F0 7.5mm); }}
.mn-topbar {{ background: #E2E8F0; padding: 3.5mm 4mm; border-radius: 3px; display: flex; justify-content: space-between; align-items: baseline; margin-bottom: 4mm; }}
.mn-title {{ font-size: 14pt; font-weight: 700; color: #0F172A; }}
.mn-meta {{ font-size: 9pt; color: #475569; }}
.mn-upper {{ display: grid; grid-template-columns: 1fr 1fr; gap: 4mm; margin-bottom: 4mm; }}
.mn-box, .mn-notes-box {{ border: 1px solid #CBD5E1; border-radius: 3px; display: flex; flex-direction: column; }}
.mn-box-head {{ font-size: 9pt; font-weight: 700; color: #1E293B; padding: 2mm 3mm; border-bottom: 1.5px solid #64748B; background: #F8FAFC; }}
.mn-box-body {{ padding: 3mm; min-height: 42mm; }}
.mn-notes-box {{ flex: 1; }}
.mn-notes-body {{ flex: 1; padding: 3.5mm; }}
.mn-row {{ margin-bottom: 3.5mm; background: rgba(255,255,255,0.9); padding: 2mm 2.5mm; border-radius: 3px; }}
.mn-row-title {{ font-size: 9.5pt; font-weight: 700; color: #0F172A; margin-bottom: 1mm; }}
.mn-row-body {{ font-size: 9pt; line-height: 1.45; }}
.mn-section-label {{ font-size: 9pt; font-weight: 700; color: #C2410C; margin: 3mm 0 2mm; text-transform: uppercase; }}
.mn-pending {{ border-left: 2.5px solid #EA580C; background: #FFF7ED; font-size: 9pt; }}
.page-product {{ background: #FBF8EE; color: #1F2937; }}
.pp-title {{ text-align: center; font-size: 18pt; font-weight: 800; letter-spacing: 2px; margin-bottom: 4mm; color: #111827; }}
.pp-meta {{ display: flex; justify-content: space-between; font-size: 9pt; border-bottom: 1.5px solid #6B7280; padding-bottom: 2.5mm; margin-bottom: 5mm; }}
.pp-mid {{ display: grid; grid-template-columns: 1.15fr 0.85fr; gap: 5mm; margin-bottom: 5mm; }}
.pp-left {{ display: flex; flex-direction: column; gap: 4mm; }}
.pp-card {{ border: 1.2px solid #6B7280; background: rgba(255,255,255,0.45); display: flex; flex-direction: column; }}
.pp-card-head {{ text-align: center; font-size: 8.5pt; font-weight: 700; letter-spacing: 1px; padding: 2mm; border-bottom: 1px solid #6B7280; background: #EFEAD8; }}
.pp-card-body {{ padding: 3mm; font-size: 9pt; line-height: 1.45; min-height: 36mm; }}
.pp-checklist-card {{ height: 100%; }}
.pp-check-row {{ display: flex; align-items: flex-start; gap: 6px; padding: 1.8mm 0; border-bottom: 1px solid #D6D0BE; font-size: 8.8pt; }}
.pp-circle {{ color: #6B7280; font-size: 10pt; line-height: 1.2; }}
.pp-notes-card {{ flex: 1; }}
.pp-notes-card .pp-card-body {{ flex: 1; }}
.page-dot {{ background-color: #FFFFFF; background-image: radial-gradient(#94A3B8 0.85px, transparent 0.85px); background-size: 5mm 5mm; }}
.page-graph {{ background-color: #F4F9FD; background-image: linear-gradient(to right, rgba(96,150,200,0.28) 0.7px, transparent 0.7px), linear-gradient(to bottom, rgba(96,150,200,0.28) 0.7px, transparent 0.7px); background-size: 5mm 5mm; }}
.grid-header {{ display: flex; justify-content: space-between; align-items: center; background: rgba(255,255,255,0.92); border: 1px solid #94A3B8; border-radius: 4px; padding: 2.5mm 4mm; margin-bottom: 4mm; }}
.page-graph .grid-header {{ border-color: #4A80B4; }}
.grid-title {{ font-size: 11.5pt; font-weight: 700; color: #0F172A; }}
.grid-date {{ font-size: 9pt; color: #475569; }}
.grid-card {{ background: rgba(255,255,255,0.92); border: 1px solid #CBD5E1; border-radius: 6px; padding: 4mm 5mm; font-size: 9.5pt; line-height: 1.5; }}
.grid-card h3 {{ margin: 2mm 0 1.5mm; font-size: 10.5pt; color: #1E3A5F; }}
.diag-summary {{ background: rgba(255,255,255,0.92); border-left: 3px solid #1E3A5F; padding: 2.5mm 3.5mm; font-size: 9pt; margin-bottom: 4mm; border-radius: 2px; }}
.diag-canvas {{ background: rgba(255,255,255,0.82); border: 1px solid #CBD5E1; border-radius: 6px; padding: 4mm; display: flex; justify-content: center; align-items: center; max-height: 145mm; overflow: hidden; }}
.diagram-svg {{ width: 100%; height: auto; max-height: 136mm; }}
.diag-unc {{ margin-top: 4mm; background: rgba(255,247,237,0.95); border: 1px dashed #EA580C; border-radius: 4px; padding: 2.5mm 3.5mm; font-size: 8.5pt; }}
.diag-unc ul {{ margin: 1.5mm 0 0; padding-left: 16px; }}
.handwrite-hint {{ margin-top: auto; text-align: right; font-size: 8pt; color: #94A3B8; font-style: italic; }}
.slide-grid {{ display: grid; grid-template-columns: 1fr 1fr; gap: 4mm; align-content: start; }}
.slide-card {{ margin: 0; background: rgba(255,255,255,0.94); border: 1px solid #CBD5E1; border-radius: 6px; padding: 2.5mm; display: flex; flex-direction: column; gap: 1.5mm; break-inside: avoid; }}
.slide-card img {{ width: 100%; height: auto; max-height: 78mm; object-fit: contain; border-radius: 3px; background: #0F172A; }}
.slide-card figcaption {{ font-size: 8pt; font-weight: 600; color: #475569; text-align: center; }}
.inline-slide-row {{ display: flex; flex-wrap: wrap; gap: 2.5mm; margin-top: 2mm; }}
.inline-slide {{ margin: 0; flex: 1 1 42%; max-width: 100%; background: #FFFFFF; border: 1px solid #CBD5E1; border-radius: 5px; padding: 1.5mm; break-inside: avoid; }}
.inline-slide img {{ width: 100%; height: auto; max-height: 52mm; object-fit: contain; border-radius: 3px; display: block; background: #0F172A; }}
.inline-slide figcaption {{ font-size: 7.5pt; color: #64748B; text-align: center; margin-top: 1mm; }}
</style></head><body>{pages}</body></html>"#,
        esc(&opts.title)
    );

    if let Some(parent) = output_pdf.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Không tạo được thư mục xuất PDF: {e}"))?;
    }
    let tmp_html = std::env::temp_dir().join(format!(
        "asir-goodnotes-{}.html",
        std::process::id()
    ));
    fs::write(&tmp_html, doc.as_bytes())
        .map_err(|e| format!("Không ghi được file HTML tạm: {e}"))?;

    let browser = find_browser()?;
    let url = format!("file://{}", tmp_html.display());
    let out_arg = format!("--print-to-pdf={}", output_pdf.display());
    let res = Command::new(&browser)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--no-sandbox",
            "--no-pdf-header-footer",
            &out_arg,
            &url,
        ])
        .output();
    let _ = fs::remove_file(&tmp_html);

    match res {
        Ok(out) if out.status.success() && output_pdf.exists() => {
            let icloud_path = if opts.sync_to_icloud {
                copy_to_icloud_goodnotes(output_pdf)
            } else {
                None
            };
            Ok(GoodnotesPdfResult {
                pdf_path: output_pdf.to_path_buf(),
                icloud_path,
            })
        }
        Ok(out) => Err(format!(
            "Xuất PDF thất bại: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )),
        Err(e) => Err(format!("Không chạy được trình duyệt xuất PDF: {e}")),
    }
}
