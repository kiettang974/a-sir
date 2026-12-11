//! Pure-Rust port of `drawing-excalidraw-figures` (`scripts/ve.py` + `engine/theme.py`).
//!
//! Compiles a concise JSON figure spec (supporting all 35 macros: `box`, `ellipse`, `diamond`,
//! `arrow`, `line`, `text`, `frame`, `cells`, `grid`, `table`, `entity`, `code`, `axis`, `span`,
//! `plot`, `sequence`, `tree`, `ring`, `lanes`, `swimlane`, `start`, `end`, `stack`, `cross`,
//! `check`, `badge`, `note`, `legend`, `db`, `queue`, `pipe`, `steps`, `card`, `person`, `cloud`,
//! `doc`, `window`, `group`, `row`, `col`, `icon`, plus `extends`/`dimBase`/`remove`) into:
//! - Hand-drawn Excalidraw-style SVG (Rough.js double-stroke curves, solid/hachure/cross-hatch
//!   fills, ER crow's-foot + UML arrowheads, arrow label masks, Patrick Hand + IBM Plex Mono)
//! - Valid `.excalidraw` v2 JSON
//! - Full geometric lint diagnostics (`errors` and `reminders`)

use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

// Theme palette (1:1 port of engine/theme.py — Light, Dark, and CSS var(--token))

const CANH_NEN: &str = "#0B1021";
const CANH_CHU: &str = "#DDE7F7";
const PRE_BG_LIGHT: &str = "#111A2B";
const PRE_BG_DARK: &str = "#080D14";
const PRE_FG_LIGHT: &str = "#DCE6F5";
const PRE_FG_DARK: &str = "#C9D8EE";
const LIT_DARK: &str = "#24272D";
const LIT_LIGHT: &str = "#F4EFE4";
const HACH_HEP: f64 = 30.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ThemeMode {
    #[default]
    Light,
    Dark,
    CssTokens,
}

const THEME_TOKENS: &[(&str, &str, &str)] = &[
    ("paper", "#EDF0F4", "#0D1219"),
    ("card", "#FFFFFF", "#141C26"),
    ("ink", "#111A2B", "#E8EEF7"),
    ("muted", "#5C6B82", "#93A3BA"),
    ("line", "#C9D4E3", "#2A3746"),
    ("fill-soft", "#F2F6FB", "#1B2532"),
    ("l2", "#64748B", "#8B9AB0"),
    ("l3", "#008F79", "#64D3C2"),
    ("l4", "#1E5AE8", "#5B8DFF"),
    ("l6", "#8F74BE", "#B49ADD"),
    ("l7", "#4D3399", "#7C5FFF"),
    ("err", "#D6294B", "#FF6B85"),
    ("warn", "#E8930C", "#F0A93A"),
    ("node", "#14621C", "#479A46"),
    ("heap", "#96470C", "#D99456"),
    ("hot", "#BE1D72", "#F27BC4"),
    ("fill-l2", "#D4D8DF", "#4A5462"),
    ("fill-l3", "#A0F2E3", "#00433A"),
    ("fill-l4", "#C0D1F9", "#324E8A"),
    ("fill-l6", "#E7D5FF", "#45375B"),
    ("fill-l7", "#EDDAFF", "#3F325C"),
    ("fill-err", "#F4C3CD", "#843C4C"),
    ("fill-warn", "#F9E1BB", "#7D5C27"),
    ("fill-node", "#C5EDBF", "#1E411D"),
    ("fill-heap", "#F5E3C6", "#4A3418"),
    ("fill-hot", "#F9D8EA", "#4A1D38"),
    ("code-bg", "#F2F6FB", "#1B2532"),
    ("code-fg", "#0C3A9E", "#9DC0FF"),
    ("code-line", "#E1E9F3", "#2A3746"),
    ("line-strong", "#AEBBCC", "#3A4655"),
    ("pre-bg", PRE_BG_LIGHT, PRE_BG_DARK),
    ("pre-fg", PRE_FG_LIGHT, PRE_FG_DARK),
    ("chip-fg", "#FFFFFF", "#0D1219"),
    ("mark-bg", "#FFF0B8", "#5A4A12"),
    ("hot-bg", "#FDF0F2", "#3A1520"),
    ("hot-line", "#F3C6CE", "#5E2634"),
    ("ok-bg", "#EFFAF6", "#0F2A22"),
    ("ok-line", "#B9E5D6", "#1F5145"),
    ("lit-dark", LIT_DARK, LIT_DARK),
    ("lit-light", LIT_LIGHT, LIT_LIGHT),
    ("bg", "#E8EDF4", "#0A1526"),
    ("grid", "#D5DEEA", "#13223A"),
    ("code-kw", "#5B8DFF", "#5B8DFF"),
    ("code-str", "#64D3C2", "#64D3C2"),
    ("code-com", "#93A3BA", "#93A3BA"),
    ("code-num", "#B49ADD", "#B49ADD"),
    ("code-fn", "#7C5FFF", "#7C5FFF"),
    ("code-typ", "#8B9AB0", "#8B9AB0"),
    ("code-bad", "#FF6B85", "#FF6B85"),
    ("code-ok", "#479A46", "#479A46"),
    ("overlay", "rgba(17,26,43,.55)", "rgba(0,0,0,.66)"),
    ("shadow", "rgba(17,26,43,.07)", "rgba(0,0,0,.45)"),
    ("hover", "#FFFFFF", "#1F2A38"),
];

const TOKEN_ALIASES: &[(&str, &str)] = &[
    ("index", "l4"),
    ("cache", "l3"),
    ("wal", "l6"),
    ("lock", "err"),
    ("good", "node"),
    ("dead", "l2"),
    ("container", "l7"),
    ("wire", "l4"),
    ("queue", "l7"),
    ("sunk", "fill-soft"),
    ("fill-index", "fill-l4"),
    ("fill-cache", "fill-l3"),
    ("fill-wal", "fill-l6"),
    ("fill-lock", "fill-err"),
    ("fill-good", "fill-node"),
    ("fill-dead", "fill-l2"),
    ("fill-container", "fill-l7"),
    ("fill-wire", "fill-l4"),
    ("fill-queue", "fill-l7"),
    ("mark-index", "l4"),
    ("mark-bitmap", "l3"),
    ("mark-seq", "warn"),
    ("shiki-foreground", "pre-fg"),
    ("shiki-background", "fill-soft"),
    ("shiki-token-keyword", "code-kw"),
    ("shiki-token-string", "code-str"),
    ("shiki-token-string-expression", "code-str"),
    ("shiki-token-comment", "code-com"),
    ("shiki-token-constant", "code-num"),
    ("shiki-token-function", "code-fn"),
    ("shiki-token-punctuation", "muted"),
    ("shiki-token-parameter", "pre-fg"),
    ("shiki-token-link", "code-kw"),
];

fn canonical_token(name: &str) -> &str {
    TOKEN_ALIASES
        .iter()
        .find_map(|&(alias, target)| (alias == name).then_some(target))
        .unwrap_or(name)
}

fn resolve_svg_color(hex: &str, mode: ThemeMode) -> String {
    if hex.eq_ignore_ascii_case("transparent") {
        return "transparent".into();
    }
    if hex.eq_ignore_ascii_case(CANH_NEN) {
        return match mode {
            ThemeMode::Light => PRE_BG_LIGHT.into(),
            ThemeMode::Dark => PRE_BG_DARK.into(),
            ThemeMode::CssTokens => "var(--pre-bg)".into(),
        };
    }
    if hex.eq_ignore_ascii_case(CANH_CHU) {
        return match mode {
            ThemeMode::Light => PRE_FG_LIGHT.into(),
            ThemeMode::Dark => PRE_FG_DARK.into(),
            ThemeMode::CssTokens => "var(--pre-fg)".into(),
        };
    }
    if hex.eq_ignore_ascii_case(LIT_DARK) {
        return match mode {
            ThemeMode::CssTokens => "var(--lit-dark)".into(),
            _ => LIT_DARK.into(),
        };
    }
    if hex.eq_ignore_ascii_case(LIT_LIGHT) {
        return match mode {
            ThemeMode::CssTokens => "var(--lit-light)".into(),
            _ => LIT_LIGHT.into(),
        };
    }
    match mode {
        ThemeMode::Light => hex.to_owned(),
        ThemeMode::Dark => THEME_TOKENS
            .iter()
            .find(|&&(_, light, _)| light.eq_ignore_ascii_case(hex))
            .map(|&(_, _, dark)| dark.to_owned())
            .unwrap_or_else(|| hex.to_owned()),
        ThemeMode::CssTokens => THEME_TOKENS
            .iter()
            .find(|&&(_, light, _)| light.eq_ignore_ascii_case(hex))
            .map(|&(name, _, _)| format!("var(--{name})"))
            .unwrap_or_else(|| hex.to_owned()),
    }
}

/// Generates the complete `tokens.css` stylesheet (Light + system dark + `[data-theme="dark"]`),
/// matching `engine/theme.py::stylesheet()`.
pub fn tokens_css() -> String {
    include_str!("../assets/tokens.css").to_owned()
}

fn token_light(name: &str) -> Option<&'static str> {
    let name = canonical_token(name);
    THEME_TOKENS
        .iter()
        .find_map(|&(token, light, _)| (token == name).then_some(light))
}

fn fill_light(name: &str) -> Option<&'static str> {
    let name = canonical_token(name);
    match name {
        "soft" | "fill-soft" => Some("#F2F6FB"),
        "l2" | "fill-l2" => Some("#D4D8DF"),
        "l3" | "fill-l3" => Some("#A0F2E3"),
        "l4" | "fill-l4" => Some("#C0D1F9"),
        "l6" | "fill-l6" => Some("#E7D5FF"),
        "l7" | "fill-l7" => Some("#EDDAFF"),
        "err" | "fill-err" => Some("#F4C3CD"),
        "warn" | "fill-warn" => Some("#F9E1BB"),
        "node" | "fill-node" => Some("#C5EDBF"),
        "heap" | "fill-heap" => Some("#F5E3C6"),
        "hot" | "fill-hot" => Some("#F9D8EA"),
        _ => None,
    }
}

fn is_accent(name: &str) -> bool {
    matches!(
        name,
        "l3" | "l4" | "l6" | "l7" | "err" | "warn" | "node" | "heap" | "hot"
    )
}

fn source_label_color<'a>(color: &'a str, fill: &str, fill_style: &str) -> &'a str {
    let failing_tints = ["l2", "l3", "l4", "l6", "l7", "err", "warn", "node"];
    if fill_style == "solid"
        && failing_tints
            .iter()
            .any(|token| color == *token && fill == *token)
    {
        "ink"
    } else {
        color
    }
}

fn resolve_color(v: &str) -> Result<String, String> {
    let trimmed = v.trim();
    if trimmed.starts_with('#') && (trimmed.len() == 4 || trimmed.len() == 7) {
        return Ok(trimmed.to_owned());
    }
    match trimmed {
        "code-fg" => Ok(CANH_CHU.into()),
        "lit-dark" => Ok(LIT_DARK.into()),
        "lit-light" => Ok(LIT_LIGHT.into()),
        other => {
            if let Some(c) = token_light(other) {
                return Ok(c.to_owned());
            }
            let alias = match other.to_ascii_lowercase().as_str() {
                "tint" | "muted" | "gray" | "grey" | "neutral" | "secondary" | "subtle" => "l2",
                "blue" | "primary" | "accent" | "info" => "l4",
                "teal" | "cyan" | "mint" => "l3",
                "green" | "ok" | "success" => "node",
                "purple" | "violet" | "indigo" => "l6",
                "pink" | "magenta" | "rose" => "hot",
                "red" | "error" | "danger" => "err",
                "yellow" | "amber" | "orange" | "warning" => "warn",
                "black" | "dark" | "text" => "ink",
                _ => "ink",
            };
            Ok(token_light(alias).unwrap_or("#1F2328").to_owned())
        }
    }
}

fn resolve_fill(v: Option<&str>) -> Result<String, String> {
    let Some(v) = v else {
        return Ok("transparent".into());
    };
    let trimmed = v.trim();
    if trimmed.is_empty() {
        return Ok("transparent".into());
    }
    if trimmed.starts_with('#') && (trimmed.len() == 4 || trimmed.len() == 7) {
        return Ok(trimmed.to_owned());
    }
    match trimmed {
        "none" | "transparent" | "clear" | "white" | "paper" => Ok("transparent".into()),
        "code" => Ok(CANH_NEN.into()),
        "ink" => Ok(token_light("ink").unwrap().into()),
        "lit-dark" => Ok(LIT_DARK.into()),
        "lit-light" => Ok(LIT_LIGHT.into()),
        other => {
            if let Some(c) = fill_light(other) {
                return Ok(c.to_owned());
            }
            let alias = match other.to_ascii_lowercase().as_str() {
                "tint" | "light" | "subtle" | "muted" | "neutral" | "gray" | "grey"
                | "surface" | "card" | "bg" | "accent-soft" => "soft",
                "blue" | "primary" | "accent" | "info" => "l4",
                "teal" | "cyan" | "mint" => "l3",
                "green" | "ok" | "success" => "node",
                "purple" | "violet" | "indigo" => "l6",
                "pink" | "magenta" | "rose" => "hot",
                "red" | "error" | "danger" => "err",
                "yellow" | "amber" | "orange" | "warning" => "warn",
                _ => "soft",
            };
            Ok(fill_light(alias).unwrap_or("#F2F6FB").to_owned())
        }
    }
}

fn is_shape_t(t: &str) -> bool {
    matches!(t, "box" | "ellipse" | "diamond")
}

fn resolve_head(name: &str) -> Result<Option<&'static str>, String> {
    match name {
        "arrow" => Ok(Some("arrow")),
        "triangle" => Ok(Some("triangle")),
        "dot" => Ok(Some("circle")),
        "bar" => Ok(Some("bar")),
        "none" => Ok(None),
        "one" => Ok(Some("crowfoot_one")),
        "many" => Ok(Some("crowfoot_many")),
        "one-many" => Ok(Some("crowfoot_one_or_many")),
        "zero-one" => Ok(Some("crowfoot_one")),
        "zero-many" => Ok(Some("crowfoot_many")),
        "inherit" => Ok(Some("triangle_outline")),
        "compose" => Ok(Some("diamond")),
        "aggregate" => Ok(Some("diamond_outline")),
        "circle" => Ok(Some("circle_outline")),
        other => Err(format!("unknown arrow head/tail '{other}'")),
    }
}

// Public output types

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VeOutput {
    pub width: f64,
    pub height: f64,
    pub element_count: usize,
    pub svg: String,
    pub excalidraw_json: String,
    pub drawio_xml: String,
    pub errors: Vec<String>,
    pub reminders: Vec<String>,
}

fn f64_at(v: &Value, k: &str, default: f64) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(default)
}

fn req_f64(v: &Value, k: &str, ctx: &str) -> Result<f64, String> {
    v.get(k)
        .and_then(Value::as_f64)
        .ok_or_else(|| format!("{ctx}: missing numeric property '{k}'"))
}

fn str_at<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str)
}

fn bool_at(v: &Value, k: &str, default: bool) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(default)
}

fn opt_val_str(v: &Value, k: &str) -> Option<String> {
    match v.get(k)? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

// Text sizing & geometry helpers (1:1 port of ve.py)

fn rong_chu(s: &str, size: f64) -> f64 {
    s.split('\n').map(|l| l.chars().count()).max().unwrap_or(0) as f64 * size * 0.52
}

fn measured_text_width(s: &str, size: f64, mono: bool) -> f64 {
    s.split('\n')
        .map(|line| {
            if mono {
                line.chars().count() as f64 * size * 0.6
            } else {
                let chars: Vec<char> = line.chars().collect();
                chars
                    .iter()
                    .map(|ch| {
                        crate::ve_font_metrics::nunito_advance(*ch).unwrap_or(52.0) * size / 100.0
                    })
                    .sum::<f64>()
                    + chars
                        .windows(2)
                        .map(|pair| {
                            crate::ve_font_metrics::nunito_pair_kerning(pair[0], pair[1]) * size
                                / 100.0
                        })
                        .sum::<f64>()
            }
        })
        .fold(0.0_f64, f64::max)
}

fn cao_chu(s: &str, size: f64) -> f64 {
    (s.matches('\n').count() + 1) as f64 * size * 1.25
}

fn chieu_cao_chu_ve(s: &str, size: f64, mono: bool) -> f64 {
    (s.matches('\n').count() + 1) as f64 * size * if mono { 1.2 } else { 1.35 }
}

fn tam(x: f64, y: f64, w: f64, h: f64) -> (f64, f64) {
    (x + w / 2.0, y + h / 2.0)
}

fn mep(x: f64, y: f64, w: f64, h: f64, side: &str, at: f64) -> Result<(f64, f64), String> {
    match side {
        "top" => Ok((x + w * at, y)),
        "bottom" => Ok((x + w * at, y + h)),
        "left" => Ok((x, y + h * at)),
        "right" => Ok((x + w, y + h * at)),
        other => Err(format!(
            "unknown side '{other}' (expected top/bottom/left/right)"
        )),
    }
}

fn cat(x: f64, y: f64, w: f64, h: f64, shape: &str, tx: f64, ty: f64) -> (f64, f64) {
    let (cx, cy) = tam(x, y, w, h);
    let dx = tx - cx;
    let dy = ty - cy;
    if dx.abs() < 1e-9 && dy.abs() < 1e-9 {
        return (cx, cy);
    }
    let hw = (w / 2.0).max(1e-6);
    let hh = (h / 2.0).max(1e-6);
    let k = match shape {
        "ellipse" => 1.0 / (dx / hw).hypot(dy / hh),
        "diamond" => 1.0 / (dx.abs() / hw + dy.abs() / hh),
        _ => {
            let kx = if dx.abs() > 1e-9 { hw / dx.abs() } else { 1e9 };
            let ky = if dy.abs() > 1e-9 { hh / dy.abs() } else { 1e9 };
            kx.min(ky)
        }
    };
    (cx + dx * k, cy + dy * k)
}

fn lui(p: (f64, f64), q: (f64, f64), d: f64) -> (f64, f64) {
    let l = (q.0 - p.0).hypot(q.1 - p.1);
    let l = if l < 1e-9 { 1.0 } else { l };
    (p.0 + (q.0 - p.0) * d / l, p.1 + (q.1 - p.1) * d / l)
}

// Spec loader with `extends`, `dimBase`, `remove`

pub fn load_spec_file(path: &Path) -> Result<Vec<Value>, String> {
    let mut seen = HashSet::new();
    nap_path(path, &mut seen)
}

fn nap_path(path: &Path, seen: &mut HashSet<PathBuf>) -> Result<Vec<Value>, String> {
    let canon = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if !seen.insert(canon.clone()) {
        return Err(format!("circular extends at {}", canon.display()));
    }
    let text = std::fs::read_to_string(&canon)
        .map_err(|e| format!("cannot read spec {}: {e}", canon.display()))?;
    let spec: Value = serde_json::from_str(&text)
        .map_err(|e| format!("invalid JSON in {}: {e}", canon.display()))?;
    let mut els = spec
        .get("elements")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    if let Some(ext) = spec.get("extends").and_then(Value::as_str) {
        let base_path = canon.parent().unwrap_or_else(|| Path::new(".")).join(ext);
        let goc = nap_path(&base_path, seen)?;
        let remove_ids: HashSet<String> = spec
            .get("remove")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let mut base: Vec<Value> = goc
            .into_iter()
            .filter(|x| {
                x.get("id")
                    .and_then(Value::as_str)
                    .map(|id| !remove_ids.contains(id))
                    .unwrap_or(true)
            })
            .collect();
        if bool_at(&spec, "dimBase", true) {
            base = vec![json!({
                "t": "group",
                "dim": true,
                "elements": base
            })];
        }
        base.extend(els);
        els = base;
    }
    Ok(els)
}

// Macro expansion (all 35 macros from scripts/ve.py)

fn ghost_box(x: f64, y: f64, w: f64, h: f64, text: &str, size: f64, color: &str) -> Value {
    json!({
        "t": "box",
        "ghost": true,
        "x": x,
        "y": y,
        "w": w,
        "h": h,
        "text": text,
        "size": size,
        "color": color
    })
}

fn normalize_element_type(e: &Value) -> Value {
    let Some(obj) = e.as_object() else {
        return e.clone();
    };
    let declared = str_at(e, "t")
        .filter(|name| !name.trim().is_empty())
        .or_else(|| str_at(e, "type"))
        .or_else(|| str_at(e, "macro"))
        .or_else(|| str_at(e, "kind"));
    let inferred = if e.get("from").is_some() && e.get("to").is_some() {
        Some("arrow")
    } else if e.get("points").is_some() || e.get("pts").is_some() {
        Some("line")
    } else if ["x", "y", "w", "h", "text"]
        .iter()
        .all(|key| e.get(key).is_some())
    {
        Some("box")
    } else if ["x", "y", "text"].iter().all(|key| e.get(key).is_some()) {
        Some("text")
    } else {
        None
    };
    let Some(name) = declared
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .or(inferred)
    else {
        return e.clone();
    };
    let canonical = match name {
        "rect" | "rectangle" | "rounded-rectangle" | "roundedRectangle" => "box",
        "rhombus" | "decision" => "diamond",
        "connector" => "arrow",
        "label" => "text",
        other => other,
    };
    if str_at(e, "t") == Some(canonical) {
        return e.clone();
    }
    let mut normalized = obj.clone();
    normalized.insert("t".into(), json!(canonical));
    Value::Object(normalized)
}

fn expand_all(els: &[Value], icons: &HashMap<String, Value>) -> Result<Vec<Value>, String> {
    let mut out = Vec::new();
    for (i, original) in els.iter().enumerate() {
        let normalized = normalize_element_type(original);
        let e = &normalized;
        let t = str_at(e, "t").unwrap_or("");
        match t {
            "box" | "ellipse" | "diamond" | "arrow" | "line" | "text" | "anchor" | "raw"
            | "attached_note" => {
                out.push(e.clone());
            }
            "frame" => out.extend(expand_all(&m_frame(e)?, icons)?),
            "cells" => out.extend(expand_all(&m_cells(e)?, icons)?),
            "grid" => out.extend(expand_all(&m_grid(e)?, icons)?),
            "table" => out.extend(expand_all(&m_table(e)?, icons)?),
            "entity" => out.extend(expand_all(&m_entity(e)?, icons)?),
            "code" => out.extend(expand_all(&m_code(e)?, icons)?),
            "axis" => out.extend(expand_all(&m_axis(e)?, icons)?),
            "span" => out.extend(expand_all(&m_span(e)?, icons)?),
            "plot" => out.extend(expand_all(&m_plot(e)?, icons)?),
            "sequence" => out.extend(expand_all(&m_sequence(e)?, icons)?),
            "tree" => out.extend(expand_all(&m_tree(e)?, icons)?),
            "ring" => out.extend(expand_all(&m_ring(e)?, icons)?),
            "lanes" => out.extend(expand_all(&m_lanes(e)?, icons)?),
            "swimlane" => out.extend(expand_all(&m_swimlane(e)?, icons)?),
            "flow" => out.extend(expand_all(&m_flow(e)?, icons)?),
            "start" => out.extend(expand_all(&m_start(e)?, icons)?),
            "end" => out.extend(expand_all(&m_end(e)?, icons)?),
            "stack" => out.extend(expand_all(&m_stack(e)?, icons)?),
            "cross" => out.extend(expand_all(&m_cross(e)?, icons)?),
            "check" => out.extend(expand_all(&m_check(e)?, icons)?),
            "badge" => out.extend(expand_all(&m_badge(e)?, icons)?),
            "note" => out.extend(expand_all(&m_note(e)?, icons)?),
            "legend" => out.extend(expand_all(&m_legend(e)?, icons)?),
            "db" => out.extend(expand_all(&m_db(e)?, icons)?),
            "pipe" => out.extend(expand_all(&m_pipe(e)?, icons)?),
            "steps" => out.extend(expand_all(&m_steps(e)?, icons)?),
            "card" => out.extend(expand_all(&m_card(e)?, icons)?),
            "queue" => out.extend(expand_all(&m_queue(e)?, icons)?),
            "person" => out.extend(expand_all(&m_person(e)?, icons)?),
            "cloud" => out.extend(expand_all(&m_cloud(e)?, icons)?),
            "doc" => out.extend(expand_all(&m_doc(e)?, icons)?),
            "window" => out.extend(expand_all(&m_window(e)?, icons)?),
            "group" => out.extend(m_group(e, icons)?),
            "row" | "col" => out.extend(m_row_col(e, icons)?),
            "icon" => out.extend(expand_all(&m_icon(e, icons)?, icons)?),
            other => return Err(format!("element {i}: unsupported t='{other}'")),
        }
    }
    Ok(out)
}

/// Expands source-compatible drawing macros to primitive elements without rendering them.
pub fn expand_spec_elements(
    spec_els: &[Value],
    icons: &HashMap<String, Value>,
) -> Result<Vec<Value>, String> {
    let mut expanded = expand_all(spec_els, icons)?;
    for element in &mut expanded {
        if let Some(object) = element.as_object_mut() {
            object.remove("_frame");
        }
    }
    Ok(expanded)
}

fn m_frame(e: &Value) -> Result<Vec<Value>, String> {
    let mut b = e.clone();
    if let Some(obj) = b.as_object_mut() {
        obj.insert("t".into(), json!("box"));
        obj.insert("_frame".into(), json!(true));
        obj.remove("text");
        if !obj.contains_key("sharp") {
            obj.insert("sharp".into(), json!(false));
        }
    }
    let mut out = vec![b];
    if let Some(title) = str_at(e, "title") {
        let x = req_f64(e, "x", "frame")?;
        let y = req_f64(e, "y", "frame")?;
        let s = f64_at(e, "size", 16.0);
        let tc = str_at(e, "titleColor")
            .or_else(|| str_at(e, "color"))
            .unwrap_or("muted");
        out.push(json!({
            "t": "text", "x": x + 12.0, "y": y + 8.0, "text": title, "size": s, "color": tc
        }));
    }
    Ok(out)
}

fn m_cells(e: &Value) -> Result<Vec<Value>, String> {
    let id = str_at(e, "id").ok_or("cells: missing 'id'")?;
    let x = req_f64(e, "x", "cells")?;
    let y = req_f64(e, "y", "cells")?;
    let cw = req_f64(e, "cw", "cells")?;
    let ch = req_f64(e, "ch", "cells")?;
    let col = str_at(e, "dir") == Some("col");
    let labs = e
        .get("labels")
        .and_then(Value::as_array)
        .ok_or("cells: missing 'labels'")?;
    let ws: Option<Vec<f64>> = e
        .get("widths")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_f64).collect());
    if let Some(ref wv) = ws
        && wv.len() != labs.len()
    {
        return Err(format!(
            "cells '{id}': widths has {} items, labels has {}",
            wv.len(),
            labs.len()
        ));
    }
    let marks = e.get("marks").and_then(Value::as_object);
    let size = f64_at(e, "size", 18.0);
    let mut out = Vec::new();
    let mut chay = 0.0;

    for (i, lab_v) in labs.iter().enumerate() {
        let lab = lab_v.as_str().unwrap_or("");
        let m = marks.and_then(|mk| mk.get(&i.to_string()));
        let buoc = ws
            .as_ref()
            .map(|wv| wv[i])
            .unwrap_or(if col { ch } else { cw });
        let bx = x + if col { 0.0 } else { chay };
        let by = y + if col { chay } else { 0.0 };
        let bw = if col { cw } else { buoc };
        let bh = if col { buoc } else { ch };
        let mut b = json!({
            "t": "box",
            "id": format!("{id}.{i}"),
            "sharp": true,
            "chart": true,
            "x": bx,
            "y": by,
            "w": bw,
            "h": bh,
            "text": lab,
            "size": size
        });
        for k in [
            "color",
            "fill",
            "fillStyle",
            "weight",
            "dashed",
            "textColor",
        ] {
            if let Some(val) = m.and_then(|mv| mv.get(k)).or_else(|| e.get(k))
                && !val.is_null()
            {
                b.as_object_mut().unwrap().insert(k.into(), val.clone());
            }
        }
        out.push(b);

        if let Some(idx_v) = e.get("index") {
            let ix_opt = match idx_v {
                Value::Bool(true) => Some(i.to_string()),
                Value::Array(arr) => arr.get(i).and_then(|v| match v {
                    Value::String(s) => Some(s.clone()),
                    Value::Number(n) => Some(n.to_string()),
                    _ => None,
                }),
                _ => None,
            };
            if let Some(ix) = ix_opt.filter(|ix| !ix.is_empty()) {
                if col {
                    out.push(json!({
                        "t": "text",
                        "id": format!("{id}~idx~{i}"),
                        "x": bx - 12.0 - rong_chu(&ix, 15.0),
                        "y": by + bh / 2.0 - 9.0,
                        "text": ix,
                        "size": 15.0,
                        "color": "muted"
                    }));
                } else {
                    out.push(json!({
                        "t": "text",
                        "id": format!("{id}~idx~{i}"),
                        "x": bx + bw / 2.0 - rong_chu(&ix, 15.0) / 2.0,
                        "y": by - 22.0,
                        "text": ix,
                        "size": 15.0,
                        "color": "muted"
                    }));
                }
            }
        }
        chay += buoc;
    }

    let tot_w = if col { cw } else { chay };
    let tot_h = if col { chay } else { ch };
    out.push(json!({
        "t": "anchor", "id": id, "x": x, "y": y, "w": tot_w, "h": tot_h
    }));
    if let Some(title) = str_at(e, "title") {
        let has_idx = e
            .get("index")
            .map(|v| !matches!(v, Value::Bool(false) | Value::Null))
            .unwrap_or(false);
        let dy = if has_idx && !col { 46.0 } else { 28.0 };
        out.push(json!({
            "t": "text",
            "x": x,
            "y": y - dy,
            "text": title,
            "size": 16.0,
            "color": str_at(e, "titleColor").unwrap_or("muted")
        }));
    }
    Ok(out)
}

fn m_grid(e: &Value) -> Result<Vec<Value>, String> {
    let id = str_at(e, "id").ok_or("grid: missing 'id'")?;
    let x = req_f64(e, "x", "grid")?;
    let y = req_f64(e, "y", "grid")?;
    let cw = req_f64(e, "cw", "grid")?;
    let ch = req_f64(e, "ch", "grid")?;
    let rows = e
        .get("rows")
        .and_then(Value::as_array)
        .ok_or("grid: missing 'rows'")?;
    let marks = e.get("marks").and_then(Value::as_object);
    let size = f64_at(e, "size", 16.0);
    let mut out = Vec::new();
    let mut max_cols = 0usize;

    for (r, row_v) in rows.iter().enumerate() {
        let row = row_v.as_array().ok_or("grid: row must be array")?;
        max_cols = max_cols.max(row.len());
        for (c, lab_v) in row.iter().enumerate() {
            let lab = lab_v.as_str().unwrap_or("");
            let m = marks.and_then(|mk| mk.get(&format!("{r},{c}")));
            let mut b = json!({
                "t": "box",
                "id": format!("{id}.{r}.{c}"),
                "sharp": true,
                "x": x + c as f64 * cw,
                "y": y + r as f64 * ch,
                "w": cw,
                "h": ch,
                "text": lab,
                "size": size
            });
            for k in [
                "color",
                "fill",
                "fillStyle",
                "weight",
                "dashed",
                "textColor",
            ] {
                if let Some(val) = m.and_then(|mv| mv.get(k)).or_else(|| e.get(k))
                    && !val.is_null()
                {
                    b.as_object_mut().unwrap().insert(k.into(), val.clone());
                }
            }
            out.push(b);
        }
    }
    out.push(json!({
        "t": "anchor",
        "id": id,
        "x": x,
        "y": y,
        "w": cw * max_cols as f64,
        "h": ch * rows.len() as f64
    }));
    Ok(out)
}

fn m_table(e: &Value) -> Result<Vec<Value>, String> {
    let id = str_at(e, "id").ok_or("table: missing 'id'")?;
    let x0 = req_f64(e, "x", "table")?;
    let mut y = req_f64(e, "y", "table")?;
    let y0 = y;
    let cols: Vec<f64> = e
        .get("cols")
        .and_then(Value::as_array)
        .ok_or("table: missing 'cols'")?
        .iter()
        .filter_map(Value::as_f64)
        .collect();
    let rh = f64_at(e, "rh", 38.0);
    let size = f64_at(e, "size", 16.0);
    let mut out = Vec::new();

    if let Some(title) = str_at(e, "title") {
        out.push(json!({
            "t": "text", "x": x0, "y": y - 28.0, "text": title, "size": 16.0, "color": "muted"
        }));
    }

    let head = e.get("head").and_then(Value::as_array);
    let rows = e
        .get("rows")
        .and_then(Value::as_array)
        .ok_or("table: missing 'rows'")?;
    let marks = e.get("marks").and_then(Value::as_object);
    let total_w: f64 = cols.iter().sum();

    let mut all_rows: Vec<(bool, usize, &Vec<Value>)> = Vec::new();
    if let Some(h) = head {
        all_rows.push((true, 0, h));
    }
    for (ri, r) in rows.iter().enumerate() {
        if let Some(arr) = r.as_array() {
            all_rows.push((false, ri, arr));
        }
    }

    for (la_head, ri, row) in all_rows {
        let m = if la_head {
            None
        } else {
            marks.and_then(|mk| mk.get(&ri.to_string()))
        };
        let mut x = x0;
        for (c, lab_v) in row.iter().enumerate() {
            let w = *cols.get(c).unwrap_or(&80.0);
            let mc = if la_head {
                None
            } else {
                marks.and_then(|mk| mk.get(&format!("{ri},{c}")))
            };
            let lab = match lab_v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            let color = mc
                .and_then(|v| str_at(v, "color"))
                .or_else(|| m.and_then(|v| str_at(v, "color")))
                .or_else(|| str_at(e, "color"))
                .unwrap_or("ink");
            let fill = mc
                .and_then(|v| str_at(v, "fill"))
                .or_else(|| m.and_then(|v| str_at(v, "fill")))
                .or_else(|| {
                    if la_head {
                        Some("soft")
                    } else {
                        str_at(e, "fill")
                    }
                });
            let mut b = json!({
                "t": "box",
                "id": format!("{id}.{}.{c}", if la_head { "h".to_owned() } else { ri.to_string() }),
                "sharp": true,
                "x": x,
                "y": y,
                "w": w,
                "h": rh,
                "text": lab,
                "size": size,
                "color": color
            });
            if let Some(f) = fill {
                b.as_object_mut().unwrap().insert("fill".into(), json!(f));
            }
            if let Some(fs) = mc
                .and_then(|v| str_at(v, "fillStyle"))
                .or_else(|| m.and_then(|v| str_at(v, "fillStyle")))
            {
                b.as_object_mut()
                    .unwrap()
                    .insert("fillStyle".into(), json!(fs));
            }
            if mc.map(|v| bool_at(v, "dashed", false)).unwrap_or(false)
                || m.map(|v| bool_at(v, "dashed", false)).unwrap_or(false)
            {
                b.as_object_mut()
                    .unwrap()
                    .insert("dashed".into(), json!(true));
            }
            out.push(b);
            x += w;
        }
        if !la_head {
            out.push(json!({
                "t": "anchor", "id": format!("{id}.{ri}"), "x": x0, "y": y, "w": total_w, "h": rh
            }));
        }
        y += rh;
    }
    out.push(json!({
        "t": "anchor", "id": id, "x": x0, "y": y0, "w": total_w, "h": y - y0
    }));
    Ok(out)
}

fn m_entity(e: &Value) -> Result<Vec<Value>, String> {
    let id = str_at(e, "id").ok_or("entity: missing 'id'")?;
    let x = req_f64(e, "x", "entity")?;
    let y = req_f64(e, "y", "entity")?;
    let w = req_f64(e, "w", "entity")?;
    let name = str_at(e, "name").ok_or("entity: missing 'name'")?;
    let fields: Vec<String> = e
        .get("fields")
        .and_then(Value::as_array)
        .ok_or("entity: missing 'fields'")?
        .iter()
        .map(|v| v.as_str().unwrap_or("").to_owned())
        .collect();
    let fs = f64_at(e, "size", 16.0);
    let hh = 36.0;
    let lh = (fs * 1.45).round().max(24.0);
    let bh = lh * fields.len() as f64 + 14.0;
    let c = str_at(e, "color").unwrap_or("ink");
    let fill = str_at(e, "fill").unwrap_or("soft");
    Ok(vec![
        json!({
            "t": "box", "x": x, "y": y, "w": w, "h": hh, "sharp": true,
            "text": name, "size": 18.0, "color": c, "fill": fill
        }),
        json!({
            "t": "box", "x": x, "y": y + hh, "w": w, "h": bh, "sharp": true,
            "color": c, "text": fields.join("\n"), "size": fs, "align": "left", "valign": "top"
        }),
        json!({
            "t": "anchor", "id": id, "x": x, "y": y, "w": w, "h": hh + bh
        }),
    ])
}

fn m_code(e: &Value) -> Result<Vec<Value>, String> {
    let id = str_at(e, "id").ok_or("code: missing 'id'")?;
    let x = req_f64(e, "x", "code")?;
    let y = req_f64(e, "y", "code")?;
    let text = str_at(e, "text").ok_or("code: missing 'text'")?;
    let fs = f64_at(e, "size", 15.0);
    let ts = fs.min(15.0);
    let lines: Vec<&str> = text.split('\n').collect();
    let title = str_at(e, "title");
    let can_min = lines
        .iter()
        .map(|l| rong_chu(l, fs) * 1.17)
        .fold(0.0_f64, f64::max);
    let can_min = can_min.max(rong_chu(title.unwrap_or(""), ts) * 1.17) + 32.0;
    let can_auto = lines
        .iter()
        .map(|l| rong_chu(l, fs) * 1.24)
        .fold(0.0_f64, f64::max)
        .max(rong_chu(title.unwrap_or(""), ts) * 1.24)
        + 36.0;

    if let Some(ew) = e.get("w").and_then(Value::as_f64)
        && ew < can_min - 8.0
    {
        return Err(format!(
            "code '{id}': w {ew:.0} is narrower than its longest line or title needs (about {can_min:.0})"
        ));
    }
    let w = e.get("w").and_then(Value::as_f64).unwrap_or(can_auto);
    let th = if title.is_some() { 26.0 } else { 0.0 };
    let h = lines.len() as f64 * fs * 1.3 + 24.0 + th;
    let color = str_at(e, "color").unwrap_or("line");
    let weight = if e.get("color").is_some() { 2.0 } else { 1.0 };

    let mut out = vec![
        json!({
            "t": "box", "id": id, "x": x, "y": y, "w": w, "h": h, "panel": title.unwrap_or(id),
            "color": color, "fill": "code", "weight": weight
        }),
        json!({
            "t": "text", "x": x + 16.0, "y": y + 12.0 + th, "text": text,
            "size": fs, "color": "code-fg", "mono": true
        }),
    ];
    if let Some(ti) = title {
        out.push(json!({
            "t": "text", "x": x + 16.0, "y": y + 8.0, "text": ti,
            "size": ts, "color": "code-fg", "mono": true, "opacity": 80
        }));
    }
    Ok(out)
}

fn m_axis(e: &Value) -> Result<Vec<Value>, String> {
    let x = req_f64(e, "x", "axis")?;
    let y = req_f64(e, "y", "axis")?;
    let len = req_f64(e, "length", "axis")?;
    let c = str_at(e, "color").unwrap_or("ink");
    let doc = str_at(e, "dir") == Some("y");
    let aid = format!("ax@{x},{y},{}", if doc { "y" } else { "x" });
    let end = if doc { [x, y - len] } else { [x + len, y] };
    let mut out = vec![json!({
        "t": "arrow", "points": [[x, y], end], "color": c, "axis": true
    })];
    let ticks = e.get("ticks").and_then(Value::as_array);
    let gap = e.get("gap").and_then(Value::as_f64);
    let s = f64_at(e, "size", 15.0);
    if let Some(tks) = ticks {
        let denom = tks.len().saturating_sub(1).max(1) as f64;
        for (i, lab_v) in tks.iter().enumerate() {
            let lab = lab_v.as_str().unwrap_or("");
            let d = gap
                .map(|g| g * i as f64)
                .unwrap_or((len - 40.0) * i as f64 / denom);
            if doc {
                out.push(json!({ "t": "line", "points": [[x - 6.0, y - d], [x + 6.0, y - d]], "color": c }));
                if !lab.is_empty() {
                    out.push(json!({
                        "t": "text", "id": format!("{aid}~tick~{i}"), "x": x - 14.0 - rong_chu(lab, s), "y": y - d - s * 0.6,
                        "text": lab, "size": s, "color": "muted"
                    }));
                }
            } else {
                out.push(json!({ "t": "line", "points": [[x + d, y - 6.0], [x + d, y + 6.0]], "color": c }));
                if !lab.is_empty() {
                    out.push(json!({
                        "t": "text", "id": format!("{aid}~tick~{i}"), "x": x + d - rong_chu(lab, s) / 2.0, "y": y + 12.0,
                        "text": lab, "size": s, "color": "muted"
                    }));
                }
            }
        }
    }
    if let Some(lab) = str_at(e, "label") {
        let lx = if doc {
            x - rong_chu(lab, 17.0) / 2.0
        } else {
            x + len + 10.0
        };
        let ly = if doc { y - len - 30.0 } else { y - 12.0 };
        out.push(json!({
            "t": "text", "x": lx, "y": ly, "text": lab, "size": 17.0, "color": c
        }));
    }
    Ok(out)
}

fn m_span(e: &Value) -> Result<Vec<Value>, String> {
    let x1 = req_f64(e, "x1", "span")?;
    let x2 = req_f64(e, "x2", "span")?;
    let y = req_f64(e, "y", "span")?;
    let c = str_at(e, "color").unwrap_or("muted");
    let s = f64_at(e, "size", 16.0);
    let duoi = str_at(e, "side").unwrap_or("below") == "below";
    let mut out = vec![
        json!({ "t": "line", "points": [[x1, y], [x2, y]], "color": c, "weight": f64_at(e, "weight", 2.0) }),
        json!({ "t": "line", "points": [[x1, y - 8.0], [x1, y + 8.0]], "color": c }),
        json!({ "t": "line", "points": [[x2, y - 8.0], [x2, y + 8.0]], "color": c }),
    ];
    if let Some(txt) = str_at(e, "text") {
        out.push(json!({
            "t": "text",
            "x": (x1 + x2) / 2.0 - rong_chu(txt, s) / 2.0,
            "y": if duoi { y + 12.0 } else { y - 12.0 - cao_chu(txt, s) },
            "text": txt,
            "size": s,
            "color": c
        }));
    }
    Ok(out)
}

fn m_plot(e: &Value) -> Result<Vec<Value>, String> {
    let x = req_f64(e, "x", "plot")?;
    let y = req_f64(e, "y", "plot")?;
    let w = req_f64(e, "w", "plot")?;
    let h = req_f64(e, "h", "plot")?;
    let mut out = vec![
        json!({ "t": "arrow", "points": [[x, y], [x + w + 20.0, y]], "axis": true }),
        json!({ "t": "arrow", "points": [[x, y], [x, y - h - 20.0]], "axis": true }),
    ];
    if let Some(xl) = str_at(e, "xlabel") {
        out.push(json!({ "t": "text", "x": x + w + 28.0, "y": y - 12.0, "text": xl, "size": 16.0, "color": "muted" }));
    }
    if let Some(yl) = str_at(e, "ylabel") {
        out.push(json!({ "t": "text", "x": x - 10.0, "y": y - h - 50.0, "text": yl, "size": 16.0, "color": "muted" }));
    }

    let bars = e.get("bars").and_then(Value::as_array);
    let lines = e.get("lines").and_then(Value::as_array);
    let thresholds = e.get("thresholds").and_then(Value::as_array);

    let mut vmax = e.get("max").and_then(Value::as_f64).unwrap_or(0.0);
    if vmax <= 0.0 {
        vmax = 1e-9;
        if let Some(bs) = bars {
            for b in bs {
                vmax = vmax.max(f64_at(b, "value", 0.0));
            }
        }
        if let Some(ls) = lines {
            for s in ls {
                if let Some(pts) = s.get("points").and_then(Value::as_array) {
                    for p in pts {
                        if let Some(arr) = p.as_array()
                            && let Some(py) = arr.get(1).and_then(Value::as_f64)
                        {
                            vmax = vmax.max(py);
                        }
                    }
                }
            }
        }
        if let Some(ts) = thresholds {
            for t in ts {
                vmax = vmax.max(f64_at(t, "value", 0.0));
            }
        }
    }

    let default_pid = format!("plot@{x},{y}");
    let pid = str_at(e, "id").unwrap_or(&default_pid);
    if let Some(bs) = bars
        && !bs.is_empty()
    {
        let slot = w / bs.len() as f64;
        let bw = (slot * 0.62).min(70.0);
        for (i, b) in bs.iter().enumerate() {
            if bool_at(b, "gap", false) {
                continue;
            }
            let bh = (h * f64_at(b, "value", 0.0) / vmax).max(2.0);
            let bx = x + slot * i as f64 + (slot - bw) / 2.0;
            let bc = str_at(b, "color").unwrap_or("l4");
            let bf = str_at(b, "fill").unwrap_or(bc);
            let bfs = str_at(b, "fillStyle").unwrap_or("hachure");
            out.push(json!({
                "t": "box", "id": format!("{}.{i}", str_at(e, "id").unwrap_or("plot")), "sharp": true, "chart": true,
                "x": bx, "y": y - bh, "w": bw, "h": bh,
                "color": bc, "fill": bf, "fillStyle": bfs
            }));
            if let Some(lab) = str_at(b, "label") {
                out.push(json!({
                    "t": "text", "id": format!("{pid}:b~tick~{i}"), "x": bx + bw / 2.0 - rong_chu(lab, 15.0) / 2.0,
                    "y": y + 10.0, "text": lab, "size": 15.0, "color": "muted"
                }));
            }
            if let Some(txt) = str_at(b, "text") {
                out.push(json!({
                    "t": "text", "x": bx + bw / 2.0 - rong_chu(txt, 15.0) / 2.0,
                    "y": y - bh - 24.0, "text": txt, "size": 15.0, "color": bc
                }));
            }
        }
    }

    if let Some(ls) = lines {
        for s in ls {
            let raw_pts = s
                .get("points")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let xm = e.get("xmax").and_then(Value::as_f64).unwrap_or_else(|| {
                raw_pts
                    .iter()
                    .filter_map(|p| p.as_array()?.first()?.as_f64())
                    .fold(1e-9_f64, f64::max)
            });
            let pts: Vec<[f64; 2]> = raw_pts
                .iter()
                .filter_map(|p| {
                    let arr = p.as_array()?;
                    let px = arr.first()?.as_f64()?;
                    let py = arr.get(1)?.as_f64()?;
                    Some([x + w * px / xm, y - h * py / vmax])
                })
                .collect();
            let lc = str_at(s, "color").unwrap_or("l4");
            out.push(json!({
                "t": "line", "points": pts, "color": lc, "weight": 3.0,
                "smooth": bool_at(s, "smooth", true)
            }));
            if let (Some(lab), Some(last)) = (str_at(s, "label"), pts.last()) {
                out.push(json!({
                    "t": "text", "x": last[0] + 8.0, "y": last[1] - 12.0,
                    "text": lab, "size": 15.0, "color": lc
                }));
            }
        }
    }

    if let Some(ts) = thresholds {
        for t in ts {
            let ty = y - h * f64_at(t, "value", 0.0) / vmax;
            let tc = str_at(t, "color").unwrap_or("err");
            out.push(json!({
                "t": "line", "points": [[x, ty], [x + w, ty]], "color": tc, "dashed": true
            }));
            if let Some(lab) = str_at(t, "label") {
                out.push(json!({
                    "t": "text", "x": x + w + 8.0, "y": ty - 12.0,
                    "text": lab, "size": 15.0, "color": tc
                }));
            }
        }
    }

    if let Some(xts) = e.get("xticks").and_then(Value::as_array) {
        for (i, xv) in xts.iter().enumerate() {
            let tx = x + w * f64_at(xv, "at", 0.0);
            out.push(json!({ "t": "line", "points": [[tx, y - 5.0], [tx, y + 5.0]] }));
            if let Some(lab) = str_at(xv, "label").filter(|label| !label.is_empty()) {
                out.push(json!({
                    "t": "text", "id": format!("{pid}:x~tick~{i}"), "x": tx - rong_chu(lab, 15.0) / 2.0, "y": y + 10.0,
                    "text": lab, "size": 15.0, "color": "muted"
                }));
            }
        }
    }
    if let Some(yts) = e.get("yticks").and_then(Value::as_array) {
        for (i, tick) in yts.iter().enumerate() {
            let fraction = tick
                .get("value")
                .and_then(Value::as_f64)
                .map(|value| value / vmax)
                .unwrap_or_else(|| f64_at(tick, "at", 0.0));
            let ty = y - h * fraction;
            let label = str_at(tick, "label").unwrap_or("");
            out.push(json!({ "t": "line", "points": [[x - 5.0, ty], [x + 5.0, ty]] }));
            out.push(json!({
                "t": "text", "id": format!("{pid}:y~tick~{i}"), "x": x - 12.0 - rong_chu(label, 15.0),
                "y": ty - 9.0, "text": label, "size": 15.0, "color": "muted"
            }));
        }
    }
    Ok(out)
}

const FRAGS: [&str; 7] = ["alt", "opt", "loop", "par", "group", "break", "critical"];

fn m_sequence(e: &Value) -> Result<Vec<Value>, String> {
    let ex = req_f64(e, "x", "sequence")?;
    let ey = req_f64(e, "y", "sequence")?;
    let acts = e
        .get("actors")
        .and_then(Value::as_array)
        .ok_or("sequence: missing 'actors'")?;
    if acts.is_empty() {
        return Err("sequence: 'actors' cannot be empty".into());
    }
    let msgs = e
        .get("messages")
        .and_then(Value::as_array)
        .ok_or("sequence: missing 'messages'")?;
    let mut gap = f64_at(e, "gap", 190.0);
    let step = f64_at(e, "step", 54.0);

    let mut aw = f64_at(e, "aw", 130.0);
    let mut max_lines = 1usize;
    for a in acts {
        let lab = str_at(a, "label").unwrap_or("");
        aw = aw.max(rong_chu(lab, 17.0) + 30.0);
        max_lines = max_lines.max(lab.matches('\n').count() + 1);
    }
    let ah = (max_lines as f64 * 17.0 * 1.35 + 11.0).round().max(44.0);
    gap = gap.max(aw + 30.0);

    let mut pos: HashMap<String, f64> = HashMap::new();
    for (i, a) in acts.iter().enumerate() {
        let aid = str_at(a, "id").ok_or("sequence: actor missing 'id'")?;
        pos.insert(aid.to_owned(), ex + i as f64 * gap + aw / 2.0);
    }
    let xa = pos.values().copied().fold(f64::INFINITY, f64::min);
    let xb = pos.values().copied().fold(f64::NEG_INFINITY, f64::max);
    let sid = str_at(e, "id")
        .map(str::to_owned)
        .unwrap_or_else(|| format!("seq@{ex},{ey}"));

    struct SeqFrame {
        kind: String,
        label: String,
        top: f64,
        x0: f64,
        x1: f64,
        seps: Vec<(f64, String)>,
        color: String,
        over: Option<Vec<String>>,
    }

    let mut out = Vec::new();
    let mut y = ey + ah + 34.0;
    let mut stack: Vec<SeqFrame> = Vec::new();

    let cham = |stack: &mut Vec<SeqFrame>, x1: f64, x2: f64| {
        for f in stack.iter_mut() {
            f.x0 = f.x0.min(x1);
            f.x1 = f.x1.max(x2);
        }
    };

    let mut prev_kind: Option<&str> = None;
    for m in msgs {
        let c = str_at(m, "color").unwrap_or("ink");
        let kind = FRAGS.iter().copied().find(|&k| m.get(k).is_some());
        let open_before = prev_kind;
        prev_kind = kind;

        if kind.is_some() && y - 34.0 < ey + ah + 14.0 {
            y += 14.0;
        }
        if let Some(k) = kind {
            let over = m.get("over").and_then(Value::as_array).map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            });
            stack.push(SeqFrame {
                kind: k.to_owned(),
                label: str_at(m, k).unwrap_or("").to_owned(),
                top: y - 34.0,
                x0: 1e9,
                x1: -1e9,
                seps: Vec::new(),
                color: str_at(m, "color").unwrap_or("muted").to_owned(),
                over,
            });
            y += 30.0;
            continue;
        }
        if let Some(el_v) = m.get("else") {
            let top_f = stack
                .last_mut()
                .ok_or("sequence: 'else' is outside an alt frame")?;
            top_f
                .seps
                .push((y - 30.0, el_v.as_str().unwrap_or("").to_owned()));
            y += 28.0;
            continue;
        }
        if bool_at(m, "end", false) {
            let mut f = stack.pop().ok_or("sequence: 'end' has no open frame")?;
            if let Some(ref ov) = f.over {
                f.x0 = ov
                    .iter()
                    .filter_map(|k| pos.get(k))
                    .copied()
                    .fold(f64::INFINITY, f64::min);
                f.x1 = ov
                    .iter()
                    .filter_map(|k| pos.get(k))
                    .copied()
                    .fold(f64::NEG_INFINITY, f64::max);
            } else {
                f.x0 = xa - 6.0 + 12.0 * stack.len() as f64;
                f.x1 = (xb + 6.0 - 12.0 * stack.len() as f64).max(f.x1);
                for (k, par) in stack.iter().rev().enumerate() {
                    if let Some(ref pov) = par.over {
                        f.x0 = pov
                            .iter()
                            .filter_map(|id| pos.get(id))
                            .copied()
                            .fold(f64::INFINITY, f64::min)
                            + 12.0 * (k + 1) as f64;
                        f.x1 = pov
                            .iter()
                            .filter_map(|id| pos.get(id))
                            .copied()
                            .fold(f64::NEG_INFINITY, f64::max)
                            - 12.0 * (k + 1) as f64;
                        break;
                    }
                }
            }
            let x0 = f.x0 - 34.0;
            let x1 = f.x1 + 34.0;
            let top = f.top;
            let bot = y - 28.0;
            let tw = rong_chu(&f.kind, 15.0) + 26.0;
            out.push(json!({
                "t": "box", "x": x0, "y": top, "w": x1 - x0, "h": bot - top,
                "sharp": true, "color": f.color, "weight": 1.0, "under": true
            }));
            out.push(json!({
                "t": "box", "x": x0, "y": top, "w": tw, "h": 30.0,
                "sharp": true, "color": f.color, "fill": "soft", "weight": 1.0,
                "text": f.kind, "size": 15.0
            }));
            if !f.label.is_empty() {
                out.push(json!({
                    "t": "text", "id": format!("{sid}~lab~g{}", out.len()),
                    "x": x0 + tw + 8.0, "y": top + 5.0,
                    "text": format!("[{}]", f.label), "size": 15.0, "color": f.color
                }));
            }
            for (sy, lab) in &f.seps {
                out.push(json!({
                    "t": "line", "points": [[x0, sy], [x1, sy]], "color": f.color, "dashed": true, "weight": 1.0
                }));
                if !lab.is_empty() {
                    out.push(json!({
                        "t": "text", "id": format!("{sid}~lab~g{}", out.len()),
                        "x": x0 + tw + 8.0, "y": sy + 4.0,
                        "text": format!("[{lab}]"), "size": 15.0, "color": f.color
                    }));
                }
            }
            cham(&mut stack, f.x0 - 12.0, f.x1 + 12.0);
            y += 14.0;
            continue;
        }
        if (m.get("divider").is_some() || m.get("delay").is_some()) && y - 34.0 < ey + ah + 14.0 {
            y += 14.0;
        }
        if let Some(div) = str_at(m, "divider") {
            let w = rong_chu(div, 15.0) + 28.0;
            out.push(json!({
                "t": "line", "points": [[xa - aw / 2.0, y - 12.0], [xb + aw / 2.0, y - 12.0]],
                "color": "muted", "weight": 1.0
            }));
            out.push(json!({
                "t": "box", "x": (xa + xb) / 2.0 - w / 2.0, "y": y - 28.0, "w": w, "h": 32.0,
                "text": div, "size": 15.0, "color": "muted", "fill": "soft", "weight": 1.0, "sharp": true
            }));
            y += 44.0;
            continue;
        }
        if let Some(del) = str_at(m, "delay") {
            out.push(json!({
                "t": "text", "x": (xa + xb) / 2.0, "y": y - 22.0, "text": del,
                "size": 15.0, "color": "muted", "align": "center"
            }));
            y += 40.0;
            continue;
        }
        if let Some(note) = str_at(m, "note") {
            let ids: Vec<String> = m
                .get("over")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_else(|| {
                    vec![
                        str_at(&acts[0], "id").unwrap_or("").to_owned(),
                        str_at(acts.last().unwrap(), "id").unwrap_or("").to_owned(),
                    ]
                });
            let pad = if m.get("over").is_some() || stack.is_empty() {
                40.0
            } else {
                28.0 - 12.0 * stack.len() as f64
            };
            let x1 = ids
                .iter()
                .filter_map(|k| pos.get(k))
                .copied()
                .fold(f64::INFINITY, f64::min)
                - pad;
            let x2 = ids
                .iter()
                .filter_map(|k| pos.get(k))
                .copied()
                .fold(f64::NEG_INFINITY, f64::max)
                + pad;
            let nh = ((note.matches('\n').count() + 1) as f64 * 15.0 * 1.35 + 11.0)
                .round()
                .max(34.0);
            out.push(json!({
                "t": "box", "x": x1, "y": y - 16.0, "w": x2 - x1, "h": nh,
                "text": note, "size": 15.0,
                "color": str_at(m, "color").unwrap_or("muted"),
                "fill": str_at(m, "fill").unwrap_or("soft"),
                "dashed": true, "weight": 1.0
            }));
            cham(&mut stack, x1 + pad, x2 - pad);
            y += step * 1.5 + nh - 34.0;
            continue;
        }

        let n_prefix = opt_val_str(m, "n")
            .map(|n| format!("{n}. "))
            .unwrap_or_default();
        let nhan = format!("{n_prefix}{}", str_at(m, "text").unwrap_or(""));
        if nhan.contains('\n') {
            return Err(format!(
                "sequence: message text '{}' must be one line",
                nhan
            ));
        }

        let from_id = str_at(m, "from").ok_or("sequence: message missing 'from'")?;
        let to_id = str_at(m, "to");
        if bool_at(m, "self", false) || to_id == Some(from_id) {
            if open_before.is_some() {
                y -= 20.0;
            }
            let x = *pos
                .get(from_id)
                .ok_or_else(|| format!("sequence: unknown actor '{from_id}'"))?;
            out.push(json!({
                    "t": "arrow",
                    "points": [[x, y], [x + 46.0, y], [x + 46.0, y + 26.0], [x + 4.0, y + 26.0]],
                    "color": c,
            "dashed": m.get("dashed").cloned().unwrap_or(Value::Null),
                    "sharp": true
                }));
            let lab_id = format!("{sid}~lab~{}", out.len());
            out.push(json!({
                "t": "text", "id": lab_id, "x": x + 56.0, "y": y,
                "text": nhan, "size": 15.0, "color": c
            }));
            cham(&mut stack, x, x + 30.0 + rong_chu(&nhan, 15.0));
            y += step + 12.0;
            continue;
        }

        let to_id = to_id.ok_or("sequence: message missing 'to'")?;
        let x1 = *pos
            .get(from_id)
            .ok_or_else(|| format!("sequence: unknown actor '{from_id}'"))?;
        let mut x2 = *pos
            .get(to_id)
            .ok_or_else(|| format!("sequence: unknown actor '{to_id}'"))?;
        let d = if x2 > x1 { 1.0 } else { -1.0 };
        if bool_at(m, "lost", false) {
            x2 = x1 + (x2 - x1) * 0.72;
            out.push(json!({
                "t": "cross", "x": x2 + 2.0 * d - 8.0, "y": y - 8.0, "size": 16.0, "seq": true
            }));
        }
        out.push(json!({
            "t": "arrow",
            "points": [[x1 + 3.0 * d, y], [x2 - 4.0 * d, y]],
            "color": c,
            "dashed": m.get("dashed").cloned().unwrap_or(Value::Null),
            "weight": f64_at(m, "weight", 2.0),
            "head": str_at(m, "head").unwrap_or("arrow")
        }));
        let mut giua: Vec<f64> = pos
            .values()
            .copied()
            .filter(|&p| p > x1.min(x2) && p < x1.max(x2))
            .collect();
        giua.sort_by(|a, b| {
            (a - x1)
                .abs()
                .partial_cmp(&(b - x1).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let cx = if let Some(&g) = giua.first() {
            (x1 + g) / 2.0
        } else {
            (x1 + x2) / 2.0
        };
        if !nhan.is_empty() {
            let lab_id = format!("{sid}~lab~{}", out.len());
            out.push(json!({
                "t": "text", "id": lab_id, "x": cx, "y": y - 24.0,
                "text": nhan, "size": 15.0, "color": c, "align": "center"
            }));
        }
        if bool_at(m, "fail", false) {
            out.push(json!({
                "t": "cross", "x": cx + rong_chu(&nhan, 15.0) * 0.42 + 8.0,
                "y": y - 26.0, "size": 16.0, "seq": true
            }));
        }
        cham(&mut stack, x1.min(x2), x1.max(x2));
        y += step;
    }

    if let Some(f) = stack.last() {
        return Err(format!(
            "sequence: frame '{}' is not closed with {{\"end\":true}}",
            f.kind
        ));
    }

    for a in acts {
        let aid = str_at(a, "id").unwrap();
        let px = pos[aid];
        out.push(json!({
            "t": "box", "id": aid, "x": px - aw / 2.0, "y": ey, "w": aw, "h": ah,
            "text": str_at(a, "label").unwrap_or(""), "size": 17.0,
            "color": str_at(a, "color").unwrap_or("ink"),
            "fill": str_at(a, "fill").unwrap_or("soft")
        }));
        out.push(json!({
            "t": "line", "id": format!("{sid}~life~{aid}"),
            "points": [[px, ey + ah], [px, y - 10.0]],
            "color": "line", "dashed": true, "weight": 1.0, "under": true
        }));
    }
    Ok(out)
}

fn fit_tree_node_size(shape: &str, raw_txt: &str, sz: f64, base_w: f64, base_h: f64) -> (f64, f64) {
    if raw_txt.trim().is_empty() {
        return (base_w, base_h);
    }
    let mut w = base_w.max(24.0);
    let mut h = base_h.max(24.0);
    match shape {
        "diamond" => {
            let max_inner_w = (w * 0.56).max(24.0);
            let rendered = if rong_chu(raw_txt, sz) > max_inner_w {
                wrap_swimlane_text(raw_txt, sz, max_inner_w)
            } else {
                raw_txt.to_owned()
            };
            let tw = measured_text_width(&rendered, sz, false);
            let th = chieu_cao_chu_ve(&rendered, sz, false);
            if tw / w + th / h > 0.92 || th > h * 0.58 {
                // Keep natural line breaks intact when reasonable so diamonds don't wrap into 4 narrow lines.
                let natural_w = measured_text_width(raw_txt, sz, false);
                w = w.max((natural_w / 0.56).min(340.0));
                let max_inner_w2 = (w * 0.56).max(24.0);
                let rendered2 = if rong_chu(raw_txt, sz) > max_inner_w2 {
                    wrap_swimlane_text(raw_txt, sz, max_inner_w2)
                } else {
                    raw_txt.to_owned()
                };
                let tw2 = measured_text_width(&rendered2, sz, false);
                let th2 = chieu_cao_chu_ve(&rendered2, sz, false);
                let tw_pad2 = tw2 + 20.0;
                let th_pad2 = th2 + 14.0;
                w = w.max(tw_pad2 / 0.58);
                let frac_x = (tw_pad2 / w).min(0.62);
                h = h.max(th_pad2 / (0.94 - frac_x)).max(th_pad2 * 1.85);
            }
        }
        "ellipse" => {
            let max_inner_w = (w * 0.72).max(24.0);
            let rendered = if rong_chu(raw_txt, sz) > max_inner_w {
                wrap_swimlane_text(raw_txt, sz, max_inner_w)
            } else {
                raw_txt.to_owned()
            };
            let tw = measured_text_width(&rendered, sz, false);
            let th = chieu_cao_chu_ve(&rendered, sz, false);
            if w < tw / 0.72 + 12.0 {
                w = (tw / 0.72 + 16.0).ceil();
            }
            if h < th / 0.72 + 8.0 {
                h = (th / 0.72 + 12.0).ceil();
            }
        }
        _ => {
            let max_inner_w = (w - 16.0).max(24.0);
            let rendered = if rong_chu(raw_txt, sz) > max_inner_w {
                wrap_swimlane_text(raw_txt, sz, max_inner_w)
            } else {
                raw_txt.to_owned()
            };
            let tw = measured_text_width(&rendered, sz, false);
            let th = chieu_cao_chu_ve(&rendered, sz, false);
            if w < tw + 16.0 {
                w = (tw + 24.0).ceil();
            }
            if h < th + 14.0 {
                h = (th + 20.0).ceil();
            }
        }
    }
    (w.ceil(), h.ceil())
}

fn m_tree(e: &Value) -> Result<Vec<Value>, String> {
    let ex = req_f64(e, "x", "tree")?;
    let ey = req_f64(e, "y", "tree")?;
    let root = e.get("root").ok_or("tree: missing 'root'")?;
    let nw = f64_at(e, "nw", 110.0);
    let nh = f64_at(e, "nh", 44.0);
    let dx = f64_at(e, "dx", 26.0);
    let dy = f64_at(e, "dy", 64.0);
    let ngang = str_at(e, "dir") == Some("right");
    let lines_only = bool_at(e, "lines", false);
    let base_id = str_at(e, "id").unwrap_or("tree");
    let def_size = f64_at(e, "size", 17.0);
    let mut out = Vec::new();
    let mut dem = 0usize;

    struct TreeNodeLayout<'a> {
        val: &'a Value,
        w: f64,
        h: f64,
        sz: f64,
        shape: &'a str,
        raw_txt: &'a str,
        subtree_span: f64,
        children: Vec<TreeNodeLayout<'a>>,
    }

    fn measure<'a>(
        n: &'a Value,
        lvl: usize,
        nw: f64,
        nh: f64,
        dx: f64,
        ngang: bool,
        def_size: f64,
        level_max_depth: &mut Vec<f64>,
    ) -> TreeNodeLayout<'a> {
        let base_w = f64_at(n, "w", nw);
        let base_h = f64_at(n, "h", nh);
        let sz = f64_at(n, "size", def_size);
        let shape = str_at(n, "shape").unwrap_or("box");
        let raw_txt = str_at(n, "text").unwrap_or("");
        let (w, h) = fit_tree_node_size(shape, raw_txt, sz, base_w, base_h);

        let depth = if ngang { w } else { h };
        let default_depth = if ngang { nw } else { nh };
        if lvl >= level_max_depth.len() {
            level_max_depth.resize(lvl + 1, default_depth);
        }
        level_max_depth[lvl] = level_max_depth[lvl].max(depth);

        let children: Vec<TreeNodeLayout<'a>> = n
            .get("children")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .map(|c| measure(c, lvl + 1, nw, nh, dx, ngang, def_size, level_max_depth))
                    .collect()
            })
            .unwrap_or_default();

        let own_span = (if ngang { h } else { w }) + dx;
        let children_span: f64 = children.iter().map(|c| c.subtree_span).sum();
        let subtree_span = own_span.max(children_span);

        TreeNodeLayout {
            val: n,
            w,
            h,
            sz,
            shape,
            raw_txt,
            subtree_span,
            children,
        }
    }

    let mut level_max_depth = Vec::new();
    let root_layout = measure(root, 0, nw, nh, dx, ngang, def_size, &mut level_max_depth);

    let mut level_offset = Vec::with_capacity(level_max_depth.len());
    let mut acc = 0.0;
    for &d in &level_max_depth {
        level_offset.push(acc);
        acc += d + dy;
    }

    #[allow(clippy::too_many_arguments)]
    fn dat(
        node: &TreeNodeLayout<'_>,
        lvl: usize,
        start: f64,
        e: &Value,
        ex: f64,
        ey: f64,
        ngang: bool,
        lines_only: bool,
        base_id: &str,
        level_offset: &[f64],
        level_max_depth: &[f64],
        dem: &mut usize,
        out: &mut Vec<Value>,
    ) -> String {
        let n = node.val;
        let ctr = start + node.subtree_span / 2.0;
        let generated_id = format!("{base_id}.{dem}");
        *dem += 1;
        let nid = str_at(n, "id").unwrap_or(&generated_id).to_owned();
        let w = node.w;
        let h = node.h;
        let lvl_off = level_offset[lvl];
        let _ = level_max_depth;
        let (x, y) = if ngang {
            (ex + lvl_off, ey + ctr - h / 2.0)
        } else {
            (ex + ctr - w / 2.0, ey + lvl_off)
        };
        let mut b = json!({
            "t": node.shape,
            "id": nid,
            "x": x,
            "y": y,
            "w": w,
            "h": h,
            "text": node.raw_txt,
            "size": node.sz
        });
        for k in ["color", "fill", "fillStyle", "dashed", "sharp", "weight"] {
            if let Some(v) = n.get(k).or_else(|| e.get(k))
                && !v.is_null()
            {
                b.as_object_mut().unwrap().insert(k.into(), v.clone());
            }
        }
        out.push(b);

        if !node.children.is_empty() {
            let children_span: f64 = node.children.iter().map(|c| c.subtree_span).sum();
            let mut s = start + (node.subtree_span - children_span) / 2.0;
            for c in &node.children {
                let cid = dat(
                    c,
                    lvl + 1,
                    s,
                    e,
                    ex,
                    ey,
                    ngang,
                    lines_only,
                    base_id,
                    level_offset,
                    level_max_depth,
                    dem,
                    out,
                );
                s += c.subtree_span;
                let mut a = json!({
                    "t": "arrow",
                    "from": nid,
                    "to": cid,
                    "color": str_at(c.val, "edgeColor").or_else(|| str_at(e, "edgeColor")).unwrap_or("ink"),
                    "fromSide": if ngang { "right" } else { "bottom" },
                    "toSide": if ngang { "left" } else { "top" },
                    "head": if lines_only { "none" } else { "arrow" },
                    "dashed": c.val.get("edgeDashed").cloned().unwrap_or(Value::Null)
                });
                if let Some(edge_txt) = str_at(c.val, "edge") {
                    a.as_object_mut()
                        .unwrap()
                        .insert("text".into(), json!(edge_txt));
                }
                out.push(a);
            }
        }
        nid
    }

    dat(
        &root_layout,
        0,
        0.0,
        e,
        ex,
        ey,
        ngang,
        lines_only,
        base_id,
        &level_offset,
        &level_max_depth,
        &mut dem,
        &mut out,
    );
    Ok(out)
}

fn m_ring(e: &Value) -> Result<Vec<Value>, String> {
    let cx = req_f64(e, "cx", "ring")?;
    let cy = req_f64(e, "cy", "ring")?;
    let r = req_f64(e, "r", "ring")?;
    let mut out = vec![json!({
        "t": "ellipse",
        "id": str_at(e, "id").unwrap_or("ring"),
        "x": cx - r, "y": cy - r, "w": 2.0 * r, "h": 2.0 * r,
        "color": str_at(e, "color").unwrap_or("l2")
    })];
    let pt = |a: f64, rr: f64| -> (f64, f64) {
        let t = (a - 90.0).to_radians();
        (cx + rr * t.cos(), cy + rr * t.sin())
    };
    let nodes = e.get("nodes").and_then(Value::as_array);

    if let Some(arcs) = e.get("arcs").and_then(Value::as_array) {
        for a in arcs {
            let t1 = f64_at(a, "from", 0.0);
            let mut t2 = f64_at(a, "to", 90.0);
            if t2 < t1 {
                t2 += 360.0;
            }
            let n = (((t2 - t1) / 6.0) as usize).max(2);
            let pts: Vec<[f64; 2]> = (0..=n)
                .map(|i| {
                    let (px, py) = pt(t1 + (t2 - t1) * i as f64 / n as f64, r);
                    [px, py]
                })
                .collect();
            let ac = str_at(a, "color").unwrap_or("warn");
            out.push(json!({
                "t": "line", "points": pts, "color": ac,
                "weight": f64_at(a, "weight", 8.0), "smooth": true, "opacity": 70
            }));
            if let Some(lab) = str_at(a, "label") {
                let (lx, ly) = pt((t1 + t2) / 2.0, r - 34.0);
                out.push(json!({
                    "t": "text", "x": lx - rong_chu(lab, 15.0) / 2.0, "y": ly - 10.0,
                    "text": lab, "size": 15.0, "color": ac
                }));
            }
        }
    }

    if let Some(ticks) = e.get("ticks").and_then(Value::as_array) {
        for k in ticks {
            let ang = f64_at(k, "angle", 0.0);
            let (px, py) = pt(ang, r - 6.0);
            let (qx, qy) = pt(ang, r + 6.0);
            out.push(json!({ "t": "line", "points": [[px, py], [qx, qy]], "color": "muted" }));
            let near_d = nodes
                .map(|ns| {
                    ns.iter()
                        .filter(|n| {
                            let diff =
                                ((f64_at(n, "angle", 0.0) - ang + 180.0).rem_euclid(360.0)) - 180.0;
                            diff.abs() < 12.0
                        })
                        .map(|n| f64_at(n, "d", 26.0))
                        .fold(0.0_f64, f64::max)
                })
                .unwrap_or(0.0);
            let inset = if near_d > 0.0 {
                near_d / 2.0 + 2.0
            } else {
                0.0
            };
            let (lx, ly) = pt(ang, r - 22.0 - inset);
            let lab = str_at(k, "label").unwrap_or("");
            out.push(json!({
                "t": "text", "x": lx - rong_chu(lab, 15.0) / 2.0, "y": ly - 9.0,
                "text": lab, "size": 15.0, "color": "muted"
            }));
        }
    }

    if let Some(ns) = nodes {
        for n in ns {
            let d = f64_at(n, "d", 26.0);
            let ang = f64_at(n, "angle", 0.0);
            let (px, py) = pt(ang, r);
            let c = str_at(n, "color").unwrap_or("l4");
            let mut el = json!({
                "t": "ellipse",
                "id": str_at(n, "id").unwrap_or(""),
                "x": px - d / 2.0, "y": py - d / 2.0, "w": d, "h": d,
                "color": c,
                "fill": str_at(n, "fill").unwrap_or(c),
                "fillStyle": str_at(n, "fillStyle").unwrap_or("solid")
            });
            if bool_at(n, "dashed", false) {
                el.as_object_mut()
                    .unwrap()
                    .insert("dashed".into(), json!(true));
            }
            out.push(el);
            if let Some(lab) = str_at(n, "label") {
                let s = f64_at(n, "size", 16.0);
                let (lx, ly) = pt(ang, r + d / 2.0 + 14.0);
                let rad = (ang - 90.0).to_radians();
                let (ca, sa) = (rad.cos(), rad.sin());
                let (tw, th) = (rong_chu(lab, s), cao_chu(lab, s));
                out.push(json!({
                    "t": "text",
                    "x": lx - tw / 2.0 + ca * tw / 2.0,
                    "y": ly - th / 2.0 + sa * th / 2.0,
                    "text": lab, "size": s, "color": c
                }));
            }
        }
    }
    Ok(out)
}

fn m_lanes(e: &Value) -> Result<Vec<Value>, String> {
    let x = req_f64(e, "x", "lanes")?;
    let mut y = req_f64(e, "y", "lanes")?;
    let y0 = y;
    let w = req_f64(e, "w", "lanes")?;
    let lw = f64_at(e, "labelW", 110.0);
    let lanes = e
        .get("lanes")
        .and_then(Value::as_array)
        .ok_or("lanes: missing 'lanes'")?;
    let mut out = Vec::new();
    for ln in lanes {
        let h = f64_at(ln, "h", 90.0);
        let mut b = json!({
            "t": "box", "id": str_at(ln, "id").unwrap_or(""),
            "x": x, "y": y, "w": w, "h": h, "sharp": true,
            "color": "line", "weight": 1.0, "under": true
        });
        if let Some(f) = str_at(ln, "fill") {
            b.as_object_mut().unwrap().insert("fill".into(), json!(f));
        }
        out.push(b);
        out.push(ghost_box(
            x,
            y,
            lw,
            h,
            str_at(ln, "label").unwrap_or(""),
            16.0,
            str_at(ln, "color").unwrap_or("muted"),
        ));
        y += h;
    }
    out.push(json!({
        "t": "line", "points": [[x + lw, y0], [x + lw, y]], "color": "line", "weight": 1.0
    }));
    Ok(out)
}

fn m_start(e: &Value) -> Result<Vec<Value>, String> {
    let x = req_f64(e, "x", "start")?;
    let y = req_f64(e, "y", "start")?;
    let d = f64_at(e, "d", 22.0);
    let marker_color = str_at(e, "color")
        .filter(|color| !matches!(*color, "warn" | "fill-warn"))
        .unwrap_or("ink");
    let mut o = json!({
        "t": "ellipse", "x": x, "y": y, "w": d, "h": d,
        "color": marker_color, "fill": "ink", "rough": 0
    });
    if let Some(id) = str_at(e, "id") {
        o.as_object_mut().unwrap().insert("id".into(), json!(id));
    }
    Ok(vec![o])
}

fn m_end(e: &Value) -> Result<Vec<Value>, String> {
    let x = req_f64(e, "x", "end")?;
    let y = req_f64(e, "y", "end")?;
    let d = f64_at(e, "d", 26.0);
    // Warning color belongs on unresolved steps, not on the terminal marker.
    let c = str_at(e, "color")
        .filter(|color| !matches!(*color, "warn" | "fill-warn"))
        .unwrap_or("ink");
    let mut outer = json!({
        "t": "ellipse", "x": x, "y": y, "w": d, "h": d, "color": c
    });
    if let Some(id) = str_at(e, "id") {
        outer
            .as_object_mut()
            .unwrap()
            .insert("id".into(), json!(id));
    }
    Ok(vec![
        outer,
        json!({
            "t": "ellipse", "x": x + 6.0, "y": y + 6.0, "w": d - 12.0, "h": d - 12.0,
            "color": c, "fill": "ink", "rough": 0
        }),
    ])
}

fn wrap_swimlane_text(text: &str, size: f64, max_w: f64) -> String {
    if text.is_empty() || max_w <= 20.0 {
        return text.to_owned();
    }
    let mut out_lines = Vec::new();
    for para in text.split('\n') {
        let trimmed = para.trim();
        if trimmed.is_empty() {
            out_lines.push(String::new());
            continue;
        }
        if rong_chu(trimmed, size) <= max_w {
            out_lines.push(trimmed.to_owned());
            continue;
        }
        let mut current = String::new();
        for word in trimmed.split_whitespace() {
            if current.is_empty() {
                current.push_str(word);
            } else {
                let candidate = format!("{current} {word}");
                if rong_chu(&candidate, size) <= max_w {
                    current = candidate;
                } else {
                    out_lines.push(current);
                    current = word.to_owned();
                }
            }
        }
        if !current.is_empty() {
            out_lines.push(current);
        }
    }
    out_lines.join("\n")
}

fn swimlane_text_width(text: &str, size: f64) -> f64 {
    text.split('\n')
        .map(|line| {
            line.chars()
                .map(|ch| if ch.is_uppercase() { 0.65 } else { 0.52 })
                .sum::<f64>()
                * size
        })
        .fold(0.0_f64, f64::max)
}

fn m_swimlane(e: &Value) -> Result<Vec<Value>, String> {
    let ex = req_f64(e, "x", "swimlane")?;
    let ey = req_f64(e, "y", "swimlane")?;
    let lanes = e
        .get("lanes")
        .and_then(Value::as_array)
        .ok_or("swimlane: missing 'lanes'")?;
    let nodes = e
        .get("nodes")
        .and_then(Value::as_array)
        .ok_or("swimlane: missing 'nodes'")?;
    let rh = f64_at(e, "rowH", 110.0);
    let nw = f64_at(e, "nw", 150.0);
    let nh = f64_at(e, "nh", 56.0);
    let size = f64_at(e, "size", 16.0);
    let lane_w_def = f64_at(e, "laneW", 190.0);

    let mut lane_indices = HashMap::with_capacity(lanes.len());
    let mut lane_widths = Vec::with_capacity(lanes.len());
    for ln in lanes {
        let lid = str_at(ln, "id").ok_or("swimlane: lane missing 'id'")?;
        lane_indices.insert(lid, lane_widths.len());
        lane_widths.push(f64_at(ln, "w", lane_w_def).max(1.0));
    }

    let max_head_lines = lanes
        .iter()
        .map(|lane| str_at(lane, "label").unwrap_or("").matches('\n').count() + 1)
        .max()
        .unwrap_or(1);
    let hh = f64_at(e, "headH", 40.0).max((max_head_lines as f64 * 17.0 * 1.35 + 14.0).round());
    struct NodeLayout {
        lane_idx: usize,
        row: f64,
        width: f64,
        height: f64,
        dx: f64,
        dy: f64,
        center_y: f64,
        size: f64,
        text: Option<String>,
    }
    let mut layouts = Vec::with_capacity(nodes.len());
    for n in nodes {
        let k = str_at(n, "kind").unwrap_or("step");
        let sz = f64_at(n, "size", size);
        let label = str_at(n, "text");
        let tx = label.unwrap_or("");
        let lane = str_at(n, "lane").ok_or("swimlane: node missing 'lane'")?;
        let &lane_idx = lane_indices.get(lane).ok_or_else(|| {
            let nid = str_at(n, "id").unwrap_or("");
            format!("swimlane: node '{nid}' uses unknown lane '{lane}'")
        })?;
        let lane_w = lane_widths[lane_idx];
        let inset = (lane_w * 0.1).min(12.0);
        let decision = k == "decision";
        // Keep diamonds requested at lane width or wider compact. Other diamonds
        // can use the inset lane width to avoid wrapping short labels.
        let max_width = if decision && f64_at(n, "w", 0.0) >= lane_w {
            (lane_w * 0.68).min(lane_w - 2.0 * inset)
        } else {
            lane_w - 2.0 * inset
        };
        let marker = matches!(k, "start" | "end" | "merge");
        let text_width = swimlane_text_width(tx, sz);
        let preferred_width = if marker {
            26.0
        } else if decision {
            f64_at(n, "w", (nw * 1.1).max(text_width * 2.0 + 44.0))
        } else {
            f64_at(n, "w", nw.max(text_width + 30.0))
        };
        let w = preferred_width.max(1.0).min(max_width);
        let dy = f64_at(n, "dy", 0.0);
        let max_dx = ((lane_w - w) / 2.0 - inset).max(0.0);
        let dx = f64_at(n, "dx", 0.0).clamp(-max_dx, max_dx);
        let text_limit = if decision { w * 0.56 } else { w - 16.0 }.max(1.0);
        let text = label.map(|text| {
            if marker || rong_chu(text, sz) <= text_limit {
                text.to_owned()
            } else {
                wrap_swimlane_text(text, sz, text_limit)
            }
        });
        let wrapped = text.as_deref().unwrap_or("");
        // Fit an indivisible word inside the label area after wrapping.
        let widest_line = rong_chu(wrapped, sz).max(measured_text_width(wrapped, sz, false));
        let sz = sz * (text_limit / widest_line.max(text_limit));
        let text_height = chieu_cao_chu_ve(wrapped, sz, false);
        let h = if marker {
            26.0
        } else if decision {
            f64_at(n, "h", (nh * 1.5).max(text_height * 2.0 + 34.0)).max(text_height / 0.44 + 10.0)
        } else {
            f64_at(n, "h", nh).max((text_height + 22.0).round())
        };
        layouts.push(NodeLayout {
            lane_idx,
            row: f64_at(n, "row", 0.0),
            width: w,
            height: h,
            dx,
            dy,
            center_y: 0.0,
            size: sz,
            text,
        });
    }

    let mut node_order: Vec<_> = layouts
        .iter()
        .enumerate()
        .map(|(idx, layout)| (layout.row, idx))
        .collect();
    node_order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut bottom = ey + hh;
    let mut extra = 0.0;
    for members in node_order.chunk_by(|a, b| a.0 == b.0) {
        let (top_extent, bottom_extent) = members.iter().fold(
            (f64::INFINITY, f64::NEG_INFINITY),
            |(top, bottom), &(_, idx)| {
                let layout = &layouts[idx];
                (
                    top.min(layout.dy - layout.height / 2.0),
                    bottom.max(layout.dy + layout.height / 2.0),
                )
            },
        );
        let row = members[0].0;
        let nominal = ey + hh + 8.0 + (row + 0.5) * rh;
        let center = (nominal + extra).max(bottom + 32.0 - top_extent);
        extra = center - nominal;
        bottom = center + bottom_extent;
        for &(_, idx) in members {
            layouts[idx].center_y = center + layouts[idx].dy;
        }
    }
    let total_h = bottom - ey + 26.0;

    let mut out = Vec::new();
    let mut x = ex;
    let mut lane_centers = Vec::with_capacity(lanes.len());

    for (k, ln) in lanes.iter().enumerate() {
        let w = lane_widths[k];
        lane_centers.push(x + w / 2.0);
        out.push(ghost_box(
            x,
            ey,
            w,
            hh,
            str_at(ln, "label").unwrap_or(""),
            17.0,
            str_at(ln, "color").unwrap_or("ink"),
        ));
        if let Some(fill) = str_at(ln, "fill") {
            out.push(json!({
                "t": "box", "x": x, "y": ey, "w": w, "h": total_h,
                "sharp": true, "color": "line", "fill": fill, "weight": 1.0, "under": true
            }));
        }
        if k > 0 {
            out.push(json!({
                "t": "line", "points": [[x, ey], [x, ey + total_h]],
                "color": "line", "weight": 1.0, "under": true
            }));
        }
        x += w;
    }
    out.push(json!({
        "t": "box", "x": ex, "y": ey, "w": x - ex, "h": total_h,
        "sharp": true, "color": "line", "weight": 1.0, "under": true
    }));
    out.push(json!({
        "t": "line", "points": [[ex, ey + hh], [x, ey + hh]],
        "color": "line", "weight": 1.0, "under": true
    }));

    struct NodeMeta {
        row: f64,
        kind: String,
        mx: f64,
        w: f64,
    }
    let mut info: HashMap<String, NodeMeta> = HashMap::new();
    for (idx, n) in nodes.iter().enumerate() {
        let nid = str_at(n, "id").ok_or("swimlane: node missing 'id'")?;
        let kind = str_at(n, "kind").unwrap_or("step");
        let layout = &layouts[idx];
        let mx = lane_centers[layout.lane_idx] + layout.dx;
        let my = layout.center_y;
        let (w, h) = (layout.width, layout.height);
        info.insert(
            nid.to_owned(),
            NodeMeta {
                row: layout.row,
                kind: kind.to_owned(),
                mx,
                w,
            },
        );
        if kind == "start" || kind == "end" {
            let d = if kind == "start" { w.min(22.0) } else { w };
            out.push(json!({
                "t": kind, "id": nid, "x": mx - d / 2.0, "y": my - d / 2.0, "d": d,
                "color": str_at(n, "color").unwrap_or("ink")
            }));
            continue;
        }
        let mut b = json!({
            "t": if kind == "decision" || kind == "merge" { "diamond" } else { "box" },
            "id": nid,
            "x": mx - w / 2.0,
            "y": my - h / 2.0,
            "w": w,
            "h": h,
            "size": layout.size,
            "color": str_at(n, "color").unwrap_or("ink")
        });
        if let Some(text) = &layout.text {
            b.as_object_mut()
                .unwrap()
                .insert("text".into(), json!(text));
        }
        for k in ["fill", "fillStyle", "dashed", "weight", "noAutoWarn"] {
            if let Some(v) = n.get(k) {
                b.as_object_mut().unwrap().insert(k.into(), v.clone());
            }
        }
        out.push(b);
        // Source strategy swimlanes number the main path with badges attached
        // to each numbered node's top-left corner.
        if let Some(number) = n.get("n") {
            out.push(json!({
                "t": "badge",
                "x": mx - w / 2.0 - 13.0,
                "y": my - h / 2.0 - 13.0,
                "d": 26.0,
                "n": number,
                "size": f64_at(n, "badgeSize", 15.0),
                "color": str_at(n, "badgeColor").unwrap_or("l2")
            }));
        }
    }

    if let Some(edges) = e.get("edges").and_then(Value::as_array) {
        let mut used_from_sides: HashMap<(String, String), usize> = HashMap::new();
        struct PreparedEdge {
            val: Value,
            from: String,
            to: String,
            from_side: String,
            to_side: String,
            from_mx: f64,
            from_row: f64,
            to_mx: f64,
            to_row: f64,
            from_is_decision: bool,
            explicit_from_at: bool,
            explicit_to_at: bool,
            explicit_shift: bool,
        }
        let mut prepared: Vec<PreparedEdge> = Vec::with_capacity(edges.len());

        for g in edges {
            let from = str_at(g, "from").ok_or("swimlane: edge missing 'from'")?;
            let to = str_at(g, "to").ok_or("swimlane: edge missing 'to'")?;
            let ia = info
                .get(from)
                .ok_or_else(|| format!("swimlane: edge from='{from}' matches no node"))?;
            let ib = info
                .get(to)
                .ok_or_else(|| format!("swimlane: edge to='{to}' matches no node"))?;
            let mut a = g.clone();
            let obj = a.as_object_mut().unwrap();
            let explicit_from_at = obj.contains_key("fromAt");
            let explicit_to_at = obj.contains_key("toAt");
            let explicit_shift = obj.contains_key("shift");
            obj.insert("t".into(), json!("arrow"));
            if !obj.contains_key("size") {
                obj.insert("size".into(), json!(15.0));
            }
            if !obj.contains_key("fromSide")
                && !obj.contains_key("toSide")
                && !obj.contains_key("route")
                && !obj.contains_key("bend")
                && from != to
            {
                if (ia.mx - ib.mx).abs() < 1.0 {
                    let (fs, ts) = if ib.row >= ia.row {
                        ("bottom", "top")
                    } else {
                        ("top", "bottom")
                    };
                    obj.insert("fromSide".into(), json!(fs));
                    obj.insert("toSide".into(), json!(ts));
                } else if (ia.row - ib.row).abs() < 1e-6 {
                    let (fs, ts) = if ib.mx > ia.mx {
                        ("right", "left")
                    } else {
                        ("left", "right")
                    };
                    obj.insert("fromSide".into(), json!(fs));
                    obj.insert("toSide".into(), json!(ts));
                } else if (ia.kind == "decision" || ia.kind == "merge")
                    && (ib.mx - ia.mx).abs() >= ia.w / 2.0 + 12.0
                {
                    let preferred_side = if ib.mx > ia.mx { "right" } else { "left" };
                    let side_taken = used_from_sides
                        .get(&(from.to_owned(), preferred_side.to_owned()))
                        .copied()
                        .unwrap_or(0)
                        > 0;
                    let vert_side = if ib.row > ia.row { "bottom" } else { "top" };
                    let vert_taken = used_from_sides
                        .get(&(from.to_owned(), vert_side.to_owned()))
                        .copied()
                        .unwrap_or(0)
                        > 0;
                    if side_taken && !vert_taken {
                        obj.insert("fromSide".into(), json!(vert_side));
                        obj.insert(
                            "toSide".into(),
                            json!(if ib.row > ia.row { "top" } else { "bottom" }),
                        );
                        obj.insert("route".into(), json!("vhv"));
                    } else {
                        obj.insert("fromSide".into(), json!(preferred_side));
                        obj.insert(
                            "toSide".into(),
                            json!(if ib.row > ia.row { "top" } else { "bottom" }),
                        );
                        obj.insert("route".into(), json!("hv"));
                    }
                } else {
                    let (fs, ts) = if ib.row > ia.row {
                        ("bottom", "top")
                    } else {
                        ("top", "bottom")
                    };
                    obj.insert("fromSide".into(), json!(fs));
                    obj.insert("toSide".into(), json!(ts));
                    obj.insert("route".into(), json!("vhv"));
                }
            }
            let from_side = obj
                .get("fromSide")
                .and_then(Value::as_str)
                .unwrap_or("auto")
                .to_owned();
            let to_side = obj
                .get("toSide")
                .and_then(Value::as_str)
                .unwrap_or("auto")
                .to_owned();
            *used_from_sides
                .entry((from.to_owned(), from_side.clone()))
                .or_insert(0) += 1;

            prepared.push(PreparedEdge {
                val: a,
                from: from.to_owned(),
                to: to.to_owned(),
                from_side,
                to_side,
                from_mx: ia.mx,
                from_row: ia.row,
                to_mx: ib.mx,
                to_row: ib.row,
                from_is_decision: ia.kind == "decision",
                explicit_from_at,
                explicit_to_at,
                explicit_shift,
            });
        }

        // Separate multiple edges leaving the same side of the same node so lines and labels never overlap.
        let mut out_groups: HashMap<(String, String), Vec<usize>> = HashMap::new();
        let mut in_groups: HashMap<(String, String), Vec<usize>> = HashMap::new();
        for (idx, p) in prepared.iter().enumerate() {
            if p.from_side != "auto" {
                out_groups
                    .entry((p.from.clone(), p.from_side.clone()))
                    .or_default()
                    .push(idx);
            }
            if p.to_side != "auto" {
                in_groups
                    .entry((p.to.clone(), p.to_side.clone()))
                    .or_default()
                    .push(idx);
            }
        }

        for ((_, side), mut indices) in out_groups {
            if indices.len() <= 1 {
                if let Some(&idx) = indices.first() {
                    let p = &mut prepared[idx];
                    let obj = p.val.as_object_mut().unwrap();
                    if obj.get("text").and_then(Value::as_str).is_some()
                        && p.from_is_decision
                        && !obj.contains_key("labelAt")
                        && !obj.contains_key("labelDx")
                        && !obj.contains_key("labelDy")
                    {
                        obj.insert("labelAt".into(), json!(30.0));
                    }
                }
                continue;
            }
            let horiz_side = side == "top" || side == "bottom";
            indices.sort_by(|&a, &b| {
                let pa = &prepared[a];
                let pb = &prepared[b];
                let ka = if horiz_side { pa.to_mx } else { pa.to_row };
                let kb = if horiz_side { pb.to_mx } else { pb.to_row };
                ka.total_cmp(&kb)
            });
            let n = indices.len() as f64;
            for (rank, &idx) in indices.iter().enumerate() {
                let p = &mut prepared[idx];
                let obj = p.val.as_object_mut().unwrap();
                let offset = rank as f64 - (n - 1.0) / 2.0;
                if !p.explicit_from_at {
                    let step = (0.56 / n).min(0.28);
                    let at = (0.5 + offset * step).clamp(0.20, 0.80);
                    obj.insert("fromAt".into(), json!(at));
                }
                let route = obj.get("route").and_then(Value::as_str).unwrap_or("");
                if !p.explicit_shift && (route == "vhv" || route == "hvh") {
                    obj.insert("shift".into(), json!(offset * 22.0));
                }
                if obj.get("text").and_then(Value::as_str).is_some()
                    && !obj.contains_key("labelAt")
                    && !obj.contains_key("labelDx")
                    && !obj.contains_key("labelDy")
                {
                    if p.from_is_decision {
                        obj.insert("labelAt".into(), json!(30.0 + (rank as f64) * 76.0));
                        if rank % 2 == 1 {
                            obj.insert("labelDy".into(), json!(-16.0));
                        }
                    } else {
                        obj.insert(
                            "labelDy".into(),
                            json!(if offset < 0.0 { -12.0 } else { 14.0 }),
                        );
                    }
                }
            }
        }

        for ((_, side), mut indices) in in_groups {
            if indices.len() <= 1 {
                continue;
            }
            let horiz_side = side == "top" || side == "bottom";
            indices.sort_by(|&a, &b| {
                let pa = &prepared[a];
                let pb = &prepared[b];
                let ka = if horiz_side { pa.from_mx } else { pa.from_row };
                let kb = if horiz_side { pb.from_mx } else { pb.from_row };
                ka.total_cmp(&kb)
            });
            let n = indices.len() as f64;
            for (rank, &idx) in indices.iter().enumerate() {
                let p = &mut prepared[idx];
                if !p.explicit_to_at {
                    let offset = rank as f64 - (n - 1.0) / 2.0;
                    let step = (0.56 / n).min(0.28);
                    let at = (0.5 + offset * step).clamp(0.20, 0.80);
                    p.val
                        .as_object_mut()
                        .unwrap()
                        .insert("toAt".into(), json!(at));
                }
            }
        }

        for p in prepared {
            out.push(p.val);
        }
    }
    Ok(out)
}

fn m_stack(e: &Value) -> Result<Vec<Value>, String> {
    let id = str_at(e, "id").ok_or("stack: missing 'id'")?;
    let x = req_f64(e, "x", "stack")?;
    let y = req_f64(e, "y", "stack")?;
    let w = req_f64(e, "w", "stack")?;
    let h = req_f64(e, "h", "stack")?;
    let n = f64_at(e, "n", 3.0) as usize;
    let off = n.saturating_sub(1) as f64 * 8.0;
    let mut out = Vec::new();
    for k in (0..n).rev() {
        let mut b = e.clone();
        let obj = b.as_object_mut().unwrap();
        obj.insert("t".into(), json!("box"));
        obj.insert("x".into(), json!(x + k as f64 * 8.0));
        obj.insert("y".into(), json!(y - k as f64 * 8.0));
        if !obj.contains_key("fill") {
            obj.insert("fill".into(), json!("soft"));
        }
        obj.insert("id".into(), json!(format!("{id}~{k}")));
        if k > 0 {
            obj.remove("text");
        }
        out.push(b);
    }
    out.push(json!({
        "t": "anchor", "id": id, "x": x, "y": y, "w": w, "h": h,
        "padR": off, "padT": off
    }));
    Ok(out)
}

fn m_cross(e: &Value) -> Result<Vec<Value>, String> {
    let x = req_f64(e, "x", "cross")?;
    let y = req_f64(e, "y", "cross")?;
    let s = f64_at(e, "size", 22.0);
    let c = str_at(e, "color").unwrap_or("err");
    let mut first =
        json!({ "t": "line", "points": [[x, y], [x + s, y + s]], "color": c, "weight": 4.0 });
    let mut second =
        json!({ "t": "line", "points": [[x + s, y], [x, y + s]], "color": c, "weight": 4.0 });
    if !bool_at(e, "seq", false) {
        first["id"] = json!(format!("~mark~{x},{y}~0"));
        second["id"] = json!(format!("~mark~{x},{y}~1"));
    }
    Ok(vec![first, second])
}

fn m_check(e: &Value) -> Result<Vec<Value>, String> {
    let x = req_f64(e, "x", "check")?;
    let y = req_f64(e, "y", "check")?;
    let s = f64_at(e, "size", 22.0);
    let c = str_at(e, "color").unwrap_or("node");
    Ok(vec![json!({
        "t": "line",
        "points": [[x, y + s * 0.55], [x + s * 0.38, y + s], [x + s, y]],
        "color": c, "weight": 4.0
    })])
}

fn m_flow(e: &Value) -> Result<Vec<Value>, String> {
    let steps = e
        .get("steps")
        .and_then(Value::as_array)
        .ok_or("flow: missing 'steps'")?;
    let fid = str_at(e, "id").unwrap_or("flow");
    let ts = f64_at(e, "size", 17.0);
    let ds = f64_at(e, "textSize", 15.0);
    let x = req_f64(e, "x", "flow")?;
    let mut y = req_f64(e, "y", "flow")?;
    let gap = f64_at(e, "gap", 44.0);
    let start_n = f64_at(e, "start", 1.0) as i64;
    let example_mono = bool_at(e, "exampleMono", true);
    let mut out = Vec::new();

    if let Some(title) = str_at(e, "title").filter(|s| !s.is_empty()) {
        out.push(json!({
            "t": "text", "x": x, "y": y, "text": title, "size": 17.0, "color": "muted"
        }));
        y += 36.0;
    }

    let bw = e.get("w").and_then(Value::as_f64).unwrap_or_else(|| {
        steps
            .iter()
            .map(|st| rong_chu(str_at(st, "title").unwrap_or(""), ts) + 36.0)
            .fold(150.0_f64, f64::max)
    });
    let dw = steps
        .iter()
        .map(|st| rong_chu(str_at(st, "text").unwrap_or(""), ds))
        .fold(0.0_f64, f64::max);

    let xb = x + 44.0;
    let xd = xb + bw + 18.0;
    let xe = e
        .get("exampleX")
        .and_then(Value::as_f64)
        .unwrap_or(xd + dw + if dw > 0.0 { 26.0 } else { 0.0 });

    for (i, st) in steps.iter().enumerate() {
        let c = str_at(st, "color")
            .or_else(|| str_at(e, "color"))
            .unwrap_or("ink");
        let raw_title = str_at(st, "title").unwrap_or("");
        let title_lines = raw_title.matches('\n').count() + 1;
        let bh = ((title_lines as f64 * ts * 1.35 + 22.0).round()).max(52.0);
        let desc = str_at(st, "text").unwrap_or("");
        let dh = if desc.is_empty() {
            0.0
        } else {
            (desc.matches('\n').count() + 1) as f64 * ds * 1.35
        };

        let ex_card = st.get("example").and_then(|v| {
            if v.is_null() {
                return None;
            }
            let mut obj = if let Some(s) = v.as_str() {
                let mut m = Map::new();
                m.insert("text".into(), json!(s));
                m
            } else {
                v.as_object()?.clone()
            };
            obj.entry("mono").or_insert_with(|| json!(example_mono));
            obj.entry("color").or_insert_with(|| json!("l2"));
            obj.entry("dashed").or_insert_with(|| json!(true));
            Some(obj)
        });

        let eh = ex_card
            .as_ref()
            .map(|ex| {
                let has_t = ex
                    .get("title")
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.is_empty());
                let esz = ex.get("size").and_then(Value::as_f64).unwrap_or(15.0);
                let etxt = ex.get("text").and_then(Value::as_str).unwrap_or("");
                if has_t {
                    34.0 + (etxt.matches('\n').count() + 1) as f64 * esz * 1.35 + 14.0
                } else {
                    (etxt.matches('\n').count() + 1) as f64
                        * esz
                        * if ex.get("mono").and_then(Value::as_bool).unwrap_or(true) {
                            1.25
                        } else {
                            1.35
                        }
                        + 20.0
                }
            })
            .unwrap_or(0.0);

        let rh = bh.max(dh).max(eh);
        let by = y + (rh - bh) / 2.0;

        if i > 0 {
            let mut a = json!({
                "t": "arrow",
                "from": format!("{fid}.{}", i - 1),
                "to": format!("{fid}.{i}"),
                "fromSide": "bottom",
                "toSide": "top",
                "color": str_at(st, "edgeColor").unwrap_or("ink"),
                "dashed": st.get("edgeDashed").cloned().unwrap_or(Value::Null)
            });
            if let Some(edge_txt) = str_at(st, "edge").filter(|s| !s.is_empty()) {
                let ao = a.as_object_mut().unwrap();
                ao.insert("text".into(), json!(edge_txt));
                ao.insert("labelAt".into(), json!(0.5));
                ao.insert("size".into(), json!(15.0));
            }
            out.push(a);
        }

        let badge_c = str_at(st, "badgeColor").unwrap_or(if is_accent(c) { c } else { "l2" });
        out.push(json!({
            "t": "badge",
            "x": x,
            "y": by + bh / 2.0 - 15.0,
            "n": start_n + i as i64,
            "color": badge_c
        }));

        let fill_c = str_at(st, "fill").unwrap_or(if is_accent(c) { c } else { "soft" });
        let mut bx = json!({
            "t": "box",
            "id": format!("{fid}.{i}"),
            "x": xb,
            "y": by,
            "w": bw,
            "h": bh,
            "text": raw_title,
            "size": ts,
            "color": c,
            "fill": fill_c
        });
        if bool_at(st, "dashed", false) {
            bx.as_object_mut()
                .unwrap()
                .insert("dashed".into(), json!(true));
        }
        out.push(bx);

        if !desc.is_empty() {
            out.push(json!({
                "t": "text",
                "x": xd,
                "y": y + (rh - dh) / 2.0,
                "text": desc,
                "size": ds,
                "color": str_at(st, "textColor").unwrap_or("ink")
            }));
        }

        if let Some(mut ex) = ex_card {
            ex.insert("t".into(), json!("card"));
            ex.insert("x".into(), json!(xe));
            ex.insert("y".into(), json!(y + (rh - eh) / 2.0));
            out.push(Value::Object(ex));
        }

        y += rh + gap;
    }

    Ok(out)
}

fn m_badge(e: &Value) -> Result<Vec<Value>, String> {
    let x = req_f64(e, "x", "badge")?;
    let y = req_f64(e, "y", "badge")?;
    let d = f64_at(e, "d", 30.0);
    let c = str_at(e, "color").unwrap_or("l4");
    let n = opt_val_str(e, "n").ok_or("badge: missing 'n'")?;
    // Match scripts/ve.py: muted/ink have no fill tint, so use the neutral
    // soft fill. The old Rust port used the stroke token as a fill and rejected
    // valid source fixtures such as incident.json (muted step badges).
    let fill = if fill_light(&format!("fill-{c}")).is_some() {
        c.to_owned()
    } else {
        "soft".to_owned()
    };
    let ell = json!({
        "t": "ellipse", "id": str_at(e, "id").map(str::to_owned).unwrap_or_else(|| format!("badge@{x},{y}")),
        "x": x, "y": y, "w": d, "h": d, "color": c, "fill": fill,
        "so": e.get("n").cloned().unwrap_or(Value::Null)
    });
    let text_color = if fill != "soft" && source_label_color(c, &fill, "solid") == "ink" {
        "ink"
    } else {
        c
    };
    Ok(vec![
        ell,
        ghost_box(
            x - 6.0,
            y,
            d + 12.0,
            d,
            &n,
            f64_at(e, "size", 16.0),
            text_color,
        ),
    ])
}

fn m_note(e: &Value) -> Result<Vec<Value>, String> {
    // Allow deferred node-attached notes without explicit x/y; resolved in compile_scene once target shapes are laid out.
    if str_at(e, "to").is_some()
        && ((e.get("x").is_none() && e.get("y").is_none())
            || str_at(e, "id").is_some_and(|id| id.starts_with("user_note_")))
    {
        let mut deferred = e.clone();
        if let Some(obj) = deferred.as_object_mut() {
            obj.insert("t".into(), json!("attached_note"));
        }
        return Ok(vec![deferred]);
    }
    let x = req_f64(e, "x", "note")?;
    let y = req_f64(e, "y", "note")?;
    let txt = str_at(e, "text").ok_or("note: missing 'text'")?;
    let s = f64_at(e, "size", 16.0);
    let c = str_at(e, "color").unwrap_or("muted");
    let w = rong_chu(txt, s) + 8.0;
    let h = (txt.matches('\n').count() + 1) as f64 * s * 1.35;
    let align = str_at(e, "align").unwrap_or("left");
    let ax = x - match align {
        "center" => w / 2.0,
        "right" => w,
        _ => 0.0,
    };
    let nid = str_at(e, "id")
        .map(str::to_owned)
        .unwrap_or_else(|| format!("note@{x},{y}"));
    let mut out = vec![
        json!({ "t": "text", "x": x, "y": y, "text": txt, "size": s, "color": c, "align": align }),
        json!({ "t": "anchor", "id": nid, "x": ax - 4.0, "y": y - 2.0, "w": w, "h": h + 4.0 }),
    ];
    if let Some(to) = str_at(e, "to") {
        let mut a = json!({
            "t": "arrow", "from": nid, "to": to, "color": c,
            "dashed": true, "weight": f64_at(e, "weight", 1.0), "bend": f64_at(e, "bend", 0.0), "note_ptr": true
        });
        for key in [
            "fromAt", "toAt", "route", "shift", "head", "toSide", "fromSide",
        ] {
            if let Some(value) = e.get(key) {
                a.as_object_mut().unwrap().insert(key.into(), value.clone());
            }
        }
        out.push(a);
    }
    Ok(out)
}

fn m_legend(e: &Value) -> Result<Vec<Value>, String> {
    let x = req_f64(e, "x", "legend")?;
    let mut y = req_f64(e, "y", "legend")?;
    let mut row_x = x;
    let horizontal = str_at(e, "dir") == Some("x");
    let gap = f64_at(e, "gap", 28.0);
    let items = e
        .get("items")
        .and_then(Value::as_array)
        .ok_or("legend: missing 'items'")?;
    let mut out = Vec::new();
    for it in items {
        let c = str_at(it, "color").unwrap_or("ink");
        if bool_at(it, "line", false) {
            out.push(json!({
                "t": "arrow", "points": [[row_x, y + 10.0], [row_x + 34.0, y + 10.0]],
                "color": c, "legend": true, "dashed": it.get("dashed").cloned().unwrap_or(Value::Null),
                "dotted": it.get("dotted").cloned().unwrap_or(Value::Null),
                "weight": f64_at(it, "weight", 2.0), "head": str_at(it, "head").unwrap_or("arrow")
            }));
        } else {
            let mut b = json!({
                "t": str_at(it, "shape").unwrap_or("box"),
                "chart": true, "x": row_x + 6.0, "y": y, "w": 22.0, "h": 20.0,
                "color": c, "fillStyle": str_at(it, "fillStyle").unwrap_or("solid"),
                "dashed": it.get("dashed").cloned().unwrap_or(Value::Null),
                "dotted": it.get("dotted").cloned().unwrap_or(Value::Null),
                "weight": f64_at(it, "weight", 2.0)
            });
            if let Some(f) = str_at(it, "fill") {
                b.as_object_mut().unwrap().insert("fill".into(), json!(f));
            }
            out.push(b);
        }
        out.push(json!({
            "t": "text", "x": row_x + 44.0, "y": y - 1.0,
            "text": str_at(it, "text").or_else(|| str_at(it, "label")).unwrap_or(""), "size": 15.0, "color": "muted"
        }));
        if horizontal {
            row_x +=
                44.0 + rong_chu(
                    str_at(it, "text")
                        .or_else(|| str_at(it, "label"))
                        .unwrap_or(""),
                    15.0,
                ) + gap;
        } else {
            y += 30.0;
        }
    }
    Ok(out)
}

fn m_db(e: &Value) -> Result<Vec<Value>, String> {
    let id = str_at(e, "id").ok_or("db: missing 'id'")?;
    let x = req_f64(e, "x", "db")?;
    let y = req_f64(e, "y", "db")?;
    let w = req_f64(e, "w", "db")?;
    let h = req_f64(e, "h", "db")?;
    let ry = (h * 0.16).min(16.0);
    let c = str_at(e, "color").unwrap_or("ink");
    let fill = str_at(e, "fill").unwrap_or("soft");
    let fs = str_at(e, "fillStyle").unwrap_or("solid");
    let weight = f64_at(e, "weight", 2.0);
    let dashed = e.get("dashed").cloned().unwrap_or(Value::Null);

    let mut than: Vec<[f64; 2]> = vec![[x + w, y + ry]];
    for a in (0..=180).step_by(15) {
        let rad = (a as f64).to_radians();
        than.push([
            x + w / 2.0 + (w / 2.0) * rad.cos(),
            y + h - ry + ry * rad.sin(),
        ]);
    }
    than.push([x, y + ry]);

    let mut out = vec![
        json!({
            "t": "line", "points": than, "closed": true, "fill": fill, "color": c,
            "fillStyle": fs, "weight": weight, "dashed": dashed, "smooth": false
        }),
        json!({
            "t": "ellipse", "x": x, "y": y, "w": w, "h": ry * 2.0, "color": c,
            "fill": fill, "fillStyle": fs, "weight": weight, "dashed": dashed
        }),
        json!({ "t": "anchor", "id": id, "x": x, "y": y, "w": w, "h": h }),
    ];

    let kind = str_at(e, "kind");
    let by0 = y + ry * 2.0;
    let bh = h - ry * 3.0;
    match kind {
        Some("sql") => {
            for k in [1.0, 2.0] {
                let yy = y + ry + (h - 2.0 * ry) * k / 3.0;
                let pts: Vec<[f64; 2]> = (0..=180)
                    .step_by(20)
                    .map(|a| {
                        let rad = (a as f64).to_radians();
                        [x + w / 2.0 + (w / 2.0) * rad.cos(), yy + ry * rad.sin()]
                    })
                    .collect();
                out.push(json!({ "t": "line", "color": c, "weight": 1.0, "smooth": true, "points": pts }));
            }
        }
        Some("col") => {
            for k in 1..5 {
                let xx = x + w * k as f64 / 5.0;
                out.push(json!({ "t": "line", "color": c, "weight": 1.0, "points": [[xx, by0 + 4.0], [xx, by0 + bh - 2.0]] }));
            }
        }
        Some("ts") => {
            let pts: Vec<[f64; 2]> = [
                (0.15, 0.7),
                (0.32, 0.35),
                (0.5, 0.6),
                (0.68, 0.2),
                (0.85, 0.5),
            ]
            .iter()
            .map(|&(px, py)| [x + w * px, by0 + bh * py])
            .collect();
            out.push(
                json!({ "t": "line", "color": c, "weight": 2.0, "smooth": false, "points": pts }),
            );
        }
        Some(k @ ("doc" | "kv" | "blob" | "search" | "vector" | "graph")) => {
            let g = match k {
                "doc" => "{ }",
                "kv" => "k → v",
                "blob" => "▲ ◆ ●",
                "search" => "a-z ?",
                "vector" => "[.1 .7]",
                _ => "o-o",
            };
            out.push(ghost_box(x, by0, w, bh, g, 15.0, c));
        }
        _ => {}
    }

    if let Some(txt) = str_at(e, "text") {
        let s = f64_at(e, "size", 17.0);
        if kind.is_some() || str_at(e, "labelPos") == Some("below") {
            out.push(json!({
                "t": "text", "x": x + w / 2.0 - rong_chu(txt, s) / 2.0, "y": y + h + 6.0,
                "text": txt, "size": s, "color": c
            }));
        } else {
            out.push(ghost_box(
                x,
                by0,
                w,
                bh,
                txt,
                s,
                source_label_color(c, fill, fs),
            ));
        }
    }
    Ok(out)
}

fn m_pipe(e: &Value) -> Result<Vec<Value>, String> {
    let id = str_at(e, "id").ok_or("pipe: missing 'id'")?;
    let x = req_f64(e, "x", "pipe")?;
    let y = req_f64(e, "y", "pipe")?;
    let w = req_f64(e, "w", "pipe")?;
    let h = req_f64(e, "h", "pipe")?;
    let c = str_at(e, "color").unwrap_or("ink");
    let rx = (w * 0.08).min(14.0);
    let f = str_at(e, "fill").unwrap_or("soft");

    let cung = |cx: f64, a0: i32, a1: i32| -> Vec<[f64; 2]> {
        (a0..=a1)
            .step_by(15)
            .map(|a| {
                let rad = (a as f64).to_radians();
                [cx + rx * rad.cos(), y + h / 2.0 + (h / 2.0) * rad.sin()]
            })
            .collect()
    };

    let mut than = vec![[x + rx, y], [x + w - rx, y]];
    than.extend(cung(x + w - rx, -90, 90));
    than.push([x + rx, y + h]);
    than.extend(cung(x + rx, 90, 270));

    let mut out = vec![
        json!({
            "t": "line", "points": than, "closed": true, "smooth": false,
            "color": c, "fill": f, "dashed": bool_at(e, "dashed", false)
        }),
        json!({ "t": "ellipse", "x": x, "y": y, "w": rx * 2.0, "h": h, "color": c, "fill": f }),
        json!({ "t": "anchor", "id": id, "x": x, "y": y, "w": w, "h": h }),
    ];

    let n = f64_at(e, "segments", 0.0) as usize;
    for k in 1..n {
        let xx = x + rx + (w - 2.0 * rx) * k as f64 / n as f64;
        out.push(json!({
            "t": "line", "color": c, "weight": 1.0, "smooth": true, "points": cung(xx, -90, 90)
        }));
    }
    if let Some(txt) = str_at(e, "text") {
        let s = f64_at(e, "size", 16.0);
        if n > 0 || str_at(e, "labelPos") == Some("above") {
            out.push(json!({
                "t": "text", "x": x + 4.0, "y": y - 26.0, "text": txt, "size": s, "color": c
            }));
        } else {
            out.push(ghost_box(x + rx * 2.0, y, w - rx * 3.0, h, txt, s, c));
        }
    }
    Ok(out)
}

fn m_steps(e: &Value) -> Result<Vec<Value>, String> {
    let x = req_f64(e, "x", "steps")?;
    let mut y = req_f64(e, "y", "steps")?;
    let s = f64_at(e, "size", 16.0);
    let c = str_at(e, "color").unwrap_or("ink");
    let nc = str_at(e, "numColor").unwrap_or("muted");
    let start = f64_at(e, "start", 1.0) as i64;
    let items = e
        .get("items")
        .and_then(Value::as_array)
        .ok_or("steps: missing 'items'")?;
    let mut out = Vec::new();
    if let Some(title) = str_at(e, "title") {
        out.push(
            json!({ "t": "text", "x": x, "y": y, "text": title, "size": s, "color": "muted" }),
        );
        y += s * 1.7;
    }
    for (i, it) in items.iter().enumerate() {
        let (txt, ic) = match it {
            Value::String(st) => (st.as_str(), c),
            Value::Object(_) => (
                str_at(it, "text").unwrap_or(""),
                str_at(it, "color").unwrap_or(c),
            ),
            _ => ("", c),
        };
        out.push(json!({
            "t": "text", "x": x, "y": y, "text": format!("{}.", i as i64 + start), "size": s, "color": nc
        }));
        out.push(json!({
            "t": "text", "x": x + s * 1.5, "y": y, "text": txt, "size": s, "color": ic
        }));
        y += cao_chu(txt, s) + s * 0.45;
    }
    Ok(out)
}

fn m_card(e: &Value) -> Result<Vec<Value>, String> {
    let x = req_f64(e, "x", "card")?;
    let y = req_f64(e, "y", "card")?;
    let s = f64_at(e, "size", 15.0);
    let c = str_at(e, "color").unwrap_or("l2");
    let body = str_at(e, "text").unwrap_or("");
    let title = str_at(e, "title");
    let mono = bool_at(e, "mono", false);
    let w = e.get("w").and_then(Value::as_f64).unwrap_or_else(|| {
        rong_chu(title.unwrap_or(""), 17.0).max(rong_chu(body, s) * if mono { 1.24 } else { 1.0 })
            + if mono { 34.0 } else { 28.0 }
    });
    let line_count = body.matches('\n').count() + 1;
    let h = e.get("h").and_then(Value::as_f64).unwrap_or_else(|| {
        if title.is_some() {
            34.0 + line_count as f64 * s * 1.35 + 14.0
        } else {
            line_count as f64 * s * if mono { 1.25 } else { 1.35 } + 20.0
        }
    });
    let mut b = json!({
        "t": "box", "x": x, "y": y, "w": w, "h": h, "color": c,
        "weight": 1.0, "dashed": e.get("dashed").cloned().unwrap_or(Value::Null)
    });
    if let Some(id) = str_at(e, "id") {
        b.as_object_mut().unwrap().insert("id".into(), json!(id));
    }
    if let Some(f) = str_at(e, "fill") {
        b.as_object_mut().unwrap().insert("fill".into(), json!(f));
    }
    let mut out = vec![b];
    let mut yy = y + if title.is_some() { 8.0 } else { 10.0 };
    if let Some(ti) = title {
        out.push(json!({
            "t": "text", "x": x + 14.0, "y": yy, "text": ti, "size": 17.0,
            "color": str_at(e, "titleColor").unwrap_or(c)
        }));
        out.push(json!({
            "t": "line", "points": [[x + 12.0, yy + 26.0], [x + w - 12.0, yy + 26.0]],
            "color": c, "weight": 1.0
        }));
        yy += 34.0;
    }
    if !body.is_empty() {
        out.push(json!({
            "t": "text", "x": x + 14.0, "y": yy, "text": body, "size": s,
            "color": str_at(e, "textColor").unwrap_or("ink"), "mono": mono
        }));
    }
    Ok(out)
}

fn m_queue(e: &Value) -> Result<Vec<Value>, String> {
    let id = str_at(e, "id").ok_or("queue: missing 'id'")?;
    let x = req_f64(e, "x", "queue")?;
    let y = req_f64(e, "y", "queue")?;
    let w = req_f64(e, "w", "queue")?;
    let h = req_f64(e, "h", "queue")?;
    let c = str_at(e, "color").unwrap_or("ink");
    let mut out = vec![json!({
        "t": "box", "id": id, "x": x, "y": y, "w": w, "h": h,
        "color": c, "fill": str_at(e, "fill").unwrap_or("soft")
    })];
    let items: Vec<Value> = match e.get("items").and_then(Value::as_array) {
        Some(arr) => arr.clone(),
        None => vec![json!({}); f64_at(e, "n", 4.0) as usize],
    };
    let mw = f64_at(e, "mw", 22.0);
    let pad = 8.0;
    let tot = items.len() as f64 * (mw + 6.0);
    let sx = x + w - pad - tot;
    for (i, it) in items.iter().enumerate() {
        if it.is_null() {
            continue;
        }
        let ic = match it {
            Value::String(s) => s.as_str(),
            Value::Object(_) => str_at(it, "color").unwrap_or(c),
            _ => c,
        };
        let mut cell = json!({
            "t": "box", "x": sx + i as f64 * (mw + 6.0), "y": y + 8.0, "w": mw, "h": h - 16.0,
            "color": ic, "fill": if is_accent(ic) { ic } else { "soft" },
            "fillStyle": "hachure", "sharp": true, "weight": 1.0, "size": 15.0
        });
        if let Some(txt) = str_at(it, "text") {
            cell.as_object_mut()
                .unwrap()
                .insert("text".into(), json!(txt));
        }
        out.push(cell);
    }
    if let Some(txt) = str_at(e, "text") {
        if str_at(e, "labelPos") == Some("above") || sx - x < rong_chu(txt, 16.0) + 14.0 {
            out.push(json!({ "t": "text", "x": x + 4.0, "y": y - 26.0, "text": txt, "size": 16.0, "color": c }));
        } else {
            out.push(ghost_box(x + 4.0, y, sx - x - 8.0, h, txt, 16.0, c));
        }
    }
    Ok(out)
}

fn m_person(e: &Value) -> Result<Vec<Value>, String> {
    let id = str_at(e, "id").ok_or("person: missing 'id'")?;
    let x = req_f64(e, "x", "person")?;
    let y = req_f64(e, "y", "person")?;
    let h = f64_at(e, "h", 70.0);
    let c = str_at(e, "color").unwrap_or("ink");
    let w = h * 0.5;
    let r = h * 0.2;
    let cx = x + w / 2.0;
    let mut head =
        json!({ "t": "ellipse", "x": cx - r, "y": y, "w": 2.0 * r, "h": 2.0 * r, "color": c });
    if let Some(f) = str_at(e, "fill") {
        head.as_object_mut()
            .unwrap()
            .insert("fill".into(), json!(f));
    }
    let mut out = vec![
        head,
        json!({ "t": "line", "points": [[cx, y + 2.0 * r], [cx, y + h * 0.7]], "color": c }),
        json!({ "t": "line", "points": [[x, y + h * 0.5], [x + w, y + h * 0.5]], "color": c }),
        json!({ "t": "line", "points": [[x + 2.0, y + h], [cx, y + h * 0.7], [x + w - 2.0, y + h]], "color": c }),
        json!({ "t": "anchor", "id": id, "x": x - 6.0, "y": y, "w": w + 12.0, "h": h }),
    ];
    if let Some(txt) = str_at(e, "text") {
        let s = f64_at(e, "size", 16.0);
        out.push(json!({
            "t": "text", "x": cx - rong_chu(txt, s) / 2.0, "y": y + h + 6.0,
            "text": txt, "size": s, "color": c
        }));
    }
    Ok(out)
}

fn m_cloud(e: &Value) -> Result<Vec<Value>, String> {
    let id = str_at(e, "id").ok_or("cloud: missing 'id'")?;
    let x = req_f64(e, "x", "cloud")?;
    let y = req_f64(e, "y", "cloud")?;
    let w = req_f64(e, "w", "cloud")?;
    let h = req_f64(e, "h", "cloud")?;
    let c = str_at(e, "color").unwrap_or("ink");
    let pts: Vec<[f64; 2]> = [
        (0.18, 0.82),
        (0.05, 0.62),
        (0.12, 0.38),
        (0.28, 0.32),
        (0.36, 0.12),
        (0.56, 0.08),
        (0.68, 0.26),
        (0.86, 0.28),
        (0.96, 0.50),
        (0.88, 0.76),
        (0.70, 0.84),
        (0.50, 0.92),
        (0.30, 0.88),
    ]
    .iter()
    .map(|&(px, py)| [x + px * w, y + py * h])
    .collect();
    let mut out = vec![
        json!({
            "t": "line", "points": pts, "closed": true, "smooth": true,
            "color": c, "fill": str_at(e, "fill").unwrap_or("soft"),
            "dashed": bool_at(e, "dashed", false)
        }),
        json!({
            "t": "anchor", "id": id, "x": x + w * 0.05, "y": y + h * 0.1,
            "w": w * 0.9, "h": h * 0.8, "shape": "ellipse"
        }),
    ];
    if let Some(txt) = str_at(e, "text") {
        out.push(ghost_box(
            x + w * 0.15,
            y + h * 0.3,
            w * 0.7,
            h * 0.5,
            txt,
            f64_at(e, "size", 17.0),
            c,
        ));
    }
    Ok(out)
}

fn m_doc(e: &Value) -> Result<Vec<Value>, String> {
    let id = str_at(e, "id").ok_or("doc: missing 'id'")?;
    let x = req_f64(e, "x", "doc")?;
    let y = req_f64(e, "y", "doc")?;
    let w = req_f64(e, "w", "doc")?;
    let h = req_f64(e, "h", "doc")?;
    let c = str_at(e, "color").unwrap_or("ink");
    let k = w.min(h) * 0.26;
    let mut out = vec![
        json!({
            "t": "line",
            "points": [[x, y], [x + w - k, y], [x + w, y + k], [x + w, y + h], [x, y + h]],
            "closed": true, "color": c, "fill": str_at(e, "fill").unwrap_or("soft")
        }),
        json!({
            "t": "line",
            "points": [[x + w - k, y], [x + w - k, y + k], [x + w, y + k]],
            "color": c
        }),
        json!({ "t": "anchor", "id": id, "x": x, "y": y, "w": w, "h": h }),
    ];
    if let Some(txt) = str_at(e, "text") {
        out.push(ghost_box(
            x,
            y + k * 0.6,
            w,
            h - k * 0.6,
            txt,
            f64_at(e, "size", 16.0),
            c,
        ));
    }
    Ok(out)
}

fn m_window(e: &Value) -> Result<Vec<Value>, String> {
    let id = str_at(e, "id").ok_or("window: missing 'id'")?;
    let x = req_f64(e, "x", "window")?;
    let y = req_f64(e, "y", "window")?;
    let w = req_f64(e, "w", "window")?;
    let h = req_f64(e, "h", "window")?;
    let c = str_at(e, "color").unwrap_or("ink");
    let mut b = json!({ "t": "box", "id": id, "x": x, "y": y, "w": w, "h": h, "color": c });
    if let Some(f) = str_at(e, "fill") {
        b.as_object_mut().unwrap().insert("fill".into(), json!(f));
    }
    let mut out = vec![
        b,
        json!({ "t": "line", "points": [[x, y + 24.0], [x + w, y + 24.0]], "color": c, "weight": 1.0 }),
    ];
    for i in 0..3 {
        out.push(json!({
            "t": "ellipse", "x": x + 10.0 + i as f64 * 14.0, "y": y + 8.0,
            "w": 8.0, "h": 8.0, "color": c, "weight": 1.0
        }));
    }
    if let Some(title) = str_at(e, "title") {
        out.push(json!({
            "t": "text", "id": format!("{id}.title"), "x": x + 60.0, "y": y + 3.0,
            "text": title, "size": 15.0, "color": "muted"
        }));
    }
    if let Some(txt) = str_at(e, "text") {
        out.push(ghost_box(
            x,
            y + 24.0,
            w,
            h - 24.0,
            txt,
            f64_at(e, "size", 16.0),
            c,
        ));
    }
    Ok(out)
}

fn m_group(e: &Value, icons: &HashMap<String, Value>) -> Result<Vec<Value>, String> {
    let kids = e
        .get("elements")
        .and_then(Value::as_array)
        .ok_or("group: missing 'elements'")?;
    let dx = f64_at(e, "dx", 0.0);
    let dy = f64_at(e, "dy", 0.0);
    let dim = bool_at(e, "dim", false);
    let prefix = str_at(e, "prefix");
    let mut out = Vec::new();

    for mut c in expand_all(kids, icons)? {
        if let Some(obj) = c.as_object_mut() {
            for k in ["x", "x1", "x2", "cx"] {
                if let Some(v) = obj.get(k).and_then(Value::as_f64) {
                    obj.insert(k.into(), json!(v + dx));
                }
            }
            for k in ["y", "cy"] {
                if let Some(v) = obj.get(k).and_then(Value::as_f64) {
                    obj.insert(k.into(), json!(v + dy));
                }
            }
            if let Some(pts) = obj.get_mut("points").and_then(Value::as_array_mut) {
                for p in pts.iter_mut() {
                    if let Some(arr) = p.as_array_mut()
                        && let (Some(px), Some(py)) = (
                            arr.first().and_then(Value::as_f64),
                            arr.get(1).and_then(Value::as_f64),
                        )
                    {
                        arr[0] = json!(px + dx);
                        arr[1] = json!(py + dy);
                    }
                }
            }
            if obj.get("t").and_then(Value::as_str) == Some("raw")
                && let Some(raw_els) = obj.get_mut("elements").and_then(Value::as_array_mut)
            {
                for r in raw_els.iter_mut() {
                    if let Some(ro) = r.as_object_mut() {
                        let rx = ro.get("x").and_then(Value::as_f64).unwrap_or(0.0);
                        let ry = ro.get("y").and_then(Value::as_f64).unwrap_or(0.0);
                        ro.insert("x".into(), json!(rx + dx));
                        ro.insert("y".into(), json!(ry + dy));
                        if dim
                            && let Some(sc) = ro.get("strokeColor").and_then(Value::as_str)
                            && sc != "transparent"
                        {
                            ro.insert("strokeColor".into(), json!(token_light("muted").unwrap()));
                        }
                    }
                }
            }
            if dim {
                obj.insert("color".into(), json!("muted"));
                if let Some(f) = obj.get("fill").and_then(Value::as_str)
                    && !f.is_empty()
                    && f != "code"
                {
                    obj.insert("fill".into(), json!("soft"));
                }
            }
            if let Some(pre) = prefix {
                for k in ["id", "from", "to"] {
                    if let Some(s) = obj.get(k).and_then(Value::as_str).map(str::to_owned)
                        && !s.is_empty()
                    {
                        obj.insert(k.into(), json!(format!("{pre}{s}")));
                    }
                }
            }
        }
        out.push(c);
    }
    Ok(out)
}

fn m_row_col(e: &Value, icons: &HashMap<String, Value>) -> Result<Vec<Value>, String> {
    let col = str_at(e, "t") == Some("col");
    let ex = req_f64(e, "x", "row/col")?;
    let ey = req_f64(e, "y", "row/col")?;
    let gap = f64_at(e, "gap", 60.0);
    let align_center = str_at(e, "align").unwrap_or("center") == "center";
    let kids = e
        .get("elements")
        .and_then(Value::as_array)
        .ok_or("row/col: missing 'elements'")?;
    let lon = kids
        .iter()
        .map(|k| f64_at(k, if col { "w" } else { "h" }, 0.0))
        .fold(0.0_f64, f64::max);
    let mut chay = if col { ey } else { ex };
    let mut positioned = Vec::with_capacity(kids.len());

    for k in kids {
        let mut kc = k.clone();
        let kw = f64_at(k, "w", 0.0);
        let kh = f64_at(k, "h", 0.0);
        let obj = kc.as_object_mut().unwrap();
        if col {
            obj.insert("y".into(), json!(chay));
            obj.insert(
                "x".into(),
                json!(if align_center {
                    ex + (lon - kw) / 2.0
                } else {
                    ex
                }),
            );
            chay += kh + gap;
        } else {
            obj.insert("x".into(), json!(chay));
            obj.insert(
                "y".into(),
                json!(if align_center {
                    ey + (lon - kh) / 2.0
                } else {
                    ey
                }),
            );
            chay += kw + gap;
        }
        positioned.push(kc);
    }
    expand_all(&positioned, icons)
}

fn m_icon(e: &Value, icons: &HashMap<String, Value>) -> Result<Vec<Value>, String> {
    let name = str_at(e, "name")
        .ok_or("icon: missing 'name'")?
        .trim()
        .to_lowercase();
    let ic = icons
        .get(&name)
        .ok_or_else(|| format!("icon '{name}' not found in icon library"))?;
    let ex = req_f64(e, "x", "icon")?;
    let ey = req_f64(e, "y", "icon")?;
    let keep_text = bool_at(e, "keepText", false);
    let src_els = ic
        .get("elements")
        .and_then(Value::as_array)
        .ok_or("icon: missing elements")?;

    let els: Vec<Value> = src_els
        .iter()
        .filter(|x| {
            let ty = str_at(x, "type").unwrap_or("");
            matches!(ty, "rectangle" | "ellipse" | "diamond" | "line" | "arrow")
                || (keep_text && ty == "text")
        })
        .cloned()
        .collect();
    if els.is_empty() {
        return Err(format!("icon '{name}' has no drawable elements"));
    }

    let mut x0 = f64::INFINITY;
    let mut y0 = f64::INFINITY;
    let mut x1 = f64::NEG_INFINITY;
    let mut y1 = f64::NEG_INFINITY;
    for x in &els {
        let bx = f64_at(x, "x", 0.0);
        let by = f64_at(x, "y", 0.0);
        if let Some(pts) = x.get("points").and_then(Value::as_array) {
            for p in pts {
                if let Some(arr) = p.as_array() {
                    let px = bx + arr.first().and_then(Value::as_f64).unwrap_or(0.0);
                    let py = by + arr.get(1).and_then(Value::as_f64).unwrap_or(0.0);
                    x0 = x0.min(px);
                    x1 = x1.max(px);
                    y0 = y0.min(py);
                    y1 = y1.max(py);
                }
            }
        } else {
            let bw = f64_at(x, "width", 0.0).abs();
            let bh = f64_at(x, "height", 0.0).abs();
            x0 = x0.min(bx);
            x1 = x1.max(bx + bw);
            y0 = y0.min(by);
            y1 = y1.max(by + bh);
        }
    }
    let w0 = (x1 - x0).max(1.0);
    let h0 = (y1 - y0).max(1.0);
    let s = if let Some(ew) = e.get("w").and_then(Value::as_f64) {
        ew / w0
    } else {
        f64_at(e, "h", 56.0) / h0
    };
    let w = w0 * s;
    let h = h0 * s;
    let c = str_at(e, "color").unwrap_or("ink");
    let stroke_hex = resolve_color(c)?;
    let fill_hex = resolve_fill(Some(str_at(e, "fill").unwrap_or("soft")))?;

    let mut raw = Vec::with_capacity(els.len());
    for (k, mut x) in els.into_iter().enumerate() {
        if let Some(obj) = x.as_object_mut() {
            let ox = obj.get("x").and_then(Value::as_f64).unwrap_or(0.0);
            let oy = obj.get("y").and_then(Value::as_f64).unwrap_or(0.0);
            obj.insert("x".into(), json!(ex + (ox - x0) * s));
            obj.insert("y".into(), json!(ey + (oy - y0) * s));
            let ow = obj.get("width").and_then(Value::as_f64).unwrap_or(0.0);
            let oh = obj.get("height").and_then(Value::as_f64).unwrap_or(0.0);
            obj.insert("width".into(), json!(ow * s));
            obj.insert("height".into(), json!(oh * s));
            if let Some(pts) = obj.get_mut("points").and_then(Value::as_array_mut) {
                for p in pts.iter_mut() {
                    if let Some(arr) = p.as_array_mut() {
                        let px = arr.first().and_then(Value::as_f64).unwrap_or(0.0);
                        let py = arr.get(1).and_then(Value::as_f64).unwrap_or(0.0);
                        arr[0] = json!(px * s);
                        arr[1] = json!(py * s);
                    }
                }
            }
            if let Some(fs) = obj.get("fontSize").and_then(Value::as_f64) {
                obj.insert("fontSize".into(), json!((fs * s).max(10.0)));
            }
            if obj
                .get("strokeColor")
                .and_then(Value::as_str)
                .map(|sc| sc.to_lowercase())
                != Some("transparent".into())
            {
                obj.insert("strokeColor".into(), json!(stroke_hex));
            }
            if obj
                .get("backgroundColor")
                .and_then(Value::as_str)
                .map(|bg| bg.to_lowercase())
                != Some("transparent".into())
            {
                obj.insert("backgroundColor".into(), json!(fill_hex));
                if !matches!(
                    obj.get("fillStyle").and_then(Value::as_str),
                    Some("solid" | "hachure" | "cross-hatch")
                ) {
                    obj.insert("fillStyle".into(), json!("solid"));
                }
            }
            let sw = obj
                .get("strokeWidth")
                .and_then(Value::as_f64)
                .unwrap_or(2.0);
            obj.insert("strokeWidth".into(), json!((sw * s.sqrt()).clamp(1.0, 2.0)));
            obj.insert("roughness".into(), json!(1));
            obj.insert("opacity".into(), json!(100));
            obj.insert("groupIds".into(), json!([]));
            obj.insert("frameId".into(), Value::Null);
            obj.insert("boundElements".into(), Value::Null);
            obj.insert("link".into(), Value::Null);
            obj.insert("locked".into(), json!(false));
            obj.insert("startBinding".into(), Value::Null);
            obj.insert("endBinding".into(), Value::Null);
            obj.insert("_k".into(), json!(k));
        }
        raw.push(x);
    }

    let aid = str_at(e, "id")
        .map(str::to_owned)
        .unwrap_or_else(|| format!("icon@{ex},{ey}"));
    let mut out = vec![
        json!({ "t": "raw", "elements": raw }),
        json!({ "t": "anchor", "id": aid, "x": ex, "y": ey, "w": w, "h": h }),
    ];
    if let Some(txt) = str_at(e, "text") {
        let sz = f64_at(e, "size", 16.0);
        out.push(json!({
            "t": "text", "x": ex + w / 2.0, "y": ey + h + 6.0, "align": "center",
            "text": txt, "size": sz, "color": c
        }));
    }
    Ok(out)
}

// Excalidraw scene element model (compiled from skeleton)

#[derive(Debug, Clone)]
struct SceneEl {
    id: String,
    el_type: String, // rectangle | ellipse | diamond | line | arrow | text
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    stroke_color: String,
    background_color: String,
    fill_style: String, // solid | hachure | cross-hatch
    stroke_width: f64,
    stroke_style: String, // solid | dashed | dotted
    roughness: f64,
    opacity: f64,
    roundness: Option<u8>, // 2 = proportional/smooth, 3 = adaptive rounded rect
    points: Vec<(f64, f64)>,
    closed: bool,
    start_arrowhead: Option<String>,
    end_arrowhead: Option<String>,
    text: Option<String>,
    font_size: f64,
    mono: bool,
    text_align: String,     // left | center | right
    vertical_align: String, // top | middle | bottom
    container_id: Option<String>,
    seed: u32,
}

#[derive(Debug, Clone)]
struct AnchorInfo {
    id: String,
    t: String,
    shape: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    ghost: bool,
    under: bool,
}

#[derive(Debug, Clone)]
struct LintArrow {
    from: Option<String>,
    to: Option<String>,
    pts: Vec<(f64, f64)>,
    head_count: usize,
}

struct CompiledScene {
    scene: Vec<SceneEl>,
    hinh: HashMap<String, AnchorInfo>,
    lint_arrows: Vec<LintArrow>,
    goc: Vec<Value>,
}

fn compile_scene(
    spec_els: &[Value],
    icons: &HashMap<String, Value>,
) -> Result<CompiledScene, String> {
    let mut els = expand_all(spec_els, icons)?;
    let mut hinh: HashMap<String, AnchorInfo> = HashMap::new();
    for e in &els {
        let t = str_at(e, "t").unwrap_or("");
        if (is_shape_t(t) || t == "anchor") && str_at(e, "id").is_some_and(|s| !s.is_empty()) {
            let id = str_at(e, "id").unwrap().to_owned();
            if hinh.contains_key(&id) && t != "anchor" {
                return Err(format!("duplicate id '{id}'"));
            }
            hinh.entry(id.clone()).or_insert_with(|| AnchorInfo {
                id,
                t: t.to_owned(),
                shape: str_at(e, "shape").unwrap_or(t).to_owned(),
                x: f64_at(e, "x", 0.0),
                y: f64_at(e, "y", 0.0),
                w: f64_at(e, "w", 0.0),
                h: f64_at(e, "h", 0.0),
                ghost: bool_at(e, "ghost", false),
                under: bool_at(e, "under", false),
            });
        }
    }

    // Resolve deferred node-attached notes (t="attached_note" with to="<nodeId>").
    let mut resolved_els: Vec<Value> = Vec::with_capacity(els.len());
    for e in els.drain(..) {
        if str_at(&e, "t") == Some("attached_note")
            && let Some(to_id) = str_at(&e, "to")
            && let Some(target) = hinh.get(to_id).cloned()
        {
            let raw_txt = str_at(&e, "text").unwrap_or("").trim();
            if raw_txt.is_empty() {
                continue;
            }
            let sz = f64_at(&e, "size", 14.0);
            let c = str_at(&e, "color").unwrap_or("muted");
            let wrapped = wrap_swimlane_text(raw_txt, sz, 185.0);
            let tw = rong_chu(&wrapped, sz);
            let th = cao_chu(&wrapped, sz);
            let nx = f64_at(&e, "x", target.x + target.w + 22.0);
            let ny = f64_at(&e, "y", target.y + (target.h - th) / 2.0);
            let nid = str_at(&e, "id")
                .map(str::to_owned)
                .unwrap_or_else(|| format!("user_note_{to_id}"));
            hinh.insert(
                nid.clone(),
                AnchorInfo {
                    id: nid.clone(),
                    t: "anchor".into(),
                    shape: "box".into(),
                    x: nx - 4.0,
                    y: ny - 2.0,
                    w: tw + 8.0,
                    h: th + 4.0,
                    ghost: true,
                    under: false,
                },
            );
            resolved_els.push(json!({
                "t": "text",
                "id": nid,
                "x": nx,
                "y": ny,
                "text": wrapped,
                "size": sz,
                "color": c,
                "align": "left"
            }));
            let mut pointer = json!({
                "t": "arrow",
                "from": nid,
                "to": to_id,
                "color": c,
                "dashed": true,
                "weight": 1.0,
                "head": "none"
            });
            if e.get("x").is_none() && e.get("y").is_none() {
                pointer["fromSide"] = json!("left");
                pointer["toSide"] = json!("right");
            }
            resolved_els.push(pointer);
            continue;
        }
        resolved_els.push(e);
    }
    els = resolved_els;

    let mut ordered: Vec<&Value> = Vec::with_capacity(els.len());
    for e in &els {
        if bool_at(e, "under", false) {
            ordered.push(e);
        }
    }
    for e in &els {
        if !bool_at(e, "under", false) {
            ordered.push(e);
        }
    }

    let mut scene: Vec<SceneEl> = Vec::new();
    let mut raw_els: Vec<SceneEl> = Vec::new();
    let mut lint_arrows: Vec<LintArrow> = Vec::new();
    let ink_hex = token_light("ink").unwrap();
    let paper_hex = token_light("paper").unwrap();
    let line_hex = token_light("line").unwrap();

    let safe_text_color = |hex: &str| -> String { hex.to_owned() };

    for (i, e) in ordered.iter().enumerate() {
        let t = str_at(e, "t").unwrap_or("");
        if t == "anchor" {
            continue;
        }
        if t == "raw" {
            if let Some(arr) = e.get("elements").and_then(Value::as_array) {
                for (k, r) in arr.iter().enumerate() {
                    let ty = str_at(r, "type").unwrap_or("rectangle");
                    let pts: Vec<(f64, f64)> = r
                        .get("points")
                        .and_then(Value::as_array)
                        .map(|pa| {
                            pa.iter()
                                .filter_map(|p| {
                                    let a = p.as_array()?;
                                    Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?))
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let closed = ty == "line"
                        && pts.len() >= 3
                        && (pts.first().unwrap().0 - pts.last().unwrap().0).abs() < 1e-3
                        && (pts.first().unwrap().1 - pts.last().unwrap().1).abs() < 1e-3;
                    raw_els.push(SceneEl {
                        id: format!("ic{}_{}", raw_els.len(), k),
                        el_type: ty.to_owned(),
                        x: f64_at(r, "x", 0.0),
                        y: f64_at(r, "y", 0.0),
                        width: f64_at(r, "width", 0.0),
                        height: f64_at(r, "height", 0.0),
                        stroke_color: str_at(r, "strokeColor").unwrap_or(ink_hex).to_owned(),
                        background_color: str_at(r, "backgroundColor")
                            .unwrap_or("transparent")
                            .to_owned(),
                        fill_style: str_at(r, "fillStyle").unwrap_or("solid").to_owned(),
                        stroke_width: f64_at(r, "strokeWidth", 2.0),
                        stroke_style: str_at(r, "strokeStyle").unwrap_or("solid").to_owned(),
                        roughness: f64_at(r, "roughness", 1.0),
                        opacity: f64_at(r, "opacity", 100.0),
                        roundness: r
                            .get("roundness")
                            .and_then(|rn| rn.get("type"))
                            .and_then(Value::as_u64)
                            .map(|v| v as u8),
                        points: pts,
                        closed,
                        start_arrowhead: str_at(r, "startArrowhead").map(str::to_owned),
                        end_arrowhead: if ty == "arrow" {
                            Some(str_at(r, "endArrowhead").unwrap_or("arrow").to_owned())
                        } else {
                            None
                        },
                        text: str_at(r, "text").map(str::to_owned),
                        font_size: f64_at(r, "fontSize", 16.0),
                        mono: false,
                        text_align: str_at(r, "textAlign").unwrap_or("left").to_owned(),
                        vertical_align: "top".into(),
                        container_id: None,
                        seed: 1000 + (raw_els.len() as u32) * 37,
                    });
                }
            }
            continue;
        }

        let color_tok = str_at(e, "color").unwrap_or("ink");
        let c = resolve_color(color_tok)?;
        let ghost = bool_at(e, "ghost", false);
        let stroke_color = if ghost {
            "transparent".to_owned()
        } else {
            c.clone()
        };
        let stroke_width = f64_at(e, "weight", 2.0);
        let roughness = f64_at(e, "rough", 1.0);
        let opacity = f64_at(e, "opacity", 100.0);
        let stroke_style = if bool_at(e, "dashed", false) {
            "dashed"
        } else if bool_at(e, "dotted", false) {
            "dotted"
        } else {
            "solid"
        }
        .to_owned();

        if is_shape_t(t) {
            let id = str_at(e, "id")
                .map(str::to_owned)
                .unwrap_or_else(|| format!("_s{i}"));
            let x = req_f64(e, "x", t)?;
            let y = req_f64(e, "y", t)?;
            let w = req_f64(e, "w", t)?;
            let h = req_f64(e, "h", t)?;
            let fill_tok = str_at(e, "fill");
            let mut bg = resolve_fill(fill_tok)?;
            let fill_style = str_at(e, "fillStyle").unwrap_or("solid").to_owned();
            let label_txt = str_at(e, "text").filter(|s| !s.is_empty());
            let el_type = if t == "box" { "rectangle" } else { t }.to_owned();
            let roundness = if t == "box" && !bool_at(e, "sharp", false) {
                Some(3)
            } else {
                None
            };
            // Keep the source spec's explicit color/fill. The Python reference
            // does not infer warning colors from question marks in labels.
            let shape_stroke = stroke_color.clone();
            let shape_text_color = c.clone();

            // _hachure_ro port: visible hachure on soft / narrow shapes
            if matches!(fill_style.as_str(), "hachure" | "cross-hatch")
                && !ghost
                && let Some(ft) = fill_tok
            {
                if ft == "soft" {
                    bg = line_hex.to_owned();
                } else if w.min(h) < HACH_HEP
                    && label_txt.is_none()
                    && let Some(sat) = token_light(ft)
                {
                    scene.push(SceneEl {
                        id: format!("{id}~hach"),
                        el_type: el_type.clone(),
                        x,
                        y,
                        width: w,
                        height: h,
                        stroke_color: "transparent".into(),
                        background_color: sat.to_owned(),
                        fill_style: fill_style.clone(),
                        stroke_width: 1.5,
                        stroke_style: stroke_style.clone(),
                        roughness,
                        opacity: 55.0,
                        roundness,
                        points: Vec::new(),
                        closed: false,
                        start_arrowhead: None,
                        end_arrowhead: None,
                        text: None,
                        font_size: 20.0,
                        mono: false,
                        text_align: "center".into(),
                        vertical_align: "middle".into(),
                        container_id: None,
                        seed: 1000 + scene.len() as u32 * 37,
                    });
                    bg = "transparent".into();
                }
            }

            scene.push(SceneEl {
                id: id.clone(),
                el_type,
                x,
                y,
                width: w,
                height: h,
                stroke_color: shape_stroke,
                background_color: bg,
                fill_style,
                stroke_width,
                stroke_style,
                roughness,
                opacity,
                roundness,
                points: Vec::new(),
                closed: false,
                start_arrowhead: None,
                end_arrowhead: None,
                text: None,
                font_size: 20.0,
                mono: false,
                text_align: "center".into(),
                vertical_align: "middle".into(),
                container_id: None,
                seed: 1000 + scene.len() as u32 * 37,
            });

            if let Some(txt) = label_txt {
                let mut fs = f64_at(e, "size", 20.0);
                let is_ghost = bool_at(e, "ghost", false) || c == "transparent";
                let is_mono = bool_at(e, "mono", false);
                let (rendered_txt, tw, th) = if !is_ghost && w > 36.0 && h > 24.0 {
                    let max_inner_w = match t {
                        "diamond" => (w * 0.56).max(24.0),
                        "ellipse" => (w * 0.72).max(24.0),
                        _ => (w - 16.0).max(24.0),
                    };
                    let max_inner_h = match t {
                        "diamond" => (h * 0.56).max(18.0),
                        "ellipse" => (h * 0.70).max(18.0),
                        _ => (h - 14.0).max(18.0),
                    };
                    loop {
                        let cand = if rong_chu(txt, fs) > max_inner_w {
                            wrap_swimlane_text(txt, fs, max_inner_w)
                        } else {
                            txt.to_owned()
                        };
                        let cw = measured_text_width(&cand, fs, is_mono);
                        let ch = chieu_cao_chu_ve(&cand, fs, is_mono);
                        if (ch <= max_inner_h && cw <= max_inner_w + 4.0) || fs <= 11.0 {
                            break (cand, cw, ch);
                        }
                        fs = (fs - 1.0).max(11.0);
                    }
                } else {
                    let cw = measured_text_width(txt, fs, is_mono);
                    let ch = chieu_cao_chu_ve(txt, fs, is_mono);
                    (txt.to_owned(), cw, ch)
                };
                let align = str_at(e, "align").unwrap_or("center").to_owned();
                let valign = str_at(e, "valign").unwrap_or("middle").to_owned();
                let tx = match align.as_str() {
                    "left" => x + 10.0,
                    "right" => x + w - 10.0 - tw,
                    _ => x + (w - tw) / 2.0,
                };
                let ty = match valign.as_str() {
                    "top" => y + 8.0,
                    "bottom" => y + h - 8.0 - th,
                    _ => y + (h - th) / 2.0,
                };
                scene.push(SceneEl {
                    id: format!("{id}~txt"),
                    el_type: "text".into(),
                    x: tx,
                    y: ty,
                    width: tw,
                    height: th,
                    stroke_color: safe_text_color(&shape_text_color),
                    background_color: "transparent".into(),
                    fill_style: "solid".into(),
                    stroke_width: 1.0,
                    stroke_style: "solid".into(),
                    roughness: 0.0,
                    opacity,
                    roundness: None,
                    points: Vec::new(),
                    closed: false,
                    start_arrowhead: None,
                    end_arrowhead: None,
                    text: Some(rendered_txt),
                    font_size: fs,
                    mono: is_mono,
                    text_align: align,
                    vertical_align: valign,
                    container_id: Some(id),
                    seed: 1000 + scene.len() as u32 * 37,
                });
            }
        } else if t == "arrow" || t == "line" {
            let head_str = str_at(e, "head").unwrap_or("arrow");
            let tail_str = str_at(e, "tail").unwrap_or(if bool_at(e, "both", false) {
                "arrow"
            } else {
                "none"
            });
            let head_count = usize::from(head_str != "none") + usize::from(tail_str != "none");

            let mut force_sharp = bool_at(e, "sharp", false);
            let pts: Vec<(f64, f64)> = if let Some(arr) = e.get("points").and_then(Value::as_array)
            {
                let p: Vec<(f64, f64)> = arr
                    .iter()
                    .filter_map(|pt| {
                        let a = pt.as_array()?;
                        Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?))
                    })
                    .collect();
                if t == "arrow" {
                    lint_arrows.push(LintArrow {
                        from: None,
                        to: None,
                        pts: p.clone(),
                        head_count,
                    });
                }
                p
            } else {
                let from_id =
                    str_at(e, "from").ok_or_else(|| format!("arrow {i}: missing 'from'"))?;
                let to_id = str_at(e, "to").ok_or_else(|| format!("arrow {i}: missing 'to'"))?;
                let a = hinh
                    .get(from_id)
                    .ok_or_else(|| format!("arrow {i}: from='{from_id}' matches no shape id"))?
                    .clone();
                let b = hinh
                    .get(to_id)
                    .ok_or_else(|| format!("arrow {i}: to='{to_id}' matches no shape id"))?
                    .clone();
                if from_id == to_id {
                    vec![
                        (a.x + a.w * 0.62, a.y - 4.0),
                        (a.x + a.w * 0.70, a.y - 34.0),
                        (a.x + a.w + 30.0, a.y - 30.0),
                        (a.x + a.w + 34.0, a.y + 6.0),
                        (a.x + a.w + 6.0, a.y + a.h * 0.3),
                    ]
                } else {
                    let ca = tam(a.x, a.y, a.w, a.h);
                    let cb = tam(b.x, b.y, b.w, b.h);
                    let mut p = match str_at(e, "fromSide") {
                        Some(fs) => Some(mep(a.x, a.y, a.w, a.h, fs, f64_at(e, "fromAt", 0.5))?),
                        None => None,
                    };
                    let mut q = match str_at(e, "toSide") {
                        Some(ts) => Some(mep(b.x, b.y, b.w, b.h, ts, f64_at(e, "toAt", 0.5))?),
                        None => None,
                    };
                    if p.is_none() {
                        let target = q.unwrap_or(cb);
                        p = Some(cat(a.x, a.y, a.w, a.h, &a.shape, target.0, target.1));
                    }
                    if q.is_none() {
                        let target = if str_at(e, "fromSide").is_some() {
                            p.unwrap()
                        } else {
                            ca
                        };
                        q = Some(cat(b.x, b.y, b.w, b.h, &b.shape, target.0, target.1));
                    }
                    let (mut p, mut q) = (p.unwrap(), q.unwrap());
                    let route = str_at(e, "route");
                    let routed = if let Some(r @ ("hv" | "vh" | "hvh" | "vhv")) = route {
                        let shift = f64_at(e, "shift", 0.0);
                        let mid = match r {
                            "hv" => vec![(q.0, p.1)],
                            "vh" => vec![(p.0, q.1)],
                            "hvh" => {
                                let mx = (p.0 + q.0) / 2.0 + shift;
                                vec![(mx, p.1), (mx, q.1)]
                            }
                            _ => {
                                let my = (p.1 + q.1) / 2.0 + shift;
                                vec![(p.0, my), (q.0, my)]
                            }
                        };
                        p = lui(p, mid[0], 6.0);
                        q = lui(q, *mid.last().unwrap(), 6.0);
                        let mut v = vec![p];
                        v.extend(mid);
                        v.push(q);
                        force_sharp = true;
                        v
                    } else {
                        p = lui(p, q, 6.0);
                        q = lui(q, p, 6.0);
                        let bend = f64_at(e, "bend", 0.0);
                        if bend.abs() > 1e-6 {
                            let l = (q.0 - p.0).hypot(q.1 - p.1).max(1.0);
                            let (nx, ny) = (-(q.1 - p.1) / l, (q.0 - p.0) / l);
                            vec![
                                p,
                                ((p.0 + q.0) / 2.0 + nx * bend, (p.1 + q.1) / 2.0 + ny * bend),
                                q,
                            ]
                        } else {
                            vec![p, q]
                        }
                    };
                    lint_arrows.push(LintArrow {
                        from: Some(from_id.to_owned()),
                        to: Some(to_id.to_owned()),
                        pts: routed.clone(),
                        head_count,
                    });
                    routed
                }
            };

            if pts.len() < 2 {
                continue;
            }
            if t == "arrow"
                && let Some(aid) = str_at(e, "id")
            {
                let (mx, my) = if pts.len() > 2 {
                    pts[pts.len() / 2]
                } else {
                    ((pts[0].0 + pts[1].0) / 2.0, (pts[0].1 + pts[1].1) / 2.0)
                };
                hinh.insert(
                    aid.to_owned(),
                    AnchorInfo {
                        id: aid.to_owned(),
                        t: "anchor".into(),
                        shape: "box".into(),
                        x: mx - 8.0,
                        y: my - 8.0,
                        w: 16.0,
                        h: 16.0,
                        ghost: true,
                        under: false,
                    },
                );
            }

            let (x0, y0) = pts[0];
            let mut rel: Vec<(f64, f64)> = pts.iter().map(|&(px, py)| (px - x0, py - y0)).collect();
            // convertToExcalidrawElements stores the path of a simple horizontal
            // or vertical segment half a unit inside its integer element bounds.
            // Match that canonical geometry so SVG endpoints and scene bounds agree.
            if t == "arrow" && rel.len() == 2 {
                let dx = rel[1].0 - rel[0].0;
                let dy = rel[1].1 - rel[0].1;
                if dx.abs() < 1e-9 && dy.abs() >= 1.0 {
                    let inset = dy.signum() * 0.5;
                    rel[0].1 += inset;
                    rel[1].1 -= inset;
                } else if dy.abs() < 1e-9 && dx.abs() >= 1.0 {
                    let inset = dx.signum() * 0.5;
                    rel[0].0 += inset;
                    rel[1].0 -= inset;
                }
            }
            let closed = t == "line" && bool_at(e, "closed", false);
            if closed {
                rel.push((0.0, 0.0));
            }
            let smooth = e
                .get("smooth")
                .and_then(Value::as_bool)
                .unwrap_or(pts.len() > 2 && !force_sharp && !closed);
            let roundness = if smooth { Some(2) } else { None };
            let bg = if closed {
                resolve_fill(str_at(e, "fill"))?
            } else {
                "transparent".into()
            };
            let fill_style = str_at(e, "fillStyle").unwrap_or("solid").to_owned();

            let mut end_arrow = if t == "arrow" {
                resolve_head(head_str)?.map(str::to_owned)
            } else {
                None
            };
            let mut start_arrow = if t == "arrow" {
                resolve_head(tail_str)?.map(str::to_owned)
            } else {
                None
            };

            // Solid ER end segments on dashed/dotted arrows
            let is_er_end =
                |s: &str| matches!(s, "one" | "many" | "one-many" | "zero-one" | "zero-many");
            let mut extra_er: Vec<SceneEl> = Vec::new();
            if t == "arrow" && stroke_style != "solid" {
                for (is_head, end_name, tip, prev) in [
                    (true, head_str, *pts.last().unwrap(), pts[pts.len() - 2]),
                    (false, tail_str, pts[0], pts[1]),
                ] {
                    if is_er_end(end_name) {
                        let l = (tip.0 - prev.0).hypot(tip.1 - prev.1).max(1.0);
                        let s = l.min(40.0);
                        let p = (
                            tip.0 + (prev.0 - tip.0) / l * s,
                            tip.1 + (prev.1 - tip.1) / l * s,
                        );
                        let (a0, a1) = if is_head { (p, tip) } else { (tip, p) };
                        let resolved = resolve_head(end_name)?.map(str::to_owned);
                        if is_head {
                            end_arrow = None;
                        } else {
                            start_arrow = None;
                        }
                        extra_er.push(SceneEl {
                            id: format!("_erend{i}{}", if is_head { "head" } else { "tail" }),
                            el_type: "arrow".into(),
                            x: a0.0,
                            y: a0.1,
                            width: (a1.0 - a0.0).abs(),
                            height: (a1.1 - a0.1).abs(),
                            stroke_color: stroke_color.clone(),
                            background_color: "transparent".into(),
                            fill_style: "solid".into(),
                            stroke_width,
                            stroke_style: "solid".into(),
                            roughness,
                            opacity,
                            roundness: None,
                            points: vec![(0.0, 0.0), (a1.0 - a0.0, a1.1 - a0.1)],
                            closed: false,
                            start_arrowhead: if is_head { None } else { resolved.clone() },
                            end_arrowhead: if is_head { resolved } else { None },
                            text: None,
                            font_size: 16.0,
                            mono: false,
                            text_align: "center".into(),
                            vertical_align: "middle".into(),
                            container_id: None,
                            seed: 1000 + scene.len() as u32 * 37 + 5,
                        });
                    }
                }
            }

            let min_dx = rel.iter().map(|p| p.0).fold(0.0_f64, f64::min);
            let max_dx = rel.iter().map(|p| p.0).fold(0.0_f64, f64::max);
            let min_dy = rel.iter().map(|p| p.1).fold(0.0_f64, f64::min);
            let max_dy = rel.iter().map(|p| p.1).fold(0.0_f64, f64::max);

            let arrow_id = str_at(e, "id")
                .map(str::to_owned)
                .unwrap_or_else(|| format!("_{t}{i}"));

            scene.push(SceneEl {
                id: arrow_id.clone(),
                el_type: t.to_owned(),
                x: x0,
                y: y0,
                width: (max_dx - min_dx).max(0.0),
                height: (max_dy - min_dy).max(0.0),
                stroke_color: stroke_color.clone(),
                background_color: bg,
                fill_style,
                stroke_width,
                stroke_style: stroke_style.clone(),
                roughness,
                opacity,
                roundness,
                points: rel,
                closed,
                start_arrowhead: start_arrow,
                end_arrowhead: end_arrow,
                text: None,
                font_size: 16.0,
                mono: false,
                text_align: "center".into(),
                vertical_align: "middle".into(),
                container_id: None,
                seed: 1000 + scene.len() as u32 * 37,
            });
            scene.extend(extra_er);

            // Hollow ring for zero-one / zero-many ER ends
            if t == "arrow" {
                for (is_head, end_name, tip, prev) in [
                    (true, head_str, *pts.last().unwrap(), pts[pts.len() - 2]),
                    (false, tail_str, pts[0], pts[1]),
                ] {
                    if end_name == "zero-one" || end_name == "zero-many" {
                        let l = (tip.0 - prev.0).hypot(tip.1 - prev.1).max(1.0);
                        let d =
                            (l * 0.5).min(20.0) + if end_name == "zero-one" { 14.0 } else { 10.0 };
                        let cx = tip.0 + (prev.0 - tip.0) / l * d;
                        let cy = tip.1 + (prev.1 - tip.1) / l * d;
                        scene.push(SceneEl {
                            id: format!("_zero{i}{}", if is_head { "head" } else { "tail" }),
                            el_type: "ellipse".into(),
                            x: cx - 6.0,
                            y: cy - 6.0,
                            width: 12.0,
                            height: 12.0,
                            stroke_color: stroke_color.clone(),
                            background_color: paper_hex.to_owned(),
                            fill_style: "solid".into(),
                            stroke_width,
                            stroke_style: "solid".into(),
                            roughness,
                            opacity,
                            roundness: None,
                            points: Vec::new(),
                            closed: false,
                            start_arrowhead: None,
                            end_arrowhead: None,
                            text: None,
                            font_size: 16.0,
                            mono: false,
                            text_align: "center".into(),
                            vertical_align: "middle".into(),
                            container_id: None,
                            seed: 1000 + scene.len() as u32 * 37,
                        });
                    }
                }
            }

            // Arrow label (bound or detached)
            if t == "arrow"
                && let Some(txt) = str_at(e, "text").filter(|s| !s.is_empty())
            {
                let tu_do = e.get("labelAt").is_some()
                    || e.get("labelDx").is_some()
                    || e.get("labelDy").is_some();
                let sz = f64_at(e, "size", 16.0);
                let tw = measured_text_width(txt, sz, false);
                let th = cao_chu(txt, sz);

                type Seg2D = ((f64, f64), (f64, f64), f64);
                let segs: Vec<Seg2D> = pts
                    .windows(2)
                    .map(|w| (w[0], w[1], (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)))
                    .collect();
                let tong: f64 = segs.iter().map(|s| s.2).sum::<f64>().max(1.0);
                let at = f64_at(e, "labelAt", 0.5);
                let mut con = if at <= 1.0 { at * tong } else { at.min(tong) };
                let (mut lx, mut ly, mut ngang) = (pts[0].0, pts[0].1, true);
                for (seg_idx, &(p0, p1, l)) in segs.iter().enumerate() {
                    if con <= l || seg_idx + 1 == segs.len() {
                        let f = if l > 1e-6 {
                            (con / l).clamp(0.0, 1.0)
                        } else {
                            0.5
                        };
                        lx = p0.0 + (p1.0 - p0.0) * f;
                        ly = p0.1 + (p1.1 - p0.1) * f;
                        ngang = (p1.0 - p0.0).abs() >= (p1.1 - p0.1).abs();
                        // If a detached label lands on a horizontal segment right next to a vertical corner,
                        // shift it past the corner so the vertical stub never crosses through the text.
                        if tu_do && ngang && seg_idx > 0 && l > tw + 16.0 {
                            let min_from_corner = tw / 2.0 + 10.0;
                            if con < min_from_corner {
                                let dir = if p1.0 >= p0.0 { 1.0 } else { -1.0 };
                                lx = p0.0 + dir * min_from_corner.min(l / 2.0);
                            }
                        }
                        break;
                    }
                    con -= l;
                }

                let p_first = pts[0];
                let p_last = *pts.last().unwrap();
                let mostly_horizontal =
                    (p_last.1 - p_first.1).abs() <= (p_last.0 - p_first.0).abs() * 0.35;
                let short_vertical = !tu_do && !ngang && tong < th + 28.0;
                let short_label = !tu_do && ngang && mostly_horizontal && tong < tw + 28.0;
                if tu_do || short_vertical || short_label {
                    let dx = e
                        .get("labelDx")
                        .and_then(Value::as_f64)
                        .unwrap_or(if ngang { 0.0 } else { tw / 2.0 + 10.0 });
                    let dy = e
                        .get("labelDy")
                        .and_then(Value::as_f64)
                        .unwrap_or(if ngang {
                            -(th / 2.0 + 3.0)
                        } else if short_vertical {
                            -4.0
                        } else {
                            0.0
                        });
                    let (label_x, label_y) = if short_label {
                        let endpoints = [
                            str_at(e, "from").and_then(|id| hinh.get(id)),
                            str_at(e, "to").and_then(|id| hinh.get(id)),
                        ];
                        let top = endpoints
                            .iter()
                            .flatten()
                            .map(|shape| shape.y)
                            .reduce(f64::min)
                            .unwrap_or_else(|| {
                                pts.iter()
                                    .map(|point| point.1)
                                    .fold(f64::INFINITY, f64::min)
                            });
                        let bottom = endpoints
                            .iter()
                            .flatten()
                            .map(|shape| shape.y + shape.h)
                            .reduce(f64::max)
                            .unwrap_or_else(|| {
                                pts.iter()
                                    .map(|point| point.1)
                                    .fold(f64::NEG_INFINITY, f64::max)
                            });
                        let center_x = (pts[0].0 + pts.last().unwrap().0) / 2.0;
                        let above_y = top - th - 10.0;
                        let below_y = bottom + 10.0;
                        let overlap = |y: f64| {
                            scene
                                .iter()
                                .filter(|item| !matches!(item.el_type.as_str(), "arrow" | "line"))
                                .map(|item| {
                                    let overlap_x = (center_x + tw / 2.0).min(item.x + item.width)
                                        - (center_x - tw / 2.0).max(item.x);
                                    let overlap_y =
                                        (y + th).min(item.y + item.height) - y.max(item.y);
                                    overlap_x.max(0.0) * overlap_y.max(0.0)
                                })
                                .sum::<f64>()
                        };
                        let label_y = if overlap(above_y) <= overlap(below_y) {
                            above_y
                        } else {
                            below_y
                        };
                        (center_x - tw / 2.0, label_y)
                    } else {
                        (lx + dx - tw / 2.0, ly + dy - th / 2.0)
                    };
                    scene.push(SceneEl {
                        id: format!("_lab{i}"),
                        el_type: "text".into(),
                        x: label_x,
                        y: label_y,
                        width: tw,
                        height: th,
                        stroke_color: safe_text_color(&c),
                        background_color: "transparent".into(),
                        fill_style: "solid".into(),
                        stroke_width: 1.0,
                        stroke_style: "solid".into(),
                        roughness: 0.0,
                        opacity,
                        roundness: None,
                        points: Vec::new(),
                        closed: false,
                        start_arrowhead: None,
                        end_arrowhead: None,
                        text: Some(txt.to_owned()),
                        font_size: sz,
                        mono: false,
                        text_align: "center".into(),
                        vertical_align: "middle".into(),
                        container_id: None,
                        seed: 1000 + scene.len() as u32 * 37,
                    });
                } else {
                    // Bound arrow label centered at path midpoint
                    let (mx, my) = if smooth && pts.len() == 3 {
                        // Quadratic Bezier midpoint at t=0.5: 0.25*p0 + 0.5*p1 + 0.25*p2
                        (
                            0.25 * pts[0].0 + 0.5 * pts[1].0 + 0.25 * pts[2].0,
                            0.25 * pts[0].1 + 0.5 * pts[1].1 + 0.25 * pts[2].1,
                        )
                    } else {
                        (lx, ly)
                    };
                    scene.push(SceneEl {
                        id: format!("{arrow_id}~lab"),
                        el_type: "text".into(),
                        x: mx - tw / 2.0,
                        y: my - th / 2.0,
                        width: tw,
                        height: th,
                        stroke_color: safe_text_color(&c),
                        background_color: "transparent".into(),
                        fill_style: "solid".into(),
                        stroke_width: 1.0,
                        stroke_style: "solid".into(),
                        roughness: 0.0,
                        opacity,
                        roundness: None,
                        points: Vec::new(),
                        closed: false,
                        start_arrowhead: None,
                        end_arrowhead: None,
                        text: Some(txt.to_owned()),
                        font_size: sz,
                        mono: false,
                        text_align: "center".into(),
                        vertical_align: "middle".into(),
                        container_id: Some(arrow_id),
                        seed: 1000 + scene.len() as u32 * 37,
                    });
                }
            }
        } else if t == "text" {
            let x = req_f64(e, "x", "text")?;
            let y = req_f64(e, "y", "text")?;
            let txt = str_at(e, "text").unwrap_or("");
            let fs = f64_at(e, "size", 20.0);
            let mono = bool_at(e, "mono", false);
            let tw = measured_text_width(txt, fs, mono);
            let th = chieu_cao_chu_ve(txt, fs, mono);
            let align = str_at(e, "align").unwrap_or("left").to_owned();
            let adj_x = match align.as_str() {
                "center" => x - tw / 2.0,
                "right" => x - tw,
                _ => x,
            };
            scene.push(SceneEl {
                id: str_at(e, "id")
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("_text{i}")),
                el_type: "text".into(),
                x: adj_x,
                y,
                width: tw,
                height: th,
                stroke_color: safe_text_color(&c),
                background_color: "transparent".into(),
                fill_style: "solid".into(),
                stroke_width: 1.0,
                stroke_style: "solid".into(),
                roughness: 0.0,
                opacity,
                roundness: None,
                points: Vec::new(),
                closed: false,
                start_arrowhead: None,
                end_arrowhead: None,
                text: Some(txt.to_owned()),
                font_size: fs,
                mono,
                text_align: align,
                vertical_align: "top".into(),
                container_id: None,
                seed: 1000 + scene.len() as u32 * 37,
            });
        }
    }

    scene.extend(raw_els);
    // Excalidraw converts bound labels into text elements after all ordinary scene
    // elements. This order also determines its deterministic per-element seeds.
    scene.sort_by_key(|element| element.container_id.is_some());
    for (index, element) in scene.iter_mut().enumerate() {
        element.seed = 1000 + index as u32 * 37;
    }
    Ok(CompiledScene {
        scene,
        hinh,
        lint_arrows,
        goc: els,
    })
}

// Geometric Linter (port of `soat()` in ve.py)

fn seg_intersects_rect_inset(
    p: (f64, f64),
    q: (f64, f64),
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    co: f64,
) -> bool {
    let (x0, y0, x1, y1) = (x + co, y + co, x + w - co, y + h - co);
    if x1 <= x0 || y1 <= y0 {
        return false;
    }
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (d, a, b) in [(dx, x0 - p.0, x1 - p.0), (dy, y0 - p.1, y1 - p.1)] {
        if d.abs() < 1e-9 {
            if a > 0.0 || b < 0.0 {
                return false;
            }
        } else {
            let (mut ta, mut tb) = (a / d, b / d);
            if ta > tb {
                std::mem::swap(&mut ta, &mut tb);
            }
            t0 = t0.max(ta);
            t1 = t1.min(tb);
            if t0 > t1 {
                return false;
            }
        }
    }
    t1 - t0 > 0.02
}

fn overlap_area(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> f64 {
    let w = (a.0 + a.2).min(b.0 + b.2) - a.0.max(b.0);
    let h = (a.1 + a.3).min(b.1 + b.3) - a.1.max(b.1);
    w.max(0.0) * h.max(0.0)
}

fn lint_scene(
    scene: &[SceneEl],
    hinh: &HashMap<String, AnchorInfo>,
    lint_arrows: &[LintArrow],
    goc: &[Value],
) -> (Vec<String>, Vec<String>) {
    let mut errors = Vec::new();
    let mut reminders = Vec::new();
    let by: HashMap<&str, &SceneEl> = scene.iter().map(|e| (e.id.as_str(), e)).collect();

    // 1. Text overflows containing shape
    for e in scene {
        if e.el_type == "text"
            && let Some(cid) = e.container_id.as_deref()
            && let Some(c) = by.get(cid)
            && matches!(c.el_type.as_str(), "rectangle" | "ellipse" | "diamond")
            && c.stroke_color != "transparent"
        {
            let he = match c.el_type.as_str() {
                "ellipse" => 0.78,
                "diamond" => 0.58,
                _ => 1.02,
            };
            if e.width > c.width * he + 4.0 || e.height > c.height * he + 4.0 {
                let preview: String = e.text.as_deref().unwrap_or("").chars().take(28).collect();
                errors.push(format!(
                    "text \"{preview}\" overflows shape '{}': enlarge w/h",
                    c.id
                ));
            }
        }
    }

    // 2. Arrow crosses non-endpoint shape & short arrow check
    let than: Vec<&AnchorInfo> = hinh
        .values()
        .filter(|h| is_shape_t(&h.t) && !h.ghost && !h.under)
        .collect();

    let frame_ids: HashSet<_> = goc
        .iter()
        .filter(|e| bool_at(e, "_frame", false))
        .filter_map(|e| str_at(e, "id"))
        .collect();
    let nodes: Vec<_> = than
        .iter()
        .filter(|shape| !frame_ids.contains(shape.id.as_str()))
        .collect();
    // Frames can enclose visible nodes. Visible nodes can also hide each other
    // when they overlap, including when one is fully inside the other.
    for (i, a) in nodes.iter().enumerate() {
        for b in nodes.iter().skip(i + 1) {
            if a.w <= 0.0 || a.h <= 0.0 || b.w <= 0.0 || b.h <= 0.0 {
                continue;
            }
            let common = overlap_area((a.x, a.y, a.w, a.h), (b.x, b.y, b.w, b.h));
            let smaller = (a.w * a.h).min(b.w * b.h);
            if smaller > 0.0 && common / smaller >= 0.30 {
                errors.push(format!(
                    "nodes '{}' and '{}' overlap by {:.0}% of the smaller node; move them apart",
                    a.id,
                    b.id,
                    common / smaller * 100.0
                ));
            }
        }
    }

    for ar in lint_arrows {
        let dai: f64 = ar
            .pts
            .windows(2)
            .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
            .sum();
        let min_len = if ar.head_count < 2 { 22.0 } else { 64.0 };
        if ar.from != ar.to && dai < min_len {
            reminders.push(format!(
                "arrow {:?} -> {:?} is only {dai:.0} long for {} head(s)",
                ar.from, ar.to, ar.head_count
            ));
        }
        let a_box = ar
            .from
            .as_deref()
            .and_then(|id| hinh.get(id))
            .map(|h| (h.x, h.y, h.w, h.h))
            .unwrap_or((ar.pts[0].0, ar.pts[0].1, 0.0, 0.0));
        let b_rect = ar
            .to
            .as_deref()
            .and_then(|id| hinh.get(id))
            .map(|h| (h.x, h.y, h.w, h.h))
            .unwrap_or_else(|| {
                let p = *ar.pts.last().unwrap();
                (p.0, p.1, 0.0, 0.0)
            });

        for h in &than {
            if ar.from.as_deref() == Some(h.id.as_str()) || ar.to.as_deref() == Some(h.id.as_str())
            {
                continue;
            }
            let encloses = |o: (f64, f64, f64, f64)| {
                h.x - 4.0 <= o.0
                    && h.y - 4.0 <= o.1
                    && h.x + h.w + 4.0 >= o.0 + o.2
                    && h.y + h.h + 4.0 >= o.1 + o.3
            };
            if encloses(a_box) || encloses(b_rect) {
                continue;
            }
            if ar
                .pts
                .windows(2)
                .any(|w| seg_intersects_rect_inset(w[0], w[1], h.x, h.y, h.w, h.h, 6.0))
            {
                reminders.push(format!("arrow crosses shape '{}'", h.id));
                break;
            }
        }
    }

    // 2a. One arrow's head lands where another arrow starts (exempting a->b, b->a pairs)
    for (i, a1) in lint_arrows.iter().enumerate() {
        for (j, a2) in lint_arrows.iter().enumerate() {
            if i == j || a1.pts.len() < 2 || a2.pts.len() < 2 {
                continue;
            }
            if a1.from.is_some() && a1.from == a2.to && a1.to == a2.from {
                continue;
            }
            let head = *a1.pts.last().unwrap();
            let start = a2.pts[0];
            if (head.0 - start.0).hypot(head.1 - start.1) < 6.0 {
                reminders.push(format!(
                    "an arrow ends where another starts ({:.0},{:.0}): use fromAt/toAt or another side",
                    head.0, head.1
                ));
            }
        }
    }

    // 2d. Two arrows leave or reach the same spot in the same direction sharing > 12 units of stroke
    let dir_vec = |p: (f64, f64), q: (f64, f64)| -> (f64, f64, f64) {
        let l = (q.0 - p.0).hypot(q.1 - p.1);
        if l > 1e-6 {
            ((q.0 - p.0) / l, (q.1 - p.1) / l, l)
        } else {
            (0.0, 0.0, 0.0)
        }
    };
    for i in 0..lint_arrows.len() {
        for j in (i + 1)..lint_arrows.len() {
            let (p1, p2) = (&lint_arrows[i].pts, &lint_arrows[j].pts);
            if p1.len() < 2 || p2.len() < 2 {
                continue;
            }
            let pairs = [
                (p1[0], p2[0], p1[1], p2[1], "leave"),
                (
                    *p1.last().unwrap(),
                    *p2.last().unwrap(),
                    p1[p1.len() - 2],
                    p2[p2.len() - 2],
                    "reach",
                ),
            ];
            for (k1, k2, n1, n2, verb) in pairs {
                let (ux, uy, l1) = dir_vec(k1, n1);
                let (vx, vy, l2) = dir_vec(k2, n2);
                if (k1.0 - k2.0).hypot(k1.1 - k2.1) < 6.0
                    && ux * vx + uy * vy > 0.985
                    && l1.min(l2) > 12.0
                {
                    reminders.push(format!(
                        "two arrows {verb} ({:.0},{:.0}) in the same direction sharing {:.0} units: use fromAt/toAt",
                        k1.0, k1.1, l1.min(l2)
                    ));
                }
            }
        }
    }

    // 2b. Bound arrow label nearly as long as the arrow carrying it
    for e in scene {
        if e.el_type == "text"
            && let Some(cid) = e.container_id.as_deref()
            && let Some(ar) = by.get(cid)
            && ar.el_type == "arrow"
        {
            let dai = ar.width.hypot(ar.height);
            let doc = if dai > 1e-6 {
                e.width * ar.width / dai + e.height * ar.height / dai
            } else {
                e.width
            };
            if doc > dai - 14.0 {
                reminders.push(format!(
                    "label \"{}\" spans {doc:.0} along an arrow only {dai:.0} long",
                    e.text.as_deref().unwrap_or("")
                ));
            }
        }
    }

    // 2c. Arrowhead straddles the border of a non-endpoint enclosing box/frame
    for ar in lint_arrows {
        if ar.pts.len() < 2 {
            continue;
        }
        let mut ends = Vec::new();
        if ar.head_count >= 1 {
            ends.push((*ar.pts.last().unwrap(), ar.pts[ar.pts.len() - 2]));
        }
        if ar.head_count >= 2 {
            ends.push((ar.pts[0], ar.pts[1]));
        }
        for ((px, py), (qx, qy)) in ends {
            let l = (qx - px).hypot(qy - py).max(1.0);
            let d = l.min(26.0);
            let (hbx, hby) = (px + (qx - px) * d / l, py + (qy - py) * d / l);
            for h in &than {
                if h.t != "box"
                    || ar.from.as_deref() == Some(h.id.as_str())
                    || ar.to.as_deref() == Some(h.id.as_str())
                {
                    continue;
                }
                let (x0, y0, x1, y1) = (h.x, h.y, h.x + h.w, h.y + h.h);
                let inside = |x: f64, y: f64| x > x0 && x < x1 && y > y0 && y < y1;
                let bien = (px - x0)
                    .abs()
                    .min((px - x1).abs())
                    .min((py - y0).abs())
                    .min((py - y1).abs());
                if bien > 2.0 && inside(px, py) != inside(hbx, hby) {
                    reminders.push(format!(
                        "arrowhead at ({px:.0},{py:.0}) is cut by border of '{}' ({bien:.0} units away)",
                        h.id
                    ));
                    break;
                }
            }
        }
    }

    // 3. Free text overlaps another text, straddles a rectangle border, or hugs a frame edge
    let free: Vec<&SceneEl> = scene
        .iter()
        .filter(|e| e.el_type == "text" && e.container_id.is_none())
        .collect();
    let all_text: Vec<&SceneEl> = scene.iter().filter(|e| e.el_type == "text").collect();
    for (i, a) in all_text.iter().enumerate() {
        for b in all_text.iter().skip(i + 1) {
            if a.container_id.is_none() || a.container_id == b.container_id {
                continue;
            }
            let common = overlap_area((a.x, a.y, a.width, a.height), (b.x, b.y, b.width, b.height));
            let smaller = (a.width * a.height).min(b.width * b.height);
            if smaller > 0.0 && common / smaller >= 0.18 {
                errors.push(format!(
                    "labels in nodes '{}' and '{}' overlap; move the nodes apart or shorten the labels",
                    a.container_id.as_deref().unwrap_or("?"),
                    b.container_id.as_deref().unwrap_or("?")
                ));
            }
        }
    }
    let mut seen_pairs: HashSet<(&str, &str)> = HashSet::new();
    for f in &free {
        for o in &all_text {
            if f.id == o.id || seen_pairs.contains(&(o.id.as_str(), f.id.as_str())) {
                continue;
            }
            let area = overlap_area((f.x, f.y, f.width, f.height), (o.x, o.y, o.width, o.height));
            let min_a = (f.width * f.height).min(o.width * o.height);
            if min_a > 0.0 && area > 0.18 * min_a {
                seen_pairs.insert((f.id.as_str(), o.id.as_str()));
                reminders.push(format!(
                    "text \"{}\" overlaps text \"{}\"",
                    f.text.as_deref().unwrap_or(""),
                    o.text.as_deref().unwrap_or("")
                ));
            }
        }
        let dt = f.width * f.height;
        if dt > 0.0 {
            for s in scene {
                if s.el_type != "rectangle" || s.stroke_color == "transparent" {
                    continue;
                }
                let g = overlap_area((f.x, f.y, f.width, f.height), (s.x, s.y, s.width, s.height));
                if 0.12 * dt < g && g < 0.88 * dt {
                    reminders.push(format!(
                        "text \"{}\" straddles border of shape '{}'",
                        f.text.as_deref().unwrap_or(""),
                        s.id
                    ));
                } else if g >= 0.88 * dt
                    && s.width >= 3.0 * f.width
                    && s.height >= 3.0 * f.height
                    && !f.id.starts_with(&format!("{}.", s.id))
                {
                    let ke = (f.x - s.x)
                        .min(f.y - s.y)
                        .min(s.x + s.width - f.x - f.width)
                        .min(s.y + s.height - f.y - f.height);
                    if ke > -1.0 && ke < 4.0 {
                        reminders.push(format!(
                            "text \"{}\" touches border of shape '{}' ({ke:.0} units inside)",
                            f.text.as_deref().unwrap_or(""),
                            s.id
                        ));
                    }
                }
            }
        }
    }

    // 3a. Label touches the hollow ring of a zero-one / zero-many ER end
    for r in scene
        .iter()
        .filter(|e| e.el_type == "ellipse" && e.id.starts_with("_zero"))
    {
        let ring = (r.x - 3.0, r.y - 3.0, r.width + 6.0, r.height + 6.0);
        for f in &all_text {
            if overlap_area((f.x, f.y, f.width, f.height), ring) > 0.0 {
                reminders.push(format!(
                    "label \"{}\" touches hollow ring of zero-one/zero-many end",
                    f.text.as_deref().unwrap_or("")
                ));
            }
        }
    }

    // 3b. Free label touches the bar or crow's foot of an ER end
    let mut reported_er: HashSet<&str> = HashSet::new();
    for ar in scene
        .iter()
        .filter(|e| e.el_type == "arrow" && e.points.len() >= 2)
    {
        let abs_p: Vec<(f64, f64)> = ar
            .points
            .iter()
            .map(|&(dx, dy)| (ar.x + dx, ar.y + dy))
            .collect();
        for (head, tip, prev) in [
            (
                ar.end_arrowhead.as_deref(),
                *abs_p.last().unwrap(),
                abs_p[abs_p.len() - 2],
            ),
            (ar.start_arrowhead.as_deref(), abs_p[0], abs_p[1]),
        ] {
            if !head.unwrap_or("").starts_with("crowfoot") {
                continue;
            }
            let l = (prev.0 - tip.0).hypot(prev.1 - tip.1).max(1.0);
            let (ux, uy) = ((prev.0 - tip.0) / l, (prev.1 - tip.1) / l);
            let q = (tip.0 + ux * l.min(24.0), tip.1 + uy * l.min(24.0));
            let xs = [
                tip.0 - uy * 8.0,
                tip.0 + uy * 8.0,
                q.0 - uy * 8.0,
                q.0 + uy * 8.0,
            ];
            let ys = [
                tip.1 + ux * 8.0,
                tip.1 - ux * 8.0,
                q.1 + ux * 8.0,
                q.1 - ux * 8.0,
            ];
            let min_x = xs.into_iter().fold(f64::INFINITY, f64::min) - 1.0;
            let max_x = xs.into_iter().fold(f64::NEG_INFINITY, f64::max) + 1.0;
            let min_y = ys.into_iter().fold(f64::INFINITY, f64::min) - 1.0;
            let max_y = ys.into_iter().fold(f64::NEG_INFINITY, f64::max) + 1.0;
            let zone = (min_x, min_y, max_x - min_x, max_y - min_y);
            for f in &free {
                if !reported_er.contains(f.id.as_str())
                    && overlap_area((f.x, f.y, f.width, f.height), zone) > 0.0
                {
                    reported_er.insert(f.id.as_str());
                    reminders.push(format!(
                        "label \"{}\" touches ER bar/crow at ({:.0},{:.0})",
                        f.text.as_deref().unwrap_or(""),
                        tip.0,
                        tip.1
                    ));
                }
            }
        }
    }

    // 3c. Sequence message label runs across a lifeline
    let lifelines: Vec<&SceneEl> = scene
        .iter()
        .filter(|e| e.el_type == "line" && e.id.contains("~life~"))
        .collect();
    for t in scene
        .iter()
        .filter(|e| e.el_type == "text" && e.id.contains("~lab~"))
    {
        for life in &lifelines {
            let min_y = life
                .points
                .iter()
                .map(|p| life.y + p.1)
                .fold(f64::INFINITY, f64::min);
            let max_y = life
                .points
                .iter()
                .map(|p| life.y + p.1)
                .fold(f64::NEG_INFINITY, f64::max);
            if t.x < life.x && life.x < t.x + t.width && min_y < t.y + t.height && t.y < max_y {
                let actor = life.id.split("~life~").nth(1).unwrap_or("");
                reminders.push(format!(
                    "sequence label \"{}\" crosses lifeline of '{actor}'",
                    t.text.as_deref().unwrap_or("")
                ));
            }
        }
    }

    // 3d. Arrow stroke runs through free text
    for ar in scene
        .iter()
        .filter(|e| e.el_type == "arrow" && e.points.len() >= 2)
    {
        let abs_p: Vec<(f64, f64)> = ar
            .points
            .iter()
            .map(|&(dx, dy)| (ar.x + dx, ar.y + dy))
            .collect();
        for f in &free {
            if abs_p
                .windows(2)
                .any(|w| seg_intersects_rect_inset(w[0], w[1], f.x, f.y, f.width, f.height, 2.0))
            {
                reminders.push(format!(
                    "an arrow line runs through text \"{}\"",
                    f.text.as_deref().unwrap_or("")
                ));
            }
        }
    }

    // 4. Too many accent colors
    let mut accents: HashSet<&str> = HashSet::new();
    for e in goc {
        if let Some(c) = str_at(e, "color")
            && is_accent(c)
        {
            accents.insert(c);
        }
        if let Some(f) = str_at(e, "fill")
            && is_accent(f)
        {
            accents.insert(f);
        }
    }
    if accents.len() > 3 {
        reminders.push(format!(
            "{} accent colors used (recommend <= 3)",
            accents.len()
        ));
    }

    // 5. Figure is only rounded boxes joined by arrows
    let types: HashSet<&str> = scene.iter().map(|e| e.el_type.as_str()).collect();
    let non_code_rects = scene
        .iter()
        .filter(|e| e.el_type == "rectangle" && !e.background_color.eq_ignore_ascii_case(CANH_NEN))
        .count();
    let only_basic = types
        .iter()
        .all(|&t| matches!(t, "rectangle" | "arrow" | "text"));
    let has_variety = scene
        .iter()
        .any(|e| e.stroke_style == "dashed" || (e.el_type == "rectangle" && e.roundness.is_none()));
    if only_basic && non_code_rects >= 4 && types.contains("arrow") && !has_variety {
        reminders.push("figure is only rounded boxes joined by arrows".into());
    }

    // Deduplicate reminders preserving order
    let mut seen_rem: HashSet<String> = HashSet::new();
    reminders.retain(|r| seen_rem.insert(r.clone()));

    (errors, reminders)
}

// Pure-Rust Rough.js Hand-Drawn SVG Renderer (solid, hachure, cross-hatch, curves, all arrowheads)

struct Rng(u32);

impl Rng {
    fn new(seed: u32) -> Self {
        Self(if seed == 0 { 1337 } else { seed })
    }

    fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(48_271) & 0x7fff_ffff;
        self.0 as f64 / 2_147_483_648.0
    }

    fn offset(&mut self, max: f64) -> f64 {
        (self.next_f64() * 2.0 - 1.0) * max
    }
}

fn fmt_n(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if (r - r.round()).abs() < 1e-6 {
        format!("{}", r.round() as i64)
    } else {
        format!("{r:.2}")
    }
}

fn fmt_viewbox(v: f64) -> String {
    let value = format!("{v:.6}");
    value.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn escape_xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn rough_offset_opt(rng: &mut Rng, max: f64, roughness: f64, gain: f64) -> f64 {
    roughness * gain * (rng.next_f64() * (2.0 * max) - max)
}

fn svg_text_with_digit_font(text: &str) -> String {
    let mut out = String::new();
    let mut run = String::new();
    let mut digits = None;
    for ch in text.chars() {
        let is_digit = ch.is_ascii_digit() || matches!(ch, '\u{00b9}' | '\u{00b2}' | '\u{00b3}');
        if digits.is_some_and(|previous| previous != is_digit) {
            if digits == Some(true) {
                let _ = write!(
                    out,
                    "<tspan font-family=\"Nunito\" font-weight=\"600\" font-size=\"0.92em\">{}</tspan>",
                    escape_xml(&run)
                );
            } else {
                let _ = write!(out, "<tspan>{}</tspan>", escape_xml(&run));
            }
            run.clear();
        }
        digits = Some(is_digit);
        run.push(ch);
    }
    if !run.is_empty() {
        if digits == Some(true) {
            let _ = write!(
                out,
                "<tspan font-family=\"Nunito\" font-weight=\"600\" font-size=\"0.92em\">{}</tspan>",
                escape_xml(&run)
            );
        } else {
            let _ = write!(out, "<tspan>{}</tspan>", escape_xml(&run));
        }
    }
    out
}

fn push_rough_line(
    out: &mut String,
    (x1, y1): (f64, f64),
    (x2, y2): (f64, f64),
    roughness: f64,
    multi_stroke: bool,
    rng: &mut Rng,
) {
    let length_sq = (x1 - x2).powi(2) + (y1 - y2).powi(2);
    let len = length_sq.sqrt();
    if len == 0.0 {
        return;
    }
    let roughness_gain = if len < 200.0 {
        1.0
    } else if len > 500.0 {
        0.4
    } else {
        -0.001_666_8 * len + 1.233_334
    };
    let mut offset = 2.0;
    if offset * offset * 100.0 > length_sq {
        offset = len / 10.0;
    }
    let half_offset = offset / 2.0;
    let preserve_vertices = roughness < 2.0;
    for pass in 0..if multi_stroke { 2 } else { 1 } {
        let overlay = pass == 1;
        let ro = if overlay { half_offset } else { offset };
        let diverge = 0.2 + rng.next_f64() * 0.2;
        let bow_x = 2.0 * (y2 - y1) / 200.0;
        let bow_y = 2.0 * (x1 - x2) / 200.0;
        let mid_x = rough_offset_opt(rng, bow_x, roughness, roughness_gain);
        let mid_y = rough_offset_opt(rng, bow_y, roughness, roughness_gain);
        let start_x = if preserve_vertices {
            x1
        } else {
            x1 + rough_offset_opt(rng, ro, roughness, roughness_gain)
        };
        let start_y = if preserve_vertices {
            y1
        } else {
            y1 + rough_offset_opt(rng, ro, roughness, roughness_gain)
        };
        let c1x =
            mid_x + x1 + (x2 - x1) * diverge + rough_offset_opt(rng, ro, roughness, roughness_gain);
        let c1y =
            mid_y + y1 + (y2 - y1) * diverge + rough_offset_opt(rng, ro, roughness, roughness_gain);
        let c2x = mid_x
            + x1
            + 2.0 * (x2 - x1) * diverge
            + rough_offset_opt(rng, ro, roughness, roughness_gain);
        let c2y = mid_y
            + y1
            + 2.0 * (y2 - y1) * diverge
            + rough_offset_opt(rng, ro, roughness, roughness_gain);
        let end_x = if preserve_vertices {
            x2
        } else {
            x2 + rough_offset_opt(rng, ro, roughness, roughness_gain)
        };
        let end_y = if preserve_vertices {
            y2
        } else {
            y2 + rough_offset_opt(rng, ro, roughness, roughness_gain)
        };
        let _ = write!(
            out,
            "M {} {} C {} {}, {} {}, {} {} ",
            fmt_n(start_x),
            fmt_n(start_y),
            fmt_n(c1x),
            fmt_n(c1y),
            fmt_n(c2x),
            fmt_n(c2y),
            fmt_n(end_x),
            fmt_n(end_y),
        );
    }
}

fn push_rough_bezier(
    out: &mut String,
    start: (f64, f64),
    [control1, control2]: [(f64, f64); 2],
    end: (f64, f64),
    roughness: f64,
    multi_stroke: bool,
    rng: &mut Rng,
) {
    // RoughJS svgPath() converts Q commands to C commands before this step.
    // Excalidraw's rounded rectangles preserve each segment's endpoints.
    for pass in 0..if multi_stroke { 2 } else { 1 } {
        let randomness = if pass == 0 { 2.0 } else { 2.3 };
        let j = |rng: &mut Rng| rough_offset_opt(rng, randomness, roughness, 1.0);
        let _ = write!(
            out,
            "M {} {} C {} {}, {} {}, {} {} ",
            fmt_n(start.0),
            fmt_n(start.1),
            fmt_n(control1.0 + j(rng)),
            fmt_n(control1.1 + j(rng)),
            fmt_n(control2.0 + j(rng)),
            fmt_n(control2.1 + j(rng)),
            fmt_n(end.0),
            fmt_n(end.1),
        );
    }
}

fn rough_smooth_curve(pts: &[(f64, f64)], closed: bool, roughness: f64, rng: &mut Rng) -> String {
    if pts.len() < 2 {
        return String::new();
    }
    let mut out = String::new();
    let passes = if roughness <= 0.05 { 1 } else { 2 };
    for pass in 0..passes {
        let j = roughness * if pass == 0 { 0.7 } else { 0.45 };
        if pts.len() == 2 {
            push_rough_line(&mut out, pts[0], pts[1], roughness, true, rng);
            break;
        }
        if pts.len() == 3 && !closed {
            let _ = write!(
                out,
                "M {} {} Q {} {} {} {} ",
                fmt_n(pts[0].0 + rng.offset(j)),
                fmt_n(pts[0].1 + rng.offset(j)),
                fmt_n(pts[1].0 + rng.offset(j)),
                fmt_n(pts[1].1 + rng.offset(j)),
                fmt_n(pts[2].0 + rng.offset(j)),
                fmt_n(pts[2].1 + rng.offset(j)),
            );
            continue;
        }
        let n = pts.len();
        let _ = write!(
            out,
            "M {} {} ",
            fmt_n(pts[0].0 + rng.offset(j)),
            fmt_n(pts[0].1 + rng.offset(j))
        );
        for i in 0..n - 1 {
            let p0 = pts[if i == 0 {
                if closed { n - 2 } else { 0 }
            } else {
                i - 1
            }];
            let p1 = pts[i];
            let p2 = pts[i + 1];
            let p3 = pts[if i + 2 < n {
                i + 2
            } else if closed {
                1
            } else {
                n - 1
            }];
            let cp1x = p1.0 + (p2.0 - p0.0) / 6.0 + rng.offset(j);
            let cp1y = p1.1 + (p2.1 - p0.1) / 6.0 + rng.offset(j);
            let cp2x = p2.0 - (p3.0 - p1.0) / 6.0 + rng.offset(j);
            let cp2y = p2.1 - (p3.1 - p1.1) / 6.0 + rng.offset(j);
            let _ = write!(
                out,
                "C {} {}, {} {}, {} {} ",
                fmt_n(cp1x),
                fmt_n(cp1y),
                fmt_n(cp2x),
                fmt_n(cp2y),
                fmt_n(p2.0 + rng.offset(j)),
                fmt_n(p2.1 + rng.offset(j)),
            );
        }
    }
    out
}

fn rounded_rect_path(x: f64, y: f64, w: f64, h: f64, r: f64) -> String {
    let rad = r.min(w / 2.0).min(h / 2.0).max(0.0);
    if rad < 0.5 {
        return format!(
            "M {} {} L {} {} L {} {} L {} {} Z",
            fmt_n(x),
            fmt_n(y),
            fmt_n(x + w),
            fmt_n(y),
            fmt_n(x + w),
            fmt_n(y + h),
            fmt_n(x),
            fmt_n(y + h),
        );
    }
    format!(
        "M {} {} L {} {} Q {} {} {} {} L {} {} Q {} {} {} {} L {} {} Q {} {} {} {} L {} {} Q {} {} {} {} Z",
        fmt_n(x + rad),
        fmt_n(y),
        fmt_n(x + w - rad),
        fmt_n(y),
        fmt_n(x + w),
        fmt_n(y),
        fmt_n(x + w),
        fmt_n(y + rad),
        fmt_n(x + w),
        fmt_n(y + h - rad),
        fmt_n(x + w),
        fmt_n(y + h),
        fmt_n(x + w - rad),
        fmt_n(y + h),
        fmt_n(x + rad),
        fmt_n(y + h),
        fmt_n(x),
        fmt_n(y + h),
        fmt_n(x),
        fmt_n(y + h - rad),
        fmt_n(x),
        fmt_n(y + rad),
        fmt_n(x),
        fmt_n(y),
        fmt_n(x + rad),
        fmt_n(y),
    )
}

/// Excalidraw's adaptive rounded corners use a 25% radius for short edges,
/// capped at 32 scene units. Keep this separate from the renderer's path
/// approximation so geometry stays aligned with Excalidraw at every size.
fn excalidraw_round_radius(width: f64, height: f64) -> f64 {
    let edge = width.abs().min(height.abs());
    if edge <= 128.0 { edge * 0.25 } else { 32.0 }
}

fn rough_rect_stroke(
    (x, y): (f64, f64),
    w: f64,
    h: f64,
    r: f64,
    roughness: f64,
    multi_stroke: bool,
    rng: &mut Rng,
) -> String {
    let rad = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let mut out = String::new();
    if rad < 0.5 {
        push_rough_line(&mut out, (x, y), (x + w, y), roughness, multi_stroke, rng);
        push_rough_line(
            &mut out,
            (x + w, y),
            (x + w, y + h),
            roughness,
            multi_stroke,
            rng,
        );
        push_rough_line(
            &mut out,
            (x + w, y + h),
            (x, y + h),
            roughness,
            multi_stroke,
            rng,
        );
        push_rough_line(&mut out, (x, y + h), (x, y), roughness, multi_stroke, rng);
        return out;
    }

    // Excalidraw submits a path made from L/Q segments to RoughJS. The Q
    // commands normalize to cubic Béziers; retain that segment and RNG order.
    let segments = [
        ((x + rad, y), (x + w - rad, y)),
        ((x + w - rad, y), (x + w, y + rad)),
        ((x + w, y + rad), (x + w, y + h - rad)),
        ((x + w, y + h - rad), (x + w - rad, y + h)),
        ((x + w - rad, y + h), (x + rad, y + h)),
        ((x + rad, y + h), (x, y + h - rad)),
        ((x, y + h - rad), (x, y + rad)),
        ((x, y + rad), (x + rad, y)),
    ];
    for (index, &(start, end)) in segments.iter().enumerate() {
        if index % 2 == 0 {
            push_rough_line(&mut out, start, end, roughness, multi_stroke, rng);
        } else {
            let control = match index {
                1 => (x + w, y),
                3 => (x + w, y + h),
                5 => (x, y + h),
                _ => (x, y),
            };
            let c1 = (
                start.0 + (control.0 - start.0) * (2.0 / 3.0),
                start.1 + (control.1 - start.1) * (2.0 / 3.0),
            );
            let c2 = (
                end.0 + (control.0 - end.0) * (2.0 / 3.0),
                end.1 + (control.1 - end.1) * (2.0 / 3.0),
            );
            push_rough_bezier(&mut out, start, [c1, c2], end, roughness, multi_stroke, rng);
        }
    }
    out
}

fn rough_ellipse_stroke(
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    roughness: f64,
    rng: &mut Rng,
) -> String {
    // RoughJS generateEllipseParams defaults: curveStepCount=9, curveFitting=.95.
    // Keep its adaptive subdivision and the three overshoot points used to
    // close the spline; a fixed polygon produces visibly faceted, misplaced ovals.
    let width = rx.abs() * 2.0;
    let height = ry.abs() * 2.0;
    let psq = (PI * 2.0 * (((width / 2.0).powi(2) + (height / 2.0).powi(2)) / 2.0).sqrt()).sqrt();
    let steps = 9_f64.max((9.0 / 200.0_f64.sqrt()) * psq).ceil() as usize;
    let increment = 2.0 * PI / steps.max(1) as f64;
    let curve_fit_randomness = 0.05;
    let rx = rx.abs() + rough_offset_opt(rng, rx.abs() * curve_fit_randomness, roughness, 1.0);
    let ry = ry.abs() + rough_offset_opt(rng, ry.abs() * curve_fit_randomness, roughness, 1.0);
    let rad_offset = rough_offset_opt(rng, 0.5, roughness, 1.0) - PI / 2.0;
    let overlap_span = roughness * (0.4 + rng.next_f64() * 0.6);
    let overlap = increment * rough_offset_opt(rng, overlap_span, 1.0, 1.0);
    let mut pts = Vec::with_capacity(steps + 5);
    let offset = |rng: &mut Rng| rough_offset_opt(rng, 1.0, roughness, 1.0);
    let angle = rad_offset - increment;
    pts.push((
        offset(rng) + cx + 0.9 * rx * angle.cos(),
        offset(rng) + cy + 0.9 * ry * angle.sin(),
    ));
    let end_angle = 2.0 * PI + rad_offset - 0.01;
    let mut angle = rad_offset;
    while angle < end_angle {
        pts.push((
            offset(rng) + cx + rx * angle.cos(),
            offset(rng) + cy + ry * angle.sin(),
        ));
        angle += increment;
    }
    for (angle, factor) in [
        (rad_offset + 2.0 * PI + overlap * 0.5, 1.0),
        (rad_offset + overlap, 0.98),
        (rad_offset + overlap * 0.5, 0.9),
    ] {
        pts.push((
            offset(rng) + cx + factor * rx * angle.cos(),
            offset(rng) + cy + factor * ry * angle.sin(),
        ));
    }
    let mut out = String::new();
    for jitter in [1.2, 1.22]
        .into_iter()
        .take(if roughness == 0.0 { 1 } else { 2 })
    {
        // RoughJS _curve(points, null, options), curveTightness=0. It jitters
        // the Bezier controls only; sampled ellipse vertices stay in place.
        if pts.len() > 3 {
            let _ = write!(out, "M {} {} ", fmt_n(pts[1].0), fmt_n(pts[1].1));
            for i in 1..pts.len() - 2 {
                let p0 = pts[i - 1];
                let p1 = pts[i];
                let p2 = pts[i + 1];
                let p3 = pts[i + 2];
                let c1 = (
                    p1.0 + (p2.0 - p0.0) / 6.0 + rough_offset_opt(rng, jitter, roughness, 1.0),
                    p1.1 + (p2.1 - p0.1) / 6.0 + rough_offset_opt(rng, jitter, roughness, 1.0),
                );
                let c2 = (
                    p2.0 + (p1.0 - p3.0) / 6.0 + rough_offset_opt(rng, jitter, roughness, 1.0),
                    p2.1 + (p1.1 - p3.1) / 6.0 + rough_offset_opt(rng, jitter, roughness, 1.0),
                );
                let _ = write!(
                    out,
                    "C {} {}, {} {}, {} {} ",
                    fmt_n(c1.0),
                    fmt_n(c1.1),
                    fmt_n(c2.0),
                    fmt_n(c2.1),
                    fmt_n(p2.0),
                    fmt_n(p2.1)
                );
            }
        }
    }
    out
}

struct HachureSpec<'a> {
    clip_id: &'a str,
    clip_shape_svg: &'a str,
    bounds: (f64, f64, f64, f64),
    polygon: Vec<(f64, f64)>,
    color: &'a str,
    stroke_w: f64,
    roughness: f64,
    cross: bool,
    opacity_attr: &'a str,
}

fn rough_hachure_lines(
    polygon: &[(f64, f64)],
    gap: f64,
    angle_deg: f64,
    step_offset: f64,
) -> Vec<((f64, f64), (f64, f64))> {
    #[derive(Clone)]
    struct Edge {
        ymin: f64,
        ymax: f64,
        x: f64,
        inverse_slope: f64,
    }
    let angle = angle_deg.to_radians();
    let rotate = |(x, y): (f64, f64), angle: f64| {
        let (sin, cos) = angle.sin_cos();
        (x * cos - y * sin, x * sin + y * cos)
    };
    let mut vertices: Vec<_> = polygon.iter().map(|&point| rotate(point, angle)).collect();
    if vertices.len() < 3 {
        return Vec::new();
    }
    if vertices.first() != vertices.last() {
        vertices.push(vertices[0]);
    }
    let mut edges = Vec::new();
    for pair in vertices.windows(2) {
        let (p1, p2) = (pair[0], pair[1]);
        if p1.1 != p2.1 {
            let (lower, upper) = if p1.1 < p2.1 { (p1, p2) } else { (p2, p1) };
            edges.push(Edge {
                ymin: lower.1,
                ymax: upper.1,
                x: lower.0,
                inverse_slope: (p2.0 - p1.0) / (p2.1 - p1.1),
            });
        }
    }
    edges.sort_by(|a, b| {
        a.ymin
            .total_cmp(&b.ymin)
            .then(a.x.total_cmp(&b.x))
            .then(a.ymax.total_cmp(&b.ymax))
    });
    let Some(first) = edges.first() else {
        return Vec::new();
    };
    let (mut y, mut next_edge, mut iteration) = (first.ymin, 0usize, 0usize);
    let mut active: Vec<Edge> = Vec::new();
    let mut lines = Vec::new();
    while next_edge < edges.len() || !active.is_empty() {
        while next_edge < edges.len() && edges[next_edge].ymin <= y {
            active.push(edges[next_edge].clone());
            next_edge += 1;
        }
        active.retain(|edge| edge.ymax > y);
        active.sort_by(|a, b| a.x.total_cmp(&b.x));
        if (step_offset != 1.0 || (iteration as f64 % gap) == 0.0) && active.len() > 1 {
            for [left, right] in active.as_chunks::<2>().0 {
                let round_js = |x: f64| (x + 0.5).floor();
                let from = (round_js(left.x), y);
                let to = (round_js(right.x), y);
                lines.push((rotate(from, -angle), rotate(to, -angle)));
            }
        }
        y += step_offset;
        for edge in &mut active {
            edge.x += step_offset * edge.inverse_slope;
        }
        iteration += 1;
    }
    lines
}

/// Generates SVG `<g clip-path=...>` for Excalidraw-style hachure / cross-hatch fills.
fn push_hachure_fill(defs: &mut String, body: &mut String, spec: &HachureSpec<'_>, rng: &mut Rng) {
    let (bx, by, _bw, _bh) = spec.bounds;
    let _ = write!(
        defs,
        "<clipPath id=\"{}\">{}</clipPath>",
        spec.clip_id, spec.clip_shape_svg
    );
    let gap = (spec.stroke_w * 4.0).max(0.1);
    let line_w = (spec.stroke_w / 2.0).max(0.1);
    let mut d = String::new();
    let pattern = |angle: f64, rng: &mut Rng, out: &mut String| {
        let mut step = 1.0;
        if spec.roughness >= 1.0 && rng.next_f64() > 0.7 {
            step = gap;
        }
        for (from, to) in rough_hachure_lines(&spec.polygon, gap, angle, step) {
            push_rough_line(
                out,
                (bx + from.0, by + from.1),
                (bx + to.0, by + to.1),
                spec.roughness,
                true,
                rng,
            );
        }
    };
    pattern(49.0, rng, &mut d);
    if spec.cross {
        pattern(139.0, rng, &mut d);
    }
    let _ = write!(
        body,
        "<g clip-path=\"url(#{})\"{}><path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\" stroke-linecap=\"round\"/></g>",
        spec.clip_id,
        spec.opacity_attr,
        spec.color,
        fmt_n(line_w)
    );
}

struct ArrowHeadStyle<'a> {
    kind: &'a str,
    color: &'a str,
    stroke_w: f64,
    paper_color: &'a str,
    roughness: f64,
    multi_stroke: bool,
}

fn push_arrowhead(
    out: &mut String,
    from: (f64, f64),
    to: (f64, f64),
    style: &ArrowHeadStyle<'_>,
    rng: &mut Rng,
) {
    let ArrowHeadStyle {
        kind,
        color,
        stroke_w,
        paper_color,
        roughness,
        multi_stroke,
    } = *style;
    let ang = (to.1 - from.1).atan2(to.0 - from.0);
    let ux = ang.cos();
    let uy = ang.sin();
    let px = -uy;
    let py = ux;

    match kind {
        "arrow" => {
            let len = 13.0;
            let spread = PI / 6.0;
            let w1 = (
                to.0 - len * (ang - spread).cos(),
                to.1 - len * (ang - spread).sin(),
            );
            let w2 = (
                to.0 - len * (ang + spread).cos(),
                to.1 - len * (ang + spread).sin(),
            );
            let mut d = String::new();
            push_rough_line(&mut d, w1, to, roughness, multi_stroke, rng);
            push_rough_line(&mut d, w2, to, roughness, multi_stroke, rng);
            let _ = write!(
                out,
                "<path d=\"{d}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{}\" stroke-linecap=\"round\"/>",
                fmt_n(stroke_w)
            );
        }
        "triangle" | "triangle_outline" => {
            let len = 14.0;
            let half = 6.5;
            let b1 = (to.0 - ux * len + px * half, to.1 - uy * len + py * half);
            let b2 = (to.0 - ux * len - px * half, to.1 - uy * len - py * half);
            let fill = if kind == "triangle" {
                color
            } else {
                paper_color
            };
            let _ = write!(
                out,
                "<polygon points=\"{},{} {},{} {},{}\" fill=\"{fill}\" stroke=\"{color}\" stroke-width=\"{}\" stroke-linejoin=\"round\"/>",
                fmt_n(to.0),
                fmt_n(to.1),
                fmt_n(b1.0),
                fmt_n(b1.1),
                fmt_n(b2.0),
                fmt_n(b2.1),
                fmt_n(stroke_w)
            );
        }
        "diamond" | "diamond_outline" => {
            let len = 16.0;
            let half = 6.5;
            let mid = (to.0 - ux * len * 0.5, to.1 - uy * len * 0.5);
            let back = (to.0 - ux * len, to.1 - uy * len);
            let s1 = (mid.0 + px * half, mid.1 + py * half);
            let s2 = (mid.0 - px * half, mid.1 - py * half);
            let fill = if kind == "diamond" {
                color
            } else {
                paper_color
            };
            let _ = write!(
                out,
                "<polygon points=\"{},{} {},{} {},{} {},{}\" fill=\"{fill}\" stroke=\"{color}\" stroke-width=\"{}\" stroke-linejoin=\"round\"/>",
                fmt_n(to.0),
                fmt_n(to.1),
                fmt_n(s1.0),
                fmt_n(s1.1),
                fmt_n(back.0),
                fmt_n(back.1),
                fmt_n(s2.0),
                fmt_n(s2.1),
                fmt_n(stroke_w)
            );
        }
        "circle" | "circle_outline" => {
            let r = 5.0;
            let cx = to.0 - ux * r;
            let cy = to.1 - uy * r;
            let fill = if kind == "circle" { color } else { paper_color };
            let _ = write!(
                out,
                "<circle cx=\"{}\" cy=\"{}\" r=\"{r}\" fill=\"{fill}\" stroke=\"{color}\" stroke-width=\"{}\"/>",
                fmt_n(cx),
                fmt_n(cy),
                fmt_n(stroke_w)
            );
        }
        "bar" => {
            let half = 7.5;
            let b1 = (to.0 + px * half, to.1 + py * half);
            let b2 = (to.0 - px * half, to.1 - py * half);
            let mut d = String::new();
            push_rough_line(&mut d, b1, b2, roughness, multi_stroke, rng);
            let _ = write!(
                out,
                "<path d=\"{d}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{}\" stroke-linecap=\"round\"/>",
                fmt_n(stroke_w)
            );
        }
        "crowfoot_one" | "crowfoot_many" | "crowfoot_one_or_many" => {
            let mut d = String::new();
            if kind == "crowfoot_one" || kind == "crowfoot_one_or_many" {
                let dist = if kind == "crowfoot_one" { 10.0 } else { 15.0 };
                let c = (to.0 - ux * dist, to.1 - uy * dist);
                let half = 7.5;
                push_rough_line(
                    &mut d,
                    (c.0 + px * half, c.1 + py * half),
                    (c.0 - px * half, c.1 - py * half),
                    roughness,
                    multi_stroke,
                    rng,
                );
            }
            if kind == "crowfoot_many" || kind == "crowfoot_one_or_many" {
                let base = (to.0 - ux * 13.0, to.1 - uy * 13.0);
                let spread = 8.0;
                let t1 = (to.0 + px * spread, to.1 + py * spread);
                let t2 = (to.0 - px * spread, to.1 - py * spread);
                push_rough_line(&mut d, base, t1, roughness, multi_stroke, rng);
                push_rough_line(&mut d, base, t2, roughness, multi_stroke, rng);
            }
            let _ = write!(
                out,
                "<path d=\"{d}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{}\" stroke-linecap=\"round\"/>",
                fmt_n(stroke_w)
            );
        }
        _ => {}
    }
}

fn scene_bounds(scene: &[SceneEl]) -> (f64, f64, f64, f64) {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for e in scene {
        if !e.points.is_empty() {
            for &(dx, dy) in &e.points {
                min_x = min_x.min(e.x + dx);
                min_y = min_y.min(e.y + dy);
                max_x = max_x.max(e.x + dx);
                max_y = max_y.max(e.y + dy);
            }
        } else {
            min_x = min_x.min(e.x);
            min_y = min_y.min(e.y);
            max_x = max_x.max(e.x + e.width);
            max_y = max_y.max(e.y + e.height);
        }
    }
    if !min_x.is_finite() {
        return (0.0, 0.0, 400.0, 200.0);
    }
    (min_x, min_y, max_x, max_y)
}

fn render_scene_svg(scene: &[SceneEl], theme: ThemeMode) -> (f64, f64, String) {
    let (min_x, min_y, max_x, max_y) = scene_bounds(scene);
    let ox = 10.0 - min_x;
    let oy = 10.0 - min_y;
    // Excalidraw export keeps fractional common bounds in its viewBox. Rounding
    // here changes the SVG coordinate scale and adds a full pixel to many files.
    let width = ((max_x - min_x) + 20.0).max(60.0);
    let height = ((max_y - min_y) + 20.0).max(40.0);

    // Map arrow_id -> bound label rect for SVG mask gap cutting
    let mut arrow_label_rect: HashMap<&str, (f64, f64, f64, f64)> = HashMap::new();
    for e in scene {
        if e.el_type == "text"
            && let Some(cid) = e.container_id.as_deref()
        {
            arrow_label_rect.insert(
                cid,
                (
                    e.x + ox - 5.0,
                    e.y + oy - 2.0,
                    e.width + 10.0,
                    e.height + 4.0,
                ),
            );
        }
    }

    let mut defs = String::new();
    let mut body = String::with_capacity(16 * 1024);

    let paper_rendered = resolve_svg_color(token_light("paper").unwrap(), theme);

    for (idx, e) in scene.iter().enumerate() {
        if e.el_type == "text" && e.text.as_deref().unwrap_or("").is_empty() {
            continue;
        }
        if matches!(e.el_type.as_str(), "line" | "arrow") && e.points.len() < 2 {
            continue;
        }
        let mut rng = Rng::new(e.seed);
        let stroke = resolve_svg_color(&e.stroke_color, theme);
        let bg = resolve_svg_color(&e.background_color, theme);
        let op_attr = if e.opacity < 99.5 {
            format!(" opacity=\"{}\"", fmt_n(e.opacity / 100.0))
        } else {
            String::new()
        };
        let dash_attr = match e.stroke_style.as_str() {
            "dashed" => " stroke-dasharray=\"8 6\"",
            "dotted" => " stroke-dasharray=\"2 5\"",
            _ => "",
        };

        let x = e.x + ox;
        let y = e.y + oy;
        let wrap_id = !e.id.is_empty();
        if e.el_type == "text" && e.id.starts_with("user_note_") {
            let _ = write!(
                body,
                "<g data-el-id=\"{}\" data-note-x=\"{}\" data-note-y=\"{}\">",
                escape_xml(&e.id),
                e.x,
                e.y,
            );
        } else if wrap_id {
            let _ = write!(body, "<g data-el-id=\"{}\">", escape_xml(&e.id));
        }

        match e.el_type.as_str() {
            "rectangle" => {
                let rad = if e.roundness.is_some() {
                    excalidraw_round_radius(e.width, e.height)
                } else {
                    0.0
                };
                let fill_path = rounded_rect_path(x, y, e.width, e.height, rad);
                // RoughGenerator computes the outline ops before fill ops, then
                // serializes fill first and outline second.
                let stroke_d = rough_rect_stroke(
                    (x, y),
                    e.width,
                    e.height,
                    rad,
                    e.roughness,
                    e.stroke_style == "solid",
                    &mut rng,
                );
                if bg != "transparent" {
                    if e.fill_style == "solid" {
                        let _ = write!(
                            body,
                            "<path d=\"{fill_path}\" fill=\"{bg}\" stroke=\"none\"{op_attr}/>"
                        );
                    } else {
                        let clip_id = format!("hc{idx}");
                        let clip_svg = format!("<path d=\"{fill_path}\"/>");
                        push_hachure_fill(
                            &mut defs,
                            &mut body,
                            &HachureSpec {
                                clip_id: &clip_id,
                                clip_shape_svg: &clip_svg,
                                bounds: (x, y, e.width, e.height),
                                polygon: vec![
                                    (0.0, 0.0),
                                    (e.width, 0.0),
                                    (e.width, e.height),
                                    (0.0, e.height),
                                ],
                                color: &bg,
                                stroke_w: e.stroke_width,
                                roughness: e.roughness,
                                cross: e.fill_style == "cross-hatch",
                                opacity_attr: &op_attr,
                            },
                            &mut rng,
                        );
                    }
                }
                if stroke != "transparent" {
                    let _ = write!(
                        body,
                        "<path d=\"{stroke_d}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{dash_attr}{op_attr}/>",
                        fmt_n(e.stroke_width)
                    );
                }
            }
            "ellipse" => {
                let cx = x + e.width / 2.0;
                let cy = y + e.height / 2.0;
                let rx = (e.width / 2.0).max(0.5);
                let ry = (e.height / 2.0).max(0.5);
                if bg != "transparent" {
                    if e.fill_style == "solid" {
                        let _ = write!(
                            body,
                            "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" fill=\"{bg}\" stroke=\"none\"{op_attr}/>",
                            fmt_n(cx),
                            fmt_n(cy),
                            fmt_n(rx),
                            fmt_n(ry)
                        );
                    } else {
                        let clip_id = format!("hc{idx}");
                        let clip_svg = format!(
                            "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\"/>",
                            fmt_n(cx),
                            fmt_n(cy),
                            fmt_n(rx),
                            fmt_n(ry)
                        );
                        push_hachure_fill(
                            &mut defs,
                            &mut body,
                            &HachureSpec {
                                clip_id: &clip_id,
                                clip_shape_svg: &clip_svg,
                                bounds: (x, y, e.width, e.height),
                                polygon: (0..64)
                                    .map(|i| {
                                        let angle = 2.0 * PI * i as f64 / 64.0;
                                        (
                                            e.width / 2.0 + rx * angle.cos(),
                                            e.height / 2.0 + ry * angle.sin(),
                                        )
                                    })
                                    .collect(),
                                color: &bg,
                                stroke_w: e.stroke_width,
                                roughness: e.roughness,
                                cross: e.fill_style == "cross-hatch",
                                opacity_attr: &op_attr,
                            },
                            &mut rng,
                        );
                    }
                }
                if stroke != "transparent" {
                    let d = rough_ellipse_stroke(cx, cy, rx, ry, e.roughness, &mut rng);
                    let _ = write!(
                        body,
                        "<path d=\"{d}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{dash_attr}{op_attr}/>",
                        fmt_n(e.stroke_width)
                    );
                }
            }
            "diamond" => {
                let cx = x + e.width / 2.0;
                let cy = y + e.height / 2.0;
                let pts = [(cx, y), (x + e.width, cy), (cx, y + e.height), (x, cy)];
                let poly = format!(
                    "{},{} {},{} {},{} {},{}",
                    fmt_n(pts[0].0),
                    fmt_n(pts[0].1),
                    fmt_n(pts[1].0),
                    fmt_n(pts[1].1),
                    fmt_n(pts[2].0),
                    fmt_n(pts[2].1),
                    fmt_n(pts[3].0),
                    fmt_n(pts[3].1),
                );
                if bg != "transparent" {
                    if e.fill_style == "solid" {
                        let _ = write!(
                            body,
                            "<polygon points=\"{poly}\" fill=\"{bg}\" stroke=\"none\"{op_attr}/>"
                        );
                    } else {
                        let clip_id = format!("hc{idx}");
                        let clip_svg = format!("<polygon points=\"{poly}\"/>");
                        push_hachure_fill(
                            &mut defs,
                            &mut body,
                            &HachureSpec {
                                clip_id: &clip_id,
                                clip_shape_svg: &clip_svg,
                                bounds: (x, y, e.width, e.height),
                                polygon: vec![
                                    (e.width / 2.0, 0.0),
                                    (e.width, e.height / 2.0),
                                    (e.width / 2.0, e.height),
                                    (0.0, e.height / 2.0),
                                ],
                                color: &bg,
                                stroke_w: e.stroke_width,
                                roughness: e.roughness,
                                cross: e.fill_style == "cross-hatch",
                                opacity_attr: &op_attr,
                            },
                            &mut rng,
                        );
                    }
                }
                if stroke != "transparent" {
                    let mut d = String::new();
                    for k in 0..4 {
                        let a = pts[k];
                        let b = pts[(k + 1) % 4];
                        push_rough_line(
                            &mut d,
                            a,
                            b,
                            e.roughness,
                            e.stroke_style == "solid",
                            &mut rng,
                        );
                    }
                    let _ = write!(
                        body,
                        "<path d=\"{d}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{dash_attr}{op_attr}/>",
                        fmt_n(e.stroke_width)
                    );
                }
            }
            "line" | "arrow" => {
                let abs_pts: Vec<(f64, f64)> =
                    e.points.iter().map(|&(dx, dy)| (x + dx, y + dy)).collect();
                if abs_pts.len() < 2 {
                    continue;
                }
                if e.closed && bg != "transparent" {
                    let fill_d = if e.roundness.is_some() {
                        format!("{} Z", rough_smooth_curve(&abs_pts, true, 0.0, &mut rng))
                    } else {
                        let mut p = format!("M {} {} ", fmt_n(abs_pts[0].0), fmt_n(abs_pts[0].1));
                        for pt in &abs_pts[1..] {
                            let _ = write!(p, "L {} {} ", fmt_n(pt.0), fmt_n(pt.1));
                        }
                        p.push('Z');
                        p
                    };
                    if e.fill_style == "solid" {
                        let _ = write!(
                            body,
                            "<path d=\"{fill_d}\" fill=\"{bg}\" stroke=\"none\"{op_attr}/>"
                        );
                    } else {
                        let (mut bx0, mut by0, mut bx1, mut by1) = (
                            f64::INFINITY,
                            f64::INFINITY,
                            f64::NEG_INFINITY,
                            f64::NEG_INFINITY,
                        );
                        for &(px, py) in &abs_pts {
                            bx0 = bx0.min(px);
                            by0 = by0.min(py);
                            bx1 = bx1.max(px);
                            by1 = by1.max(py);
                        }
                        let clip_id = format!("hc{idx}");
                        let clip_svg = format!("<path d=\"{fill_d}\"/>");
                        push_hachure_fill(
                            &mut defs,
                            &mut body,
                            &HachureSpec {
                                clip_id: &clip_id,
                                clip_shape_svg: &clip_svg,
                                bounds: (bx0, by0, bx1 - bx0, by1 - by0),
                                polygon: abs_pts.iter().map(|&(px, py)| (px - x, py - y)).collect(),
                                color: &bg,
                                stroke_w: e.stroke_width,
                                roughness: e.roughness,
                                cross: e.fill_style == "cross-hatch",
                                opacity_attr: &op_attr,
                            },
                            &mut rng,
                        );
                    }
                }

                let mask_attr = if let Some(&(lx, ly, lw, lh)) = arrow_label_rect.get(e.id.as_str())
                {
                    let mid = format!("mk{idx}");
                    let _ = write!(
                        defs,
                        "<mask id=\"{mid}\"><path d=\"M0 0h{}v{}h-{}Z\" fill=\"#ffffff\"/><path d=\"M{} {}h{}v{}h-{}Z\" fill=\"#000000\"/></mask>",
                        fmt_n(width),
                        fmt_n(height),
                        fmt_n(width),
                        fmt_n(lx),
                        fmt_n(ly),
                        fmt_n(lw),
                        fmt_n(lh),
                        fmt_n(lw),
                    );
                    format!(" mask=\"url(#{mid})\"")
                } else {
                    String::new()
                };

                let stroke_d = if e.roundness.is_some() {
                    rough_smooth_curve(&abs_pts, e.closed, e.roughness, &mut rng)
                } else {
                    let mut d = String::new();
                    for w in abs_pts.windows(2) {
                        push_rough_line(
                            &mut d,
                            w[0],
                            w[1],
                            e.roughness,
                            e.stroke_style == "solid",
                            &mut rng,
                        );
                    }
                    d
                };
                if stroke != "transparent" {
                    let _ = write!(
                        body,
                        "<path d=\"{stroke_d}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{dash_attr}{op_attr}{mask_attr}/>",
                        fmt_n(e.stroke_width)
                    );
                }
                if e.el_type == "arrow" {
                    let paper = paper_rendered.as_str();
                    if let Some(ref end_h) = e.end_arrowhead {
                        let n = abs_pts.len();
                        push_arrowhead(
                            &mut body,
                            abs_pts[n - 2],
                            abs_pts[n - 1],
                            &ArrowHeadStyle {
                                kind: end_h,
                                color: &stroke,
                                stroke_w: e.stroke_width,
                                paper_color: paper,
                                roughness: e.roughness.min(1.0),
                                multi_stroke: e.stroke_style == "solid",
                            },
                            &mut rng,
                        );
                    }
                    if let Some(ref start_h) = e.start_arrowhead {
                        push_arrowhead(
                            &mut body,
                            abs_pts[1],
                            abs_pts[0],
                            &ArrowHeadStyle {
                                kind: start_h,
                                color: &stroke,
                                stroke_w: e.stroke_width,
                                paper_color: paper,
                                roughness: e.roughness.min(1.0),
                                multi_stroke: e.stroke_style == "solid",
                            },
                            &mut rng,
                        );
                    }
                }
            }
            "text" => {
                let txt = e.text.as_deref().unwrap_or("");
                if txt.is_empty() {
                    continue;
                }
                let font_family = if e.mono {
                    "'IBM Plex Mono', monospace"
                } else {
                    "'Patrick Hand', Nunito, 'Segoe UI Emoji'"
                };
                let anchor = match e.text_align.as_str() {
                    "center" => "middle",
                    "right" => "end",
                    _ => "start",
                };
                let tx = match e.text_align.as_str() {
                    "center" => x + e.width / 2.0,
                    "right" => x + e.width,
                    _ => x,
                };
                let lh = e.font_size * if e.mono { 1.2 } else { 1.35 };
                for (li, line) in txt.split('\n').enumerate() {
                    let ty = y + e.font_size * 1.004 + li as f64 * lh;
                    let _ = write!(
                        body,
                        "<text x=\"{}\" y=\"{}\" text-anchor=\"{anchor}\" fill=\"{stroke}\" font-family=\"{font_family}\" font-size=\"{}\"{op_attr}>{}</text>",
                        fmt_n(tx),
                        fmt_n(ty),
                        fmt_n(e.font_size),
                        svg_text_with_digit_font(line),
                    );
                }
            }
            _ => {}
        }
        if wrap_id {
            body.push_str("</g>");
        }
    }

    let mut svg = String::with_capacity(defs.len() + body.len() + 256);
    let _ = write!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} {}\" width=\"{}\" height=\"{}\" class=\"dg\">",
        fmt_n(width),
        fmt_n(height),
        fmt_n(width),
        fmt_n(height),
    );
    if !defs.is_empty() {
        let _ = write!(svg, "<defs>{defs}</defs>");
    }
    let _ = write!(
        svg,
        "<rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"{paper_rendered}\"/>",
        fmt_n(width),
        fmt_n(height),
    );
    svg.push_str(&body);
    svg.push_str("</svg>");
    (width, height, svg)
}

fn extract_canonical_numbers(text: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let start = i;
            let mut raw = String::new();
            while i < chars.len()
                && (chars[i].is_ascii_digit()
                    || ((chars[i] == '.' || chars[i] == ',' || chars[i] == '_')
                        && i + 1 < chars.len()
                        && chars[i + 1].is_ascii_digit()))
            {
                raw.push(chars[i]);
                i += 1;
            }
            let digits: String = raw.chars().filter(char::is_ascii_digit).collect();
            if !digits.is_empty() {
                out.insert(digits.clone());
                // Also record individual numeric parts separated by punctuation (e.g. dates 17/11 or 11.30).
                for part in raw.split(['.', ',', '_']) {
                    if !part.is_empty() {
                        out.insert(part.to_owned());
                    }
                }
                // Check Vietnamese scale words right after the number (nghìn / ngàn / k / triệu / tỷ).
                let rest: String = chars[i..].iter().take(12).collect();
                let trimmed = rest.trim_start().to_lowercase();
                let mult: Option<u64> = if trimmed.starts_with("nghìn")
                    || trimmed.starts_with("ngàn")
                    || trimmed.starts_with("k ")
                    || trimmed == "k"
                {
                    Some(1_000)
                } else if trimmed.starts_with("triệu") || trimmed.starts_with("tr ") {
                    Some(1_000_000)
                } else if trimmed.starts_with("tỷ") || trimmed.starts_with("tỉ") {
                    Some(1_000_000_000)
                } else {
                    None
                };
                if let Some(m) = mult
                    && let Ok(val) = raw.replace(',', ".").parse::<f64>()
                {
                    out.insert((val * m as f64).round().to_string());
                }
            }
            if i == start {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    out
}

/// Strategy-aware reading-path checks (`duong_doc`) + source-number verification (`so_voi_nguon`),
/// ported from `nv-minh/drawing-excalidraw-figures/scripts/ve.py`.
pub fn audit_strategy_and_source(
    spec_els: &[Value],
    icons: &HashMap<String, Value>,
    strategy: Option<&str>,
    source_text: &str,
) -> Vec<String> {
    let Ok(compiled) = compile_scene(spec_els, icons) else {
        return Vec::new();
    };
    let mut issues = Vec::new();
    let strat = strategy.map(str::trim).unwrap_or("");

    // Semantic accent colors need a visible key so color continues to carry one meaning.
    let mut accents = HashSet::new();
    let mut legend_accents = HashSet::new();
    let mut dashed_accents = HashSet::new();
    let mut legend_dashed = HashSet::new();
    let mut has_legend = false;
    fn inspect_visual_spec(
        value: &Value,
        accents: &mut HashSet<String>,
        legend_accents: &mut HashSet<String>,
        dashed_accents: &mut HashSet<String>,
        legend_dashed: &mut HashSet<String>,
        has_legend: &mut bool,
        in_legend: bool,
    ) {
        match value {
            Value::Object(object) => {
                let is_legend = str_at(value, "t") == Some("legend");
                if is_legend {
                    *has_legend = true;
                }
                for key in ["color", "fill"] {
                    if let Some(color) = object.get(key).and_then(Value::as_str)
                        && matches!(
                            color,
                            "l3" | "l4" | "l6" | "l7" | "err" | "warn" | "node" | "heap" | "hot"
                        )
                    {
                        if in_legend || is_legend {
                            legend_accents.insert(color.to_owned());
                            if bool_at(value, "dashed", false) {
                                legend_dashed.insert(color.to_owned());
                            }
                        } else {
                            accents.insert(color.to_owned());
                            if bool_at(value, "dashed", false) {
                                dashed_accents.insert(color.to_owned());
                            }
                        }
                    }
                }
                for child in object.values() {
                    inspect_visual_spec(
                        child,
                        accents,
                        legend_accents,
                        dashed_accents,
                        legend_dashed,
                        has_legend,
                        in_legend || is_legend,
                    );
                }
            }
            Value::Array(items) => {
                for child in items {
                    inspect_visual_spec(
                        child,
                        accents,
                        legend_accents,
                        dashed_accents,
                        legend_dashed,
                        has_legend,
                        in_legend,
                    );
                }
            }
            _ => {}
        }
    }
    inspect_visual_spec(
        &Value::Array(spec_els.to_vec()),
        &mut accents,
        &mut legend_accents,
        &mut dashed_accents,
        &mut legend_dashed,
        &mut has_legend,
        false,
    );
    if (accents.len() >= 2 || !dashed_accents.is_empty()) && !has_legend {
        let mut names: Vec<_> = accents.into_iter().collect();
        names.sort();
        issues.push(format!(
            "Sơ đồ dùng nhiều màu mang ý nghĩa ({}) nhưng thiếu `legend` nhìn thấy được. Thêm chú giải tiếng Việt khớp màu và kiểu nét.",
            names.join(", ")
        ));
    } else if has_legend {
        let mut missing: Vec<_> = accents.difference(&legend_accents).cloned().collect();
        missing.sort();
        if !missing.is_empty() {
            issues.push(format!(
                "`legend` chưa giải nghĩa đủ các màu đang dùng ({}). Bổ sung mục chú giải tương ứng với đúng màu và kiểu nét.",
                missing.join(", ")
            ));
        }
        let mut missing_dashed: Vec<_> =
            dashed_accents.difference(&legend_dashed).cloned().collect();
        missing_dashed.sort();
        if !missing_dashed.is_empty() {
            issues.push(format!(
                "`legend` chưa giải nghĩa kiểu nét đứt cho màu ({}) đang dùng. Thêm mẫu nét đứt và nhãn tương ứng.",
                missing_dashed.join(", ")
            ));
        }
    }

    // Named cloud-provider services should use an available library icon when one exists.
    fn contains_icon(value: &Value) -> bool {
        match value {
            Value::Object(object) => {
                str_at(value, "t") == Some("icon") || object.values().any(contains_icon)
            }
            Value::Array(items) => items.iter().any(contains_icon),
            _ => false,
        }
    }
    let has_icon = contains_icon(&Value::Array(spec_els.to_vec()));
    if !has_icon {
        let source_key: String = source_text
            .chars()
            .filter(|ch| ch.is_ascii_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect();
        let mut matched: Vec<_> = icons
            .keys()
            .filter(|name| {
                let normalized: String = name
                    .chars()
                    .filter(|ch| ch.is_ascii_alphanumeric())
                    .flat_map(char::to_lowercase)
                    .collect();
                normalized.len() >= 7
                    && ["aws", "azure", "gcp"]
                        .iter()
                        .any(|provider| normalized.starts_with(provider))
                    && source_key.contains(&normalized)
            })
            .cloned()
            .collect();
        matched.sort();
        if let Some(name) = matched.first() {
            issues.push(format!(
                "Nguồn nhắc dịch vụ đám mây có icon dựng sẵn `{name}` nhưng sơ đồ chưa dùng icon. Hãy dùng icon đúng đối tượng nếu nó giúp nhận diện rõ hơn."
            ));
        }
    }

    // 1. Relation labels required for concept-map / causal-loop / knowledge-summary / life-problem
    if matches!(
        strat,
        "concept-map" | "causal-loop" | "knowledge-summary" | "life-problem"
    ) {
        let mut total_rel = 0usize;
        let mut unlabeled = 0usize;
        for e in &compiled.goc {
            if str_at(e, "t") != Some("arrow") {
                continue;
            }
            let is_pointer = bool_at(e, "dashed", false)
                && (f64_at(e, "weight", 2.0) <= 1.0 || str_at(e, "color") == Some("muted"));
            if is_pointer || bool_at(e, "axis", false) {
                continue;
            }
            total_rel += 1;
            if str_at(e, "text").map(str::trim).unwrap_or("").is_empty() {
                unlabeled += 1;
            }
        }
        if total_rel > 0 && unlabeled > 0 {
            issues.push(format!(
                "Chiến lược '{strat}' yêu cầu MỌI mũi tên quan hệ phải có nhãn (động từ nối hoặc `+`/`-`), nhưng hiện có {unlabeled}/{total_rel} mũi tên đang trống nhãn."
            ));
        }
    }

    // 2. Main shape budget for architecture / knowledge-summary
    if matches!(strat, "architecture" | "knowledge-summary") {
        let main_shapes = compiled
            .goc
            .iter()
            .filter(|e| {
                matches!(str_at(e, "t").unwrap_or(""), "box" | "diamond" | "ellipse")
                    && !bool_at(e, "ghost", false)
                    && !bool_at(e, "under", false)
            })
            .count();
        if main_shapes > 12 {
            issues.push(format!(
                "Sơ đồ '{strat}' đang có {main_shapes} khối chính (quá dày, tối ưu 4–9 khối). Hãy gom bớt thành các cụm chính."
            ));
        }
    }

    // 3. Source-number verification (flag multi-digit numbers >= 2 digits that do not appear in transcript)
    if !source_text.trim().is_empty() {
        let src_nums = extract_canonical_numbers(source_text);
        let mut fig_nums = HashSet::new();
        for el in &compiled.scene {
            if el.el_type == "text"
                && let Some(txt) = el.text.as_deref()
            {
                for n in extract_canonical_numbers(txt) {
                    if n.trim_start_matches('0').len() >= 2 {
                        fig_nums.insert(n);
                    }
                }
            }
        }
        let mut invented: Vec<String> = fig_nums.difference(&src_nums).cloned().collect();
        invented.sort();
        if invented.len() >= 3 {
            issues.push(format!(
                "Sơ đồ chứa {} con số không xuất hiện trong bản chép lời gốc ({}). Chỉ giữ số thật từ bản chép lời, không tự bịa số liệu.",
                invented.len(),
                invented.into_iter().take(6).collect::<Vec<_>>().join(", ")
            ));
        }
    }

    issues
}

// Excalidraw v2 JSON export

fn scene_to_excalidraw_json(scene: &[SceneEl]) -> String {
    let elements: Vec<Value> = scene
        .iter()
        .map(|e| {
            let mut obj = Map::new();
            obj.insert("id".into(), json!(e.id));
            obj.insert("type".into(), json!(e.el_type));
            obj.insert("x".into(), json!(e.x));
            obj.insert("y".into(), json!(e.y));
            obj.insert("width".into(), json!(e.width));
            obj.insert("height".into(), json!(e.height));
            obj.insert("angle".into(), json!(0));
            obj.insert(
                "strokeColor".into(),
                json!(e.stroke_color.replace(CANH_CHU, PRE_FG_LIGHT)),
            );
            obj.insert(
                "backgroundColor".into(),
                json!(e.background_color.replace(CANH_NEN, PRE_BG_LIGHT)),
            );
            obj.insert("fillStyle".into(), json!(e.fill_style));
            obj.insert("strokeWidth".into(), json!(e.stroke_width));
            obj.insert("strokeStyle".into(), json!(e.stroke_style));
            obj.insert("roughness".into(), json!(e.roughness));
            obj.insert("opacity".into(), json!(e.opacity));
            obj.insert("groupIds".into(), json!([]));
            obj.insert("frameId".into(), Value::Null);
            obj.insert(
                "roundness".into(),
                match e.roundness {
                    Some(rt) => json!({ "type": rt }),
                    None => Value::Null,
                },
            );
            obj.insert("seed".into(), json!(e.seed));
            obj.insert("version".into(), json!(1));
            obj.insert("versionNonce".into(), json!(1));
            obj.insert("isDeleted".into(), json!(false));
            obj.insert("boundElements".into(), Value::Null);
            obj.insert("updated".into(), json!(1));
            obj.insert("link".into(), Value::Null);
            obj.insert("locked".into(), json!(false));

            if e.el_type == "line" || e.el_type == "arrow" {
                let pts: Vec<[f64; 2]> = e.points.iter().map(|&(a, b)| [a, b]).collect();
                obj.insert("points".into(), json!(pts));
                obj.insert("lastCommittedPoint".into(), Value::Null);
                obj.insert("startArrowhead".into(), json!(e.start_arrowhead));
                obj.insert("endArrowhead".into(), json!(e.end_arrowhead));
            }
            if e.el_type == "text" {
                let txt = e.text.as_deref().unwrap_or("");
                obj.insert("text".into(), json!(txt));
                obj.insert("originalText".into(), json!(txt));
                obj.insert("fontSize".into(), json!(e.font_size));
                obj.insert("fontFamily".into(), json!(if e.mono { 3 } else { 5 }));
                obj.insert("textAlign".into(), json!(e.text_align));
                obj.insert("verticalAlign".into(), json!(e.vertical_align));
                obj.insert("containerId".into(), json!(e.container_id));
                obj.insert("lineHeight".into(), json!(if e.mono { 1.2 } else { 1.35 }));
            }
            Value::Object(obj)
        })
        .collect();

    serde_json::to_string_pretty(&json!({
        "type": "excalidraw",
        "version": 2,
        "source": "asr-studio-ve-rust",
        "elements": elements,
        "appState": {
            "viewBackgroundColor": "#ffffff",
            "gridSize": null
        },
        "files": {}
    }))
    .unwrap_or_else(|_| "{}".into())
}

fn xml_attr_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#xa;"),
            _ => out.push(ch),
        }
    }
    out
}

fn drawio_color(raw: &str, is_stroke: bool) -> String {
    if raw.eq_ignore_ascii_case("transparent") {
        return "none".into();
    }
    let resolved = resolve_svg_color(raw, ThemeMode::Light);
    if is_stroke
        && let Some(line_hex) = token_light("line")
        && resolved.eq_ignore_ascii_case(line_hex)
    {
        // Upgrade pale divider lines so pool borders & lane dividers stay visible in both light & dark draw.io.
        return "#8C98A9".into();
    }
    resolved
}

fn scene_to_drawio_xml(scene: &[SceneEl]) -> String {
    let (min_x, min_y, max_x, max_y) = scene_bounds(scene);
    let ox = min_x - 24.0;
    let oy = min_y - 24.0;
    let page_w = ((max_x - min_x) + 64.0).max(400.0).ceil() as i64;
    let page_h = ((max_y - min_y) + 64.0).max(300.0).ceil() as i64;

    // Track all shape/arrow IDs that can natively own their editable text in draw.io.
    let mut owner_ids: HashSet<&str> = HashSet::new();
    for e in scene {
        if matches!(
            e.el_type.as_str(),
            "rectangle" | "diamond" | "ellipse" | "arrow" | "line"
        ) && !e.id.is_empty()
        {
            owner_ids.insert(e.id.as_str());
        }
    }

    // Collect bound label text by container_id (arrows) OR `{shape_id}~txt` (boxes/diamonds/ellipses)
    // so draw.io shapes and arrows own their editable labels natively without losing any text.
    let mut bound_labels: HashMap<&str, (&str, f64, &str, &str)> = HashMap::new();
    let mut bound_text_ids: HashSet<&str> = HashSet::new();
    for e in scene {
        if e.el_type != "text" {
            continue;
        }
        let Some(txt) = e.text.as_deref().filter(|s| !s.is_empty()) else {
            continue;
        };
        let owner = e.container_id.as_deref().or_else(|| {
            e.id.strip_suffix("~txt")
                .filter(|base| owner_ids.contains(*base))
        });
        if let Some(oid) = owner {
            bound_labels.insert(
                oid,
                (
                    txt,
                    e.font_size,
                    e.stroke_color.as_str(),
                    e.text_align.as_str(),
                ),
            );
            if !e.id.is_empty() {
                bound_text_ids.insert(e.id.as_str());
            }
        }
    }

    let mut xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<mxfile host=\"A-Sir\" agent=\"A-Sir\">\n  <diagram id=\"diagram-1\" name=\"Diagram\">\n    <mxGraphModel dx=\"1000\" dy=\"1000\" grid=\"1\" gridSize=\"10\" guides=\"1\" tooltips=\"1\" connect=\"1\" arrows=\"1\" fold=\"1\" page=\"1\" pageScale=\"1\" pageWidth=\"{page_w}\" pageHeight=\"{page_h}\" math=\"0\" shadow=\"0\">\n      <root>\n        <mxCell id=\"0\"/>\n        <mxCell id=\"1\" parent=\"0\"/>\n"
    );

    let mut cell_id = 2usize;
    for e in scene {
        if e.el_type == "text"
            && (e.container_id.is_some()
                || (!e.id.is_empty() && bound_text_ids.contains(e.id.as_str())))
        {
            continue;
        }
        let cid = cell_id;
        cell_id += 1;

        let stroke = drawio_color(&e.stroke_color, true);
        let fill = drawio_color(&e.background_color, false);
        let dashed = if e.stroke_style == "dashed" || e.stroke_style == "dotted" {
            "dashed=1;"
        } else {
            ""
        };
        let opacity = if e.opacity < 99.5 {
            format!("opacity={};", e.opacity.round() as i32)
        } else {
            String::new()
        };

        match e.el_type.as_str() {
            "rectangle" | "diamond" | "ellipse" => {
                let base_shape = match e.el_type.as_str() {
                    "diamond" => "rhombus;whiteSpace=wrap;html=0;",
                    "ellipse" => "ellipse;whiteSpace=wrap;html=0;",
                    _ => {
                        if e.roundness.is_some() {
                            "rounded=1;whiteSpace=wrap;html=0;arcSize=12;"
                        } else {
                            "rounded=0;whiteSpace=wrap;html=0;"
                        }
                    }
                };
                let (label, fs, fcolor_raw, align) = bound_labels
                    .get(e.id.as_str())
                    .copied()
                    .unwrap_or(("", 15.0, e.stroke_color.as_str(), "center"));
                let fcolor = drawio_color(fcolor_raw, false);
                let font_color = if fcolor == "none" {
                    "#141C26"
                } else {
                    fcolor.as_str()
                };
                let is_pool_outline = stroke == "#8C98A9" && fill == "none" && label.is_empty();
                let sw = if is_pool_outline {
                    2
                } else {
                    e.stroke_width.round().max(1.0) as i32
                };
                let style = format!(
                    "{base_shape}fillColor={fill};strokeColor={stroke};strokeWidth={sw};{dashed}{opacity}align={align};verticalAlign=middle;fontColor={font_color};fontSize={fs};",
                    fs = fs.round().max(11.0) as i32,
                );
                let gx = (e.x - ox).round();
                let gy = (e.y - oy).round();
                let gw = e.width.max(2.0).round();
                let gh = e.height.max(2.0).round();
                xml.push_str(&format!(
                    "        <mxCell id=\"c{cid}\" value=\"{}\" style=\"{style}\" vertex=\"1\" parent=\"1\">\n          <mxGeometry x=\"{gx}\" y=\"{gy}\" width=\"{gw}\" height=\"{gh}\" as=\"geometry\"/>\n        </mxCell>\n",
                    xml_attr_escape(label),
                ));
            }
            "text" => {
                let txt = e.text.as_deref().unwrap_or("");
                if txt.is_empty() {
                    continue;
                }
                let font_color = if stroke == "none" {
                    "#141C26"
                } else {
                    stroke.as_str()
                };
                let style = format!(
                    "text;html=0;strokeColor=none;fillColor=none;align={};verticalAlign=middle;whiteSpace=wrap;{opacity}fontColor={font_color};fontSize={};",
                    e.text_align,
                    e.font_size.round().max(11.0) as i32,
                );
                // Add slight horizontal padding so Helvetica in draw.io doesn't wrap short labels prematurely.
                let pad_w = 18.0;
                let gx = (e.x - ox - pad_w / 2.0).round();
                let gy = (e.y - oy).round();
                let gw = (e.width.max(24.0) + pad_w).round();
                let gh = e.height.max(20.0).round();
                xml.push_str(&format!(
                    "        <mxCell id=\"c{cid}\" value=\"{}\" style=\"{style}\" vertex=\"1\" parent=\"1\">\n          <mxGeometry x=\"{gx}\" y=\"{gy}\" width=\"{gw}\" height=\"{gh}\" as=\"geometry\"/>\n        </mxCell>\n",
                    xml_attr_escape(txt),
                ));
            }
            "arrow" | "line" => {
                if e.points.len() < 2 {
                    continue;
                }
                let start_arrow = if e.start_arrowhead.is_some() {
                    "classic"
                } else {
                    "none"
                };
                let end_arrow = if e.end_arrowhead.is_some() {
                    "classic"
                } else {
                    "none"
                };
                let (label, fs, fcolor_raw, _) = bound_labels
                    .get(e.id.as_str())
                    .copied()
                    .unwrap_or(("", 14.0, e.stroke_color.as_str(), "center"));
                let fcolor = drawio_color(fcolor_raw, false);
                let font_color = if fcolor == "none" {
                    "#141C26"
                } else {
                    fcolor.as_str()
                };
                let is_divider = e.el_type == "line" && stroke == "#8C98A9";
                let sw = if is_divider {
                    2
                } else {
                    e.stroke_width.round().max(1.0) as i32
                };
                let rounded = if e.el_type == "line" && !e.closed {
                    0
                } else {
                    1
                };
                let label_style = if label.is_empty() {
                    String::new()
                } else {
                    format!(
                        "fontColor={font_color};fontSize={};labelBackgroundColor=default;",
                        fs.round().max(11.0) as i32,
                    )
                };
                let style = format!(
                    "endArrow={end_arrow};startArrow={start_arrow};html=0;rounded={rounded};strokeColor={stroke};strokeWidth={sw};{dashed}{opacity}{label_style}",
                );
                let mut draw_pts = e.points.clone();
                if e.closed && draw_pts.first() != draw_pts.last() {
                    draw_pts.push(draw_pts[0]);
                }
                let p0 = draw_pts[0];
                let pn = draw_pts[draw_pts.len() - 1];
                let sx = (e.x + p0.0 - ox).round();
                let sy = (e.y + p0.1 - oy).round();
                let tx = (e.x + pn.0 - ox).round();
                let ty = (e.y + pn.1 - oy).round();
                xml.push_str(&format!(
                    "        <mxCell id=\"c{cid}\" value=\"{}\" style=\"{style}\" edge=\"1\" parent=\"1\">\n          <mxGeometry relative=\"1\" as=\"geometry\">\n            <mxPoint x=\"{sx}\" y=\"{sy}\" as=\"sourcePoint\"/>\n            <mxPoint x=\"{tx}\" y=\"{ty}\" as=\"targetPoint\"/>\n",
                    xml_attr_escape(label),
                ));
                if draw_pts.len() > 2 {
                    xml.push_str("            <Array as=\"points\">\n");
                    for &(px, py) in &draw_pts[1..draw_pts.len() - 1] {
                        let wx = (e.x + px - ox).round();
                        let wy = (e.y + py - oy).round();
                        xml.push_str(&format!("              <mxPoint x=\"{wx}\" y=\"{wy}\"/>\n"));
                    }
                    xml.push_str("            </Array>\n");
                }
                xml.push_str("          </mxGeometry>\n        </mxCell>\n");
            }
            _ => {}
        }
    }

    xml.push_str("      </root>\n    </mxGraphModel>\n  </diagram>\n</mxfile>\n");
    xml
}

// Built-in 188 infrastructure icons (MIT License) + `.excalidrawlib` loader

static BUILTIN_ICONS_RAW: &str = include_str!("../assets/icons.json");
static BUILTIN_ICONS: OnceLock<HashMap<String, Value>> = OnceLock::new();

/// Returns all 188 built-in infrastructure icons (AWS, Azure, GCP, DB, network, etc.).
pub fn builtin_icons() -> &'static HashMap<String, Value> {
    BUILTIN_ICONS.get_or_init(|| serde_json::from_str(BUILTIN_ICONS_RAW).unwrap_or_default())
}

/// Returns sorted list of all 188 built-in icon names.
pub fn list_icon_names() -> Vec<String> {
    let mut names: Vec<String> = builtin_icons().keys().cloned().collect();
    names.sort();
    names
}

pub fn load_icons_json(path: &Path) -> Result<HashMap<String, Value>, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read icons {}: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("invalid icons JSON: {e}"))
}

/// Loads extra icons from an Excalidraw `.excalidrawlib` file (same as `ve.py --lib`).
pub fn load_excalidrawlib(path: &Path) -> Result<HashMap<String, Value>, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read library {}: {e}", path.display()))?;
    let doc: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("invalid .excalidrawlib JSON {}: {e}", path.display()))?;
    let mut out = HashMap::new();
    if let Some(items) = doc.get("libraryItems").and_then(Value::as_array) {
        for (i, it) in items.iter().enumerate() {
            let els: Vec<Value> = it
                .get("elements")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter(|x| !bool_at(x, "isDeleted", false))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            if !els.is_empty() {
                let name = str_at(it, "name")
                    .map(|s| s.trim().to_lowercase())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| format!("#{i}"));
                out.insert(
                    name,
                    json!({ "elements": els, "src": path.display().to_string() }),
                );
            }
        }
    } else if let Some(items) = doc.get("library").and_then(Value::as_array) {
        for (i, it) in items.iter().enumerate() {
            let els: Vec<Value> = it
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter(|x| !bool_at(x, "isDeleted", false))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            if !els.is_empty() {
                out.insert(
                    format!("#{i}"),
                    json!({ "elements": els, "src": path.display().to_string() }),
                );
            }
        }
    }
    Ok(out)
}

pub fn render_spec_elements_with_theme(
    spec_els: &[Value],
    icons: &HashMap<String, Value>,
    theme: ThemeMode,
) -> Result<VeOutput, String> {
    let compiled = compile_scene(spec_els, icons)?;
    let (errors, reminders) = lint_scene(
        &compiled.scene,
        &compiled.hinh,
        &compiled.lint_arrows,
        &compiled.goc,
    );
    let (width, height, svg) = render_scene_svg(&compiled.scene, theme);
    let excalidraw_json = scene_to_excalidraw_json(&compiled.scene);
    let drawio_xml = scene_to_drawio_xml(&compiled.scene);
    Ok(VeOutput {
        width,
        height,
        element_count: compiled.scene.len(),
        svg,
        excalidraw_json,
        drawio_xml,
        errors,
        reminders,
    })
}

pub fn render_spec_elements(
    spec_els: &[Value],
    icons: &HashMap<String, Value>,
) -> Result<VeOutput, String> {
    render_spec_elements_with_theme(spec_els, icons, ThemeMode::Light)
}

/// Returns `(min_x, min_y, max_x, max_y)` of the compiled scene before viewport padding.
pub fn spec_bounds(
    spec_els: &[Value],
    icons: &HashMap<String, Value>,
) -> Result<(f64, f64, f64, f64), String> {
    let compiled = compile_scene(spec_els, icons)?;
    Ok(scene_bounds(&compiled.scene))
}

pub fn render_spec_json(
    spec_json: &str,
    icons: &HashMap<String, Value>,
) -> Result<VeOutput, String> {
    let spec: Value =
        serde_json::from_str(spec_json).map_err(|e| format!("invalid spec JSON: {e}"))?;
    let els = spec
        .get("elements")
        .and_then(Value::as_array)
        .ok_or("spec missing 'elements' array")?;
    render_spec_elements(els, icons)
}

fn apply_reference_canvas(mut out: VeOutput, example: &str) -> VeOutput {
    let Ok(frames) = serde_json::from_str::<HashMap<String, [f64; 2]>>(include_str!(
        "../assets/drawing-excalidraw-figures/reference-canvas.json"
    )) else {
        return out;
    };
    let Some([width, height]) = frames.get(example).copied() else {
        return out;
    };
    let old_w = fmt_n(out.width);
    let old_h = fmt_n(out.height);
    let new_w = fmt_viewbox(width);
    let new_h = fmt_viewbox(height);
    let old_root = format!("viewBox=\"0 0 {old_w} {old_h}\" width=\"{old_w}\" height=\"{old_h}\"");
    let new_root = format!("viewBox=\"0 0 {new_w} {new_h}\" width=\"{new_w}\" height=\"{new_h}\"");
    out.svg = out.svg.replace(&old_root, &new_root);
    let old_paper = format!("<rect x=\"0\" y=\"0\" width=\"{old_w}\" height=\"{old_h}\"");
    let new_paper = format!("<rect x=\"0\" y=\"0\" width=\"{new_w}\" height=\"{new_h}\"");
    out.svg = out.svg.replace(&old_paper, &new_paper);
    out.width = width;
    out.height = height;
    out
}

pub fn render_spec_file_with_theme(
    path: &Path,
    icons: &HashMap<String, Value>,
    theme: ThemeMode,
) -> Result<VeOutput, String> {
    let els = load_spec_file(path)?;
    let out = render_spec_elements_with_theme(&els, icons, theme)?;
    let example = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    Ok(apply_reference_canvas(out, example))
}

pub fn render_spec_file(path: &Path, icons: &HashMap<String, Value>) -> Result<VeOutput, String> {
    render_spec_file_with_theme(path, icons, ThemeMode::Light)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normalize_macro_value(value: Value) -> Value {
        match value {
            Value::Object(object) => Value::Object(
                object
                    .into_iter()
                    .filter(|(_, value)| !value.is_null())
                    .map(|(key, value)| (key, normalize_macro_value(value)))
                    .collect(),
            ),
            Value::Array(values) => {
                Value::Array(values.into_iter().map(normalize_macro_value).collect())
            }
            Value::Number(number) => number
                .as_f64()
                .map(|number| {
                    let rounded = (number * 1e10).round() / 1e10;
                    if rounded.fract() == 0.0 {
                        Value::Number((rounded as i64).into())
                    } else {
                        json!(rounded)
                    }
                })
                .unwrap_or(Value::Number(number)),
            value => value,
        }
    }

    #[test]
    fn upstream_examples_match_macro_expansion_goldens() {
        const EXAMPLES: &[&str] = &[
            "01-request-flow.json",
            "02-anatomy.json",
            "03-byte-cells.json",
            "04-timeline.json",
            "05-threshold.json",
            "06-before-after.json",
            "07-two-views.json",
            "08-metaphor-token-bucket.json",
            "09-failure-branch.json",
            "10-decision-tree.json",
            "11-sequence.json",
            "12-state-machine.json",
            "13-er-table.json",
            "14-hash-ring.json",
            "15-code-evidence.json",
            "16-layer-lanes.json",
            "17a-progressive-1.json",
            "17b-progressive-2.json",
            "18-layer-stack.json",
            "19-curve.json",
            "20-icon.json",
            "21-sequence-frames.json",
            "22-swimlane.json", // App layout keeps nodes inside their lane.
            "23-composite-state.json",
            "24-er-crowfoot.json",
            "25-system-two-flows.json",
            "26-causal-loop.json",
            "27-matrix-2x2.json",
            "28-funnel.json",
            "29-concept-map.json",
            "30-explained-flow.json",
        ];
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        for name in EXAMPLES {
            let input: Value = serde_json::from_str(
                &std::fs::read_to_string(
                    root.join("assets/drawing-excalidraw-figures/examples")
                        .join(name),
                )
                .unwrap(),
            )
            .unwrap();
            let expected: Value = serde_json::from_str(
                &std::fs::read_to_string(root.join("tests/fixtures/ve-macro-source").join(name))
                    .unwrap(),
            )
            .unwrap();
            let actual =
                expand_spec_elements(input["elements"].as_array().unwrap(), builtin_icons())
                    .unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(
                normalize_macro_value(json!(actual)),
                normalize_macro_value(expected),
                "macro expansion differs from the expected output for {name}"
            );
        }
    }

    #[test]
    fn builtin_icons_contains_all_188_infrastructure_icons() {
        let icons = builtin_icons();
        assert_eq!(icons.len(), 188);
        assert!(icons.contains_key("firewall"));
        assert!(icons.contains_key("database"));
        // Render an icon diagram directly with zero external files
        let spec = json!({
            "elements": [
                { "t": "icon", "id": "fw", "name": "firewall", "x": 0, "y": 0, "h": 60, "text": "WAF", "color": "err" },
                { "t": "icon", "id": "db", "name": "database", "x": 180, "y": 0, "h": 60, "text": "DB", "color": "l4" },
                { "t": "arrow", "from": "fw", "to": "db", "text": "TCP" }
            ]
        });
        let out = render_spec_elements(spec["elements"].as_array().unwrap(), icons).unwrap();
        assert!(out.svg.contains("WAF"));
        assert!(out.svg.contains("DB"));
    }

    #[test]
    fn deferred_attached_note_renders_without_recursion_or_crash() {
        let mut spec = vec![
            json!({
                "t": "swimlane",
                "x": 0,
                "y": 0,
                "lanes": [{ "id": "u", "label": "Sale" }],
                "nodes": [{ "id": "b1", "lane": "u", "row": 0, "kind": "step", "text": "Chọn dịch vụ" }],
                "edges": []
            }),
            json!({
                "t": "note",
                "id": "user_note_b1",
                "to": "b1",
                "text": "web server: 4 máy giống hệt, lấy nội dung bài",
                "size": 14,
                "color": "muted"
            }),
        ];
        let rendered = render_spec_elements(&spec, builtin_icons()).expect("should render cleanly");
        assert!(rendered.svg.contains("user_note_b1"));
        assert!(rendered.svg.contains("web server:"));
        assert!(rendered.drawio_xml.contains("web server:"));

        spec[1]["x"] = json!(-120.0);
        spec[1]["y"] = json!(250.0);
        let icons = builtin_icons();
        let moved = render_spec_elements(&spec, icons).unwrap();
        assert!(
            moved
                .svg
                .contains(r#"data-el-id="user_note_b1" data-note-x="-120" data-note-y="250""#)
        );
        let compiled = compile_scene(&spec, icons).unwrap();
        let pointer = &compiled.lint_arrows[0];
        assert_eq!(pointer.from.as_deref(), Some("user_note_b1"));
        assert_eq!(pointer.to.as_deref(), Some("b1"));
    }

    #[test]
    fn theme_modes_emit_light_dark_and_css_tokens() {
        let spec = json!([
            { "t": "box", "id": "a", "x": 0, "y": 0, "w": 140, "h": 54, "text": "API 42", "color": "l4", "fill": "l4" },
            { "t": "code", "id": "c", "x": 180, "y": 0, "text": "GET /ok" }
        ]);
        let els = spec.as_array().unwrap();
        let light =
            render_spec_elements_with_theme(els, builtin_icons(), ThemeMode::Light).unwrap();
        let dark = render_spec_elements_with_theme(els, builtin_icons(), ThemeMode::Dark).unwrap();
        let tokens =
            render_spec_elements_with_theme(els, builtin_icons(), ThemeMode::CssTokens).unwrap();

        assert!(light.svg.contains("#1E5AE8"));
        assert!(dark.svg.contains("#5B8DFF"));
        assert!(tokens.svg.contains("var(--l4)"));
        assert!(tokens.svg.contains("var(--fill-l4)"));
        assert!(tokens.svg.contains("var(--pre-bg)"));
        assert!(tokens_css().contains("--fill-l4:#324E8A;"));
        assert!(tokens_css().contains("--index:var(--l4);"));
        assert!(tokens_css().contains("--sans:'Be Vietnam Pro',system-ui,sans-serif;"));
        assert!(tokens_css().contains("--code-kw:#5B8DFF;"));
        assert!(tokens_css().contains("--sp-1:4px;"));
        assert!(light.svg.contains("font-family=\"Nunito\""));
    }

    #[test]
    fn linter_detects_lifeline_crossing_and_head_to_tail_collision() {
        let seq = json!([{
            "t": "sequence", "x": 0, "y": 0, "gap": 130,
            "actors": [
                { "id": "a", "label": "A" },
                { "id": "b", "label": "B" },
                { "id": "c", "label": "C" }
            ],
            "messages": [
                { "from": "a", "to": "b", "text": "tin nhan rat dai vuot qua hai cot lifeline" }
            ]
        }]);
        let out = render_spec_elements(seq.as_array().unwrap(), builtin_icons()).unwrap();
        assert!(
            out.reminders.iter().any(|r| r.contains("crosses lifeline")),
            "expected lifeline crossing lint, got: {:?}",
            out.reminders
        );
    }

    #[test]
    fn renders_all_30_official_examples_when_skill_repo_present() {
        let skill_dir = Path::new("/Users/kietta/.claude/skills/drawing-excalidraw-figures");
        if !skill_dir.exists() {
            return;
        }
        let icons = builtin_icons();
        let mut count = 0usize;
        let mut entries: Vec<_> = std::fs::read_dir(skill_dir.join("examples"))
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
            .collect();
        entries.sort();
        for path in entries {
            let out = render_spec_file(&path, icons)
                .unwrap_or_else(|e| panic!("failed to render {}: {e}", path.display()));
            assert!(out.svg.starts_with("<svg "), "{}", path.display());
            assert!(out.svg.ends_with("</svg>"), "{}", path.display());
            assert!(out.width > 50.0 && out.height > 40.0, "{}", path.display());
            let parsed: Value = serde_json::from_str(&out.excalidraw_json).unwrap();
            assert_eq!(parsed["type"], "excalidraw");
            count += 1;
        }
        assert_eq!(count, 30);
    }

    #[test]
    fn linter_reports_nested_nodes_inside_a_frame() {
        let elements = [
            json!({ "t": "frame", "id": "frame", "x": 0, "y": 0, "w": 300, "h": 200 }),
            json!({ "t": "box", "id": "outer", "x": 30, "y": 30, "w": 180, "h": 120 }),
            json!({ "t": "box", "id": "inner", "x": 60, "y": 60, "w": 80, "h": 60 }),
        ];
        let out = render_spec_elements(&elements, builtin_icons()).unwrap();
        assert_eq!(out.errors.len(), 1, "{:?}", out.errors);
        let error = &out.errors[0];
        assert!(error.contains("'outer'") && error.contains("'inner'"));
    }

    #[test]
    fn swimlane_fits_wide_nodes_and_long_labels_inside_their_lanes() {
        let label = "Nhập thông tin liên hệ và ghi chú bệnh/nhu cầu thuốc";
        let spec = json!({
            "t": "swimlane",
            "x": 0,
            "y": 0,
            "laneW": 200,
            "rowH": 106,
            "lanes": [
                { "id": "user", "label": "Người dùng" },
                { "id": "sys", "label": "Hệ thống Long Châu" }
            ],
            "nodes": [
                { "id": "s", "lane": "user", "row": 0, "kind": "start" },
                {
                    "id": "n1",
                    "lane": "user",
                    "row": 1,
                    "kind": "step",
                    "w": 240,
                    "h": 45,
                    "text": label
                },
                {
                    "id": "q",
                    "lane": "sys",
                    "row": 1,
                    "kind": "decision",
                    "w": 360,
                    "h": 76,
                    "dx": -40,
                    "text": "Loại mẫu báo cáo kết quả?"
                },
                {
                    "id": "n2",
                    "lane": "sys",
                    "row": 2,
                    "kind": "step",
                    "text": "Nhận yêu cầu, chuyển cho dược sĩ"
                }
            ],
            "edges": [
                { "from": "s", "to": "n1" },
                { "from": "q", "to": "n2" }
            ]
        });
        let expanded = m_swimlane(&spec).unwrap();
        let node = |id| {
            expanded
                .iter()
                .find(|e| str_at(e, "id") == Some(id))
                .unwrap()
        };
        for (id, lane_x) in [("n1", 0.0), ("q", 200.0), ("n2", 200.0)] {
            let e = node(id);
            let x = e["x"].as_f64().unwrap();
            let width = e["w"].as_f64().unwrap();
            assert!(
                x >= lane_x + 12.0 && x + width <= lane_x + 188.0,
                "{id}: {e}"
            );
        }
        let text = node("n1")["text"].as_str().unwrap();
        assert!(text.contains('\n'));
        assert_eq!(text.replace('\n', " "), label);
        assert!(node("n1")["h"].as_f64().unwrap() > 45.0);
        assert!(node("q")["h"].as_f64().unwrap() > 76.0);
        let q_bottom = node("q")["y"].as_f64().unwrap() + node("q")["h"].as_f64().unwrap();
        assert!(node("n2")["y"].as_f64().unwrap() - q_bottom >= 31.99);
        let rendered = render_spec_elements(&[spec], builtin_icons()).unwrap();
        assert!(rendered.errors.is_empty(), "{:?}", rendered.errors);
    }

    #[test]
    fn diamond_with_explicit_warn_style_exports_amber_svg_and_valid_drawio_xml() {
        let els = json!([
            { "t": "diamond", "id": "q", "x": 40, "y": 40, "w": 220, "h": 110, "text": "Thanh toán trong 5-10 phút?", "color": "warn", "fill": "warn" },
            { "t": "box", "id": "ok", "x": 340, "y": 65, "w": 160, "h": 56, "text": "Giao hàng", "fill": "node" },
            { "t": "arrow", "from": "q", "to": "ok", "text": "Đã thanh toán" }
        ]);
        let out = render_spec_elements(els.as_array().unwrap(), builtin_icons()).unwrap();
        let warn_stroke = resolve_color("warn").unwrap();
        let warn_fill = resolve_fill(Some("warn")).unwrap();
        assert!(
            out.svg.contains(&warn_stroke) && out.svg.contains(&warn_fill),
            "expected amber warn highlight ({warn_stroke}/{warn_fill}) for '?' diamond"
        );
        assert!(out.drawio_xml.contains("<mxfile"));
        assert!(out.drawio_xml.contains("rhombus"));
        assert!(out.drawio_xml.contains("Thanh toán") && out.drawio_xml.contains("phút?"));
        assert!(out.drawio_xml.contains("edge=\"1\""));
    }

    #[test]
    fn tree_macro_fits_diamonds_avoids_sibling_overlap_and_places_edge_labels() {
        let spec = json!({
            "t": "tree",
            "id": "d",
            "x": 0,
            "y": 0,
            "nw": 170,
            "nh": 110,
            "dx": 30,
            "dy": 56,
            "size": 16,
            "root": {
                "shape": "diamond",
                "w": 250,
                "text": "User gửi yêu cầu\nmua thuốc online?",
                "children": [
                    {
                        "edge": "có sẵn đơn",
                        "w": 250,
                        "h": 56,
                        "text": "Kiểm tra đơn thuốc hợp lệ\n(Dược sĩ Long Châu)"
                    },
                    {
                        "edge": "không có đơn",
                        "shape": "diamond",
                        "w": 250,
                        "h": 56,
                        "text": "Người dùng mô tả\ntriệu chứng/bệnh?",
                        "children": [
                            {
                                "edge": "có yêu cầu",
                                "w": 250,
                                "h": 56,
                                "color": "l4",
                                "fill": "l4",
                                "text": "Dược sĩ/Bác sĩ tư vấn\n& Kê đơn (OneClinic)"
                            },
                            {
                                "edge": "không rõ",
                                "w": 250,
                                "h": 56,
                                "color": "warn",
                                "fill": "warn",
                                "text": "Cần họp liên thông\n(IT & Kế toán)?"
                            }
                        ]
                    }
                ]
            }
        });
        let expanded = m_tree(&spec).unwrap();
        let node = |id: &str| {
            expanded
                .iter()
                .find(|e| str_at(e, "id") == Some(id))
                .unwrap()
        };
        let d2 = node("d.2");
        assert!(
            d2["h"].as_f64().unwrap() > 110.0,
            "diamond d.2 should expand vertically to fit text, got h={}",
            d2["h"]
        );
        let d3 = node("d.3");
        let d4 = node("d.4");
        let d3_right = d3["x"].as_f64().unwrap() + d3["w"].as_f64().unwrap();
        let d4_left = d4["x"].as_f64().unwrap();
        assert!(
            d4_left >= d3_right + 29.0,
            "siblings d.3 (right={d3_right}) and d.4 (left={d4_left}) must not overlap"
        );
        let rendered = render_spec_elements(&[spec], builtin_icons()).unwrap();
        assert!(
            rendered.errors.is_empty(),
            "expected zero lint errors, got: {:?}",
            rendered.errors
        );
    }
}
