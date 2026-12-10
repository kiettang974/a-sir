//! Inline Markdown, Code, SVG, and Mermaid diagram preview renderer for Hỏi AI chat bubbles.
//! Parses fenced ```mermaid / ```svg / code blocks and rasterizes Mermaid diagrams to
//! Retina-sharp GPU `Pixels` (cached by content hash) using `resvg` with Vietnamese font support.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};

use rune::Pixels;

pub enum ChatBlock {
    Text(String),
    Mermaid(String),
    Svg(String),
    Code { lang: String, code: String },
}

/// Splits a chat message into prose, Mermaid diagrams, SVGs, and generic code blocks.
pub fn parse_chat_blocks(content: &str) -> Vec<ChatBlock> {
    let mut blocks = Vec::new();
    let mut cur_text = Vec::new();
    let mut in_fence = false;
    let mut fence_lang = String::new();
    let mut fence_lines: Vec<&str> = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("```") {
            if !in_fence {
                if !cur_text.is_empty() {
                    let t = cur_text.join("\n").trim().to_owned();
                    if !t.is_empty() {
                        blocks.push(ChatBlock::Text(clean_markdown_prose(&t)));
                    }
                    cur_text.clear();
                }
                in_fence = true;
                fence_lang = rest.trim().to_ascii_lowercase();
                fence_lines.clear();
            } else {
                let code = fence_lines.join("\n").trim().to_owned();
                if !code.is_empty() {
                    if fence_lang == "mermaid" {
                        blocks.push(ChatBlock::Mermaid(code));
                    } else if fence_lang == "svg" || code.starts_with("<svg") {
                        blocks.push(ChatBlock::Svg(code));
                    } else {
                        blocks.push(ChatBlock::Code {
                            lang: fence_lang.clone(),
                            code,
                        });
                    }
                }
                in_fence = false;
                fence_lang.clear();
                fence_lines.clear();
            }
        } else if in_fence {
            fence_lines.push(line);
        } else {
            cur_text.push(line);
        }
    }

    if in_fence && !fence_lines.is_empty() {
        let code = fence_lines.join("\n").trim().to_owned();
        if !code.is_empty() {
            if fence_lang == "mermaid" {
                blocks.push(ChatBlock::Mermaid(code));
            } else if fence_lang == "svg" || code.starts_with("<svg") {
                blocks.push(ChatBlock::Svg(code));
            } else {
                blocks.push(ChatBlock::Code {
                    lang: fence_lang,
                    code,
                });
            }
        }
    } else if !cur_text.is_empty() {
        let t = cur_text.join("\n").trim().to_owned();
        if !t.is_empty() {
            blocks.push(ChatBlock::Text(clean_markdown_prose(&t)));
        }
    }

    if blocks.is_empty() && !content.trim().is_empty() {
        blocks.push(ChatBlock::Text(clean_markdown_prose(content.trim())));
    }
    blocks
}

/// Cleans raw markdown markers (`**bold**`, `### Heading`, `- bullet`) into readable prose.
fn clean_markdown_prose(raw: &str) -> String {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim_start();
        let cleaned = if let Some(h) = trimmed.strip_prefix("### ") {
            h.to_owned()
        } else if let Some(h) = trimmed.strip_prefix("## ") {
            h.to_owned()
        } else if let Some(h) = trimmed.strip_prefix("# ") {
            h.to_owned()
        } else if let Some(b) = trimmed.strip_prefix("- ") {
            format!("• {b}")
        } else if let Some(b) = trimmed.strip_prefix("* ") {
            format!("• {b}")
        } else {
            line.to_owned()
        };
        let cleaned = cleaned.replace("***", "").replace("**", "").replace('`', "");
        out.push(cleaned);
    }
    out.join("\n")
}

#[derive(Clone)]
pub struct CachedPreview {
    pub pixels: Pixels,
    pub svg_w: f32,
    pub svg_h: f32,
    pub svg: String,
}

static PREVIEW_CACHE: OnceLock<Mutex<HashMap<u64, CachedPreview>>> = OnceLock::new();

fn hash_key(kind: &str, src: &str, dark: bool) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    kind.hash(&mut h);
    src.hash(&mut h);
    dark.hash(&mut h);
    h.finish()
}

pub fn render_mermaid_preview(src: &str, dark: bool) -> Option<CachedPreview> {
    let key = hash_key("mermaid", src, dark);
    let cache = PREVIEW_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(hit) = guard.get(&key)
    {
        return Some(hit.clone());
    }
    let svg = mermaid_to_svg(src, dark)?;
    let built = rasterize_preview_svg(&svg)?;
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 64 {
            guard.clear();
        }
        guard.insert(key, built.clone());
    }
    Some(built)
}

pub fn render_svg_preview(svg: &str, dark: bool) -> Option<CachedPreview> {
    let key = hash_key("svg", svg, dark);
    let cache = PREVIEW_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(hit) = guard.get(&key)
    {
        return Some(hit.clone());
    }
    let built = rasterize_preview_svg(svg)?;
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 64 {
            guard.clear();
        }
        guard.insert(key, built.clone());
    }
    Some(built)
}

fn rasterize_preview_svg(svg: &str) -> Option<CachedPreview> {
    let mut opt = resvg::usvg::Options::default();
    opt.font_family = "Helvetica Neue".into();
    opt.fontdb = crate::diagram_ui::system_fontdb();
    let tree = resvg::usvg::Tree::from_str(svg, &opt).ok()?;
    let size = tree.size();
    let (sw, sh) = (size.width().max(1.0), size.height().max(1.0));
    let scale = (1800.0 / sw.max(sh)).min(2.0);
    let w = (sw * scale).ceil().max(1.0) as u32;
    let h = (sh * scale).ceil().max(1.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    let tf = resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, tf, &mut pixmap.as_mut());

    let mut rgba = pixmap.take();
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            px[0] = ((px[0] as u32 * 255 + a / 2) / a).min(255) as u8;
            px[1] = ((px[1] as u32 * 255 + a / 2) / a).min(255) as u8;
            px[2] = ((px[2] as u32 * 255 + a / 2) / a).min(255) as u8;
        }
    }
    Some(CachedPreview {
        pixels: Pixels::from_rgba(w, h, rgba),
        svg_w: sw,
        svg_h: sh,
        svg: svg.to_owned(),
    })
}

fn esc_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn wrap_label(label: &str, max_chars: usize) -> Vec<String> {
    let clean = label
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("<br>", "\n")
        .replace("\\n", "\n");
    let mut lines = Vec::new();
    for para in clean.lines() {
        let mut cur = String::new();
        for word in para.split_whitespace() {
            if cur.is_empty() {
                cur.push_str(word);
            } else if cur.chars().count() + 1 + word.chars().count() <= max_chars {
                cur.push(' ');
                cur.push_str(word);
            } else {
                lines.push(cur);
                cur = word.to_owned();
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
    }
    if lines.is_empty() {
        lines.push(label.trim().to_owned());
    }
    lines
}

#[derive(Clone, Debug)]
struct MNode {
    id: String,
    label: String,
    shape: char, // '[' box, '(' round, '{' diamond
    group: Option<String>,
}

#[derive(Clone, Debug)]
struct MGroup {
    id: String,
    title: String,
    node_ids: Vec<String>,
}

#[derive(Clone, Debug)]
struct MEdge {
    from: String,
    to: String,
    label: String,
    dashed: bool,
}

fn parse_node_token(raw: &str) -> Option<(String, Option<String>, char)> {
    let s = raw.trim().trim_end_matches(';').trim();
    if s.is_empty() {
        return None;
    }
    for (open, close, shape) in [('"', '"', '['), ('[', ']', '['), ('(', ')', '('), ('{', '}', '{')] {
        if open == '"' {
            continue;
        }
        if let Some(pos) = s.find(open) {
            let id = s[..pos].trim().to_owned();
            let rest = &s[pos + 1..];
            if let Some(end) = rest.rfind(close) {
                let mut inner = rest[..end].trim();
                // Handle double-bracket ([...]) or (("..."))
                inner = inner.trim_matches(|c| c == '[' || c == ']' || c == '(' || c == ')' || c == '{' || c == '}' || c == '"');
                if !id.is_empty() {
                    return Some((id, Some(inner.to_owned()), shape));
                }
            }
        }
    }
    let id = s.split_whitespace().next()?.to_owned();
    if id.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') {
        Some((id, None, '['))
    } else {
        None
    }
}

/// Converts Mermaid `flowchart` / `graph` / `sequenceDiagram` into a clean standalone SVG.
pub fn mermaid_to_svg(src: &str, dark: bool) -> Option<String> {
    let first_line = src
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("%%"))?;

    if first_line.starts_with("sequenceDiagram") {
        return render_sequence_mermaid(src, dark);
    }

    let horizontal = first_line.contains(" LR") || first_line.contains(" RL");

    let mut nodes: Vec<MNode> = Vec::new();
    let mut node_idx: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<MGroup> = Vec::new();
    let mut group_stack: Vec<usize> = Vec::new();
    let mut edges: Vec<MEdge> = Vec::new();

    let mut ensure_node = |id: String, label: Option<String>, shape: char, gstack: &[usize], groups: &mut [MGroup]| {
        let cur_group = gstack.last().map(|&gi| groups[gi].id.clone());
        if let Some(&idx) = node_idx.get(&id) {
            if let Some(lbl) = label
                && !lbl.is_empty()
            {
                nodes[idx].label = lbl;
                nodes[idx].shape = shape;
            }
            if nodes[idx].group.is_none()
                && let Some(ref gid) = cur_group
            {
                nodes[idx].group = Some(gid.clone());
                if let Some(&gi) = gstack.last()
                    && !groups[gi].node_ids.contains(&id)
                {
                    groups[gi].node_ids.push(id.clone());
                }
            }
        } else {
            let idx = nodes.len();
            let lbl = label.filter(|l| !l.is_empty()).unwrap_or_else(|| id.clone());
            nodes.push(MNode {
                id: id.clone(),
                label: lbl,
                shape,
                group: cur_group,
            });
            node_idx.insert(id.clone(), idx);
            if let Some(&gi) = gstack.last()
                && !groups[gi].node_ids.contains(&id)
            {
                groups[gi].node_ids.push(id);
            }
        }
    };

    for raw_line in src.lines() {
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with("%%")
            || line.starts_with("flowchart")
            || line.starts_with("graph")
            || line.starts_with("classDef")
            || line.starts_with("class ")
            || line.starts_with("style ")
            || line.starts_with("linkStyle")
            || line.starts_with("direction ")
        {
            continue;
        }
        if let Some(rest) = line.strip_prefix("subgraph ") {
            let rest = rest.trim();
            let (gid, title) = if let Some((id, Some(lbl), _)) = parse_node_token(rest) {
                (id, lbl)
            } else {
                let clean = rest.trim_matches('"').to_owned();
                (format!("g{}", groups.len()), clean)
            };
            let gi = groups.len();
            groups.push(MGroup {
                id: gid,
                title,
                node_ids: Vec::new(),
            });
            group_stack.push(gi);
            continue;
        }
        if line == "end" {
            let _ = group_stack.pop();
            continue;
        }

        // Check for edge arrows: -->, -.->, ==>, ---
        let arrow_pats = [("-.->", true), ("==>", false), ("-->", false), ("---", false)];
        let mut matched_edge = false;
        for (pat, dashed) in arrow_pats {
            if let Some(pos) = line.find(pat) {
                let lhs = line[..pos].trim();
                let mut rhs = line[pos + pat.len()..].trim();
                let mut edge_lbl = String::new();
                if let Some(after_bar) = rhs.strip_prefix('|')
                    && let Some(end_bar) = after_bar.find('|')
                {
                    edge_lbl = after_bar[..end_bar].trim().trim_matches('"').to_owned();
                    rhs = after_bar[end_bar + 1..].trim();
                }
                if let (Some((from_id, from_lbl, from_sh)), Some((to_id, to_lbl, to_sh))) =
                    (parse_node_token(lhs), parse_node_token(rhs))
                {
                    ensure_node(from_id.clone(), from_lbl, from_sh, &group_stack, &mut groups);
                    ensure_node(to_id.clone(), to_lbl, to_sh, &group_stack, &mut groups);
                    edges.push(MEdge {
                        from: from_id,
                        to: to_id,
                        label: edge_lbl,
                        dashed,
                    });
                    matched_edge = true;
                }
                break;
            }
        }
        if !matched_edge && let Some((id, lbl, sh)) = parse_node_token(line) {
            ensure_node(id, lbl, sh, &group_stack, &mut groups);
        }
    }

    if nodes.is_empty() {
        return None;
    }

    // Filter out empty wrapper groups (outer subgraphs that only wrap inner subgraphs)
    let active_groups: Vec<&MGroup> = groups.iter().filter(|g| !g.node_ids.is_empty()).collect();

    let bg = if dark { "#16181f" } else { "#f8fafc" };
    let card_bg = if dark { "#1f2430" } else { "#ffffff" };
    let card_stroke = if dark { "#3b82f6" } else { "#427ad8" };
    let group_bg = if dark { "#1c2230" } else { "#eef4ff" };
    let group_stroke = if dark { "#334155" } else { "#bfd3f8" };
    let group_title_fg = if dark { "#93c5fd" } else { "#2c57a8" };
    let text_fg = if dark { "#e5eaf3" } else { "#1e293b" };
    let edge_fg = if dark { "#64748b" } else { "#64748b" };

    // Layout: if we have subgraphs with nodes, arrange groups cleanly in columns/rows;
    // otherwise arrange nodes in topological levels!
    let mut rects: HashMap<String, (f32, f32, f32, f32)> = HashMap::new();
    let mut group_rects: Vec<(String, f32, f32, f32, f32)> = Vec::new();
    let pad = 24.0f32;
    let node_w = 240.0f32;
    let gap_x = 32.0f32;
    let gap_y = 20.0f32;

    let calc_node_h = |n: &MNode| -> f32 {
        let lines = wrap_label(&n.label, 28);
        (lines.len() as f32 * 18.0 + 22.0).max(46.0)
    };

    let (total_w, total_h) = if !active_groups.is_empty() {
        let cols = active_groups.len().min(3).max(1);
        let mut col_x = pad;
        let mut row_y = pad;
        let mut max_w = pad * 2.0;
        let mut row_max_h = 0.0f32;

        for (gi, g) in active_groups.iter().enumerate() {
            if gi > 0 && gi % cols == 0 {
                col_x = pad;
                row_y += row_max_h + gap_y;
                row_max_h = 0.0;
            }
            let gw = node_w + 32.0;
            let mut cy = row_y + 42.0;
            for nid in &g.node_ids {
                if let Some(&ni) = node_idx.get(nid) {
                    let nh = calc_node_h(&nodes[ni]);
                    rects.insert(nid.clone(), (col_x + 16.0, cy, node_w, nh));
                    cy += nh + 14.0;
                }
            }
            let gh = (cy - row_y + 6.0).max(90.0);
            group_rects.push((g.title.clone(), col_x, row_y, gw, gh));
            row_max_h = row_max_h.max(gh);
            col_x += gw + gap_x;
            max_w = max_w.max(col_x - gap_x + pad);
        }

        // Place any ungrouped nodes below
        let ungrouped: Vec<&MNode> = nodes.iter().filter(|n| !rects.contains_key(&n.id)).collect();
        let mut end_y = row_y + row_max_h + pad;
        if !ungrouped.is_empty() {
            let mut ux = pad;
            let mut urow_h = 0.0f32;
            for (ui, n) in ungrouped.iter().enumerate() {
                if ui > 0 && ui % cols == 0 {
                    ux = pad;
                    end_y += urow_h + 16.0;
                    urow_h = 0.0;
                }
                let nh = calc_node_h(n);
                rects.insert(n.id.clone(), (ux, end_y, node_w, nh));
                urow_h = urow_h.max(nh);
                ux += node_w + gap_x;
                max_w = max_w.max(ux - gap_x + pad);
            }
            end_y += urow_h + pad;
        }
        (max_w.max(360.0), end_y.max(180.0))
    } else {
        // Compute simple topological levels
        let mut level: HashMap<String, usize> = HashMap::new();
        for n in &nodes {
            level.insert(n.id.clone(), 0);
        }
        for _ in 0..nodes.len().min(12) {
            let mut changed = false;
            for e in &edges {
                let lf = *level.get(&e.from).unwrap_or(&0);
                let lt = *level.get(&e.to).unwrap_or(&0);
                if lt <= lf {
                    level.insert(e.to.clone(), lf + 1);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let max_lv = level.values().copied().max().unwrap_or(0);
        let mut by_lv: Vec<Vec<usize>> = vec![Vec::new(); max_lv + 1];
        for (i, n) in nodes.iter().enumerate() {
            let lv = *level.get(&n.id).unwrap_or(&0);
            by_lv[lv].push(i);
        }

        if horizontal {
            let mut cx = pad;
            let mut max_h = 180.0f32;
            for lv_nodes in &by_lv {
                let mut cy = pad;
                for &ni in lv_nodes {
                    let nh = calc_node_h(&nodes[ni]);
                    rects.insert(nodes[ni].id.clone(), (cx, cy, node_w, nh));
                    cy += nh + 18.0;
                }
                max_h = max_h.max(cy - 18.0 + pad);
                cx += node_w + 56.0;
            }
            ((cx - 56.0 + pad).max(360.0), max_h)
        } else {
            let mut cy = pad;
            let mut max_w = 360.0f32;
            for lv_nodes in &by_lv {
                let mut cx = pad;
                let mut lv_h = 0.0f32;
                for &ni in lv_nodes {
                    let nh = calc_node_h(&nodes[ni]);
                    rects.insert(nodes[ni].id.clone(), (cx, cy, node_w, nh));
                    lv_h = lv_h.max(nh);
                    cx += node_w + gap_x;
                }
                max_w = max_w.max(cx - gap_x + pad);
                cy += lv_h + 44.0;
            }
            (max_w, (cy - 44.0 + pad).max(180.0))
        }
    };

    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {total_w:.0} {total_h:.0}" width="{total_w:.0}" height="{total_h:.0}">
<defs>
  <marker id="arr" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
    <path d="M 0 1 L 10 5 L 0 9 z" fill="{edge_fg}"/>
  </marker>
</defs>
<rect width="100%" height="100%" rx="12" fill="{bg}"/>"##
    );

    // Subgraph containers
    for (title, gx, gy, gw, gh) in &group_rects {
        svg.push_str(&format!(
            r##"<rect x="{gx:.1}" y="{gy:.1}" width="{gw:.1}" height="{gh:.1}" rx="12" fill="{group_bg}" stroke="{group_stroke}" stroke-width="1.5" stroke-dasharray="5 4"/>
<text x="{tx:.1}" y="{ty:.1}" font-family="Helvetica Neue, Arial, sans-serif" font-size="13" font-weight="700" fill="{group_title_fg}">{t}</text>"##,
            tx = gx + 14.0,
            ty = gy + 24.0,
            t = esc_xml(title),
        ));
    }

    // Edges
    for e in &edges {
        if let (Some(&(x1, y1, w1, h1)), Some(&(x2, y2, w2, h2))) = (rects.get(&e.from), rects.get(&e.to)) {
            let (sx, sy, ex, ey) = if (y2 - (y1 + h1)) > 12.0 {
                (x1 + w1 * 0.5, y1 + h1, x2 + w2 * 0.5, y2)
            } else if (x2 - (x1 + w1)) > 12.0 {
                (x1 + w1, y1 + h1 * 0.5, x2, y2 + h2 * 0.5)
            } else if (x1 - (x2 + w2)) > 12.0 {
                (x1, y1 + h1 * 0.5, x2 + w2, y2 + h2 * 0.5)
            } else {
                (x1 + w1 * 0.5, y1 + h1, x2 + w2 * 0.5, y2)
            };
            let dash = if e.dashed { r#" stroke-dasharray="5 4""# } else { "" };
            svg.push_str(&format!(
                r##"<line x1="{sx:.1}" y1="{sy:.1}" x2="{ex:.1}" y2="{ey:.1}" stroke="{edge_fg}" stroke-width="1.8"{dash} marker-end="url(#arr)"/>"##
            ));
            if !e.label.is_empty() {
                let mx = (sx + ex) * 0.5;
                let my = (sy + ey) * 0.5 - 5.0;
                svg.push_str(&format!(
                    r##"<text x="{mx:.1}" y="{my:.1}" text-anchor="middle" font-family="Helvetica Neue, Arial, sans-serif" font-size="11.5" fill="{edge_fg}">{lbl}</text>"##,
                    lbl = esc_xml(&e.label)
                ));
            }
        }
    }

    // Nodes
    for n in &nodes {
        if let Some(&(x, y, w, h)) = rects.get(&n.id) {
            let rx = if n.shape == '(' { 20.0 } else { 9.0 };
            if n.shape == '{' {
                let cx = x + w * 0.5;
                let cy = y + h * 0.5;
                svg.push_str(&format!(
                    r##"<polygon points="{cx:.1},{y:.1} {rx2:.1},{cy:.1} {cx:.1},{ry2:.1} {x:.1},{cy:.1}" fill="{card_bg}" stroke="{card_stroke}" stroke-width="1.8"/>"##,
                    rx2 = x + w,
                    ry2 = y + h,
                ));
            } else {
                svg.push_str(&format!(
                    r##"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" rx="{rx:.1}" fill="{card_bg}" stroke="{card_stroke}" stroke-width="1.8"/>"##
                ));
            }
            let lines = wrap_label(&n.label, 28);
            let lh = 18.0f32;
            let start_y = y + (h - (lines.len() as f32 * lh)) * 0.5 + 13.0;
            for (li, line) in lines.iter().enumerate() {
                let ly = start_y + li as f32 * lh;
                svg.push_str(&format!(
                    r##"<text x="{tx:.1}" y="{ly:.1}" text-anchor="middle" font-family="Helvetica Neue, Arial, sans-serif" font-size="13" fill="{text_fg}">{txt}</text>"##,
                    tx = x + w * 0.5,
                    txt = esc_xml(line),
                ));
            }
        }
    }

    svg.push_str("</svg>");
    Some(svg)
}

fn render_sequence_mermaid(src: &str, dark: bool) -> Option<String> {
    let mut actors: Vec<String> = Vec::new();
    let mut msgs: Vec<(usize, usize, String, bool)> = Vec::new();

    let mut ensure_actor = |name: &str| -> usize {
        let clean = name.trim().trim_matches('"').to_owned();
        if let Some(i) = actors.iter().position(|a| a == &clean) {
            i
        } else {
            actors.push(clean);
            actors.len() - 1
        }
    };

    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("sequenceDiagram") || line.starts_with("%%") {
            continue;
        }
        if let Some(rest) = line.strip_prefix("participant ").or_else(|| line.strip_prefix("actor ")) {
            let name = rest.split(" as ").next().unwrap_or(rest);
            ensure_actor(name);
            continue;
        }
        for (pat, dashed) in [("-->>", true), ("->>", false), ("-->", true), ("->", false)] {
            if let Some(pos) = line.find(pat) {
                let from = line[..pos].trim();
                let rhs = line[pos + pat.len()..].trim();
                let (to, msg) = rhs.split_once(':').unwrap_or((rhs, ""));
                let fi = ensure_actor(from);
                let ti = ensure_actor(to);
                msgs.push((fi, ti, msg.trim().to_owned(), dashed));
                break;
            }
        }
    }
    if actors.is_empty() {
        return None;
    }

    let bg = if dark { "#16181f" } else { "#f8fafc" };
    let box_bg = if dark { "#1f2430" } else { "#ffffff" };
    let stroke = if dark { "#3b82f6" } else { "#427ad8" };
    let text_fg = if dark { "#e5eaf3" } else { "#1e293b" };
    let line_fg = "#64748b";

    let col_w = 180.0f32;
    let total_w = (actors.len() as f32 * col_w + 40.0).max(360.0);
    let total_h = (110.0 + msgs.len() as f32 * 44.0).max(180.0);

    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {total_w:.0} {total_h:.0}" width="{total_w:.0}" height="{total_h:.0}">
<defs><marker id="arr" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M 0 1 L 10 5 L 0 9 z" fill="{stroke}"/></marker></defs>
<rect width="100%" height="100%" rx="12" fill="{bg}"/>"##
    );

    for (i, actor) in actors.iter().enumerate() {
        let cx = 20.0 + i as f32 * col_w + col_w * 0.5;
        svg.push_str(&format!(
            r##"<line x1="{cx:.1}" y1="54" x2="{cx:.1}" y2="{by:.1}" stroke="{line_fg}" stroke-width="1.2" stroke-dasharray="4 4"/>
<rect x="{bx:.1}" y="18" width="136" height="36" rx="8" fill="{box_bg}" stroke="{stroke}" stroke-width="1.6"/>
<text x="{cx:.1}" y="41" text-anchor="middle" font-family="Helvetica Neue, Arial, sans-serif" font-size="13" font-weight="600" fill="{text_fg}">{lbl}</text>"##,
            bx = cx - 68.0,
            by = total_h - 18.0,
            lbl = esc_xml(actor),
        ));
    }
    for (mi, (fi, ti, msg, dashed)) in msgs.iter().enumerate() {
        let y = 84.0 + mi as f32 * 44.0;
        let x1 = 20.0 + *fi as f32 * col_w + col_w * 0.5;
        let x2 = 20.0 + *ti as f32 * col_w + col_w * 0.5;
        let dash = if *dashed { r#" stroke-dasharray="5 4""# } else { "" };
        svg.push_str(&format!(
            r##"<line x1="{x1:.1}" y1="{y:.1}" x2="{x2:.1}" y2="{y:.1}" stroke="{stroke}" stroke-width="1.8"{dash} marker-end="url(#arr)"/>
<text x="{mx:.1}" y="{my:.1}" text-anchor="middle" font-family="Helvetica Neue, Arial, sans-serif" font-size="12" fill="{text_fg}">{lbl}</text>"##,
            mx = (x1 + x2) * 0.5,
            my = y - 6.0,
            lbl = esc_xml(msg),
        ));
    }
    svg.push_str("</svg>");
    Some(svg)
}
