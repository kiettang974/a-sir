//! Complete Rune GPU UI views for A-Sir (all screens, tabs, exports, and settings).

use asr_core::ai::{Provider, SummaryStyle};
use asr_core::deliverable::TemplateFormat;
use asr_core::glossary::Term;
use asr_core::goodnotes_pdf::GoodnotesPdfOptions;
use asr_core::live_capture::LiveRecorder;
use asr_core::transcriber::{ResourceProfile, TranscriptionStyle};
use asr_core::workspace::CleanupTarget;
use asr_core::{JobState, RecordingType};
use rune::tok::{self, radius, space, type_};
use rune::{
    Align, ClipboardContent, Color, Cursor, Cx, Drag, El, FileDialogOptions, Phase, PointerButton,
    ScrollSpec, Side, SurfaceFit, TextEdit, Tx, col, el, row, text, text_input,
};

use crate::backend::{
    job_display_name, job_status_label, note_value_to_email_html, note_value_to_markdown,
    note_value_to_meeting_rows, strip_html_tags,
};
use crate::diagram_ui;
use crate::icons::{Icon, ico};
use crate::state::{BtnFeedback, MainView, QueueKind, RecordTab, SettingsTab, State};

const ACCENT: Color = Color { r: 0.114, g: 0.306, b: 0.847, a: 1.0 }; // #1d4ed8
const OK_GREEN: Color = Color { r: 0.082, g: 0.502, b: 0.239, a: 1.0 }; // #15803d
const ERR_RED: Color = Color { r: 0.765, g: 0.125, b: 0.125, a: 1.0 }; // #c32020
const WHITE: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
const PAPER_LIGHT: Color = Color { r: 0.910, g: 0.933, b: 0.961, a: 1.0 }; // #e8eef5
const CARD_SELECTED_LIGHT: Color = Color { r: 0.937, g: 0.961, b: 1.0, a: 1.0 }; // #eff5ff
const CARD_SELECTED_DARK: Color = Color { r: 0.145, g: 0.196, b: 0.290, a: 1.0 }; // #25324a
const BORDER_STRONG: Color = Color { r: 0.580, g: 0.639, b: 0.722, a: 1.0 }; // #94a3b8
const DIAGRAM_PAPER_LIGHT: Color = Color { r: 0.992, g: 0.984, b: 0.969, a: 1.0 }; // #fdfbf7
const TOUR_RING: Color = Color { r: 0.961, g: 0.620, b: 0.043, a: 1.0 }; // #f59e0b amber spotlight ring

fn tour_step_meta(step: usize) -> (&'static str, Side, &'static str, &'static str) {
    const STEPS: &[(&str, Side, &str, &str)] = &[
        (
            "nav-add-file",
            Side::Right,
            "1/5 · Thêm file ghi âm",
            "Bấm nút đang sáng hoặc kéo-thả file âm thanh / video / .srt / .vtt thẳng vào cửa sổ.",
        ),
        (
            "queue-sidebar",
            Side::Right,
            "2/5 · Danh sách bản ghi & Nhóm",
            "A-Sir chép lời tại máy. Lọc Ghi âm/Văn bản, tổ chức theo nhóm màu, gộp nhiều file hoặc bấm Cmd+K tìm nhanh.",
        ),
        (
            "nav-settings",
            Side::Right,
            "3/5 · Model, API key & Local LLM",
            "Đổi model Whisper/PhoWhisper, thêm model HuggingFace, nhập API key AI hoặc bật Local LLM (Ollama/LM Studio).",
        ),
        (
            "record-tabs",
            Side::Bottom,
            "4/5 · Bản chép, Biên bản, Sơ đồ & Hỏi AI",
            "Chuyển nhanh giữa Bản chép (sửa dòng, ★ đánh dấu đưa vào Ngữ cảnh), Bản làm sạch, Biên bản, Sơ đồ 24 dạng và Hỏi AI.",
        ),
        (
            "nav-search-toggle",
            Side::Right,
            "5/5 · Tìm nhanh bản ghi",
            "Bấm để tìm nhanh bản ghi theo tên hoặc lọc theo nhóm. Dùng ← / → để chuyển bước, Esc để đóng.",
        ),
    ];
    STEPS[step.min(STEPS.len() - 1)]
}

fn tour_target_key(s: &State) -> Option<&'static str> {
    if s.tour_open && !s.diagram_fullscreen {
        Some(tour_step_meta(s.tour_step).0)
    } else {
        None
    }
}

fn asir_theme(dark: bool) -> tok::Theme {
    let mut t = tok::theme(dark);
    if !dark {
        t.bg = Color { r: 0.973, g: 0.980, b: 0.988, a: 1.0 }; // #f8fafc (--sheet)
        t.card = WHITE; // #ffffff (--card)
        t.card_border = Color { r: 0.745, g: 0.796, b: 0.855, a: 1.0 }; // #becbda (crisp border!)
        t.text = Color { r: 0.059, g: 0.090, b: 0.165, a: 1.0 }; // #0f172a (--ink)
        t.text_secondary = Color { r: 0.278, g: 0.333, b: 0.412, a: 1.0 }; // #475569 (--ink-soft)
        t.hover = Color { r: 0.855, g: 0.890, b: 0.933, a: 1.0 }; // #dae3ee
    } else {
        t.bg = Color { r: 0.067, g: 0.086, b: 0.125, a: 1.0 }; // #111620
        t.card = Color { r: 0.106, g: 0.133, b: 0.188, a: 1.0 }; // #1b2230
        t.card_border = Color { r: 0.302, g: 0.365, b: 0.455, a: 1.0 }; // #4d5d74 (crisp dark border!)
        t.text = Color { r: 0.945, g: 0.961, b: 0.976, a: 1.0 }; // #f1f5f9
        t.text_secondary = Color { r: 0.643, g: 0.706, b: 0.788, a: 1.0 }; // #a4b4c9
        t.hover = Color { r: 0.165, g: 0.208, b: 0.290, a: 1.0 }; // #2a354a
    }
    t
}

fn is_text_job(job: &asr_core::Job) -> bool {
    job.model.as_deref() == Some("text-import")
}

const GROUP_COLORS: &[(&str, Color)] = &[
    ("blue", Color { r: 0.141, g: 0.400, b: 0.804, a: 1.0 }),   // #2466cd
    ("green", Color { r: 0.086, g: 0.514, b: 0.294, a: 1.0 }),  // #16834b
    ("orange", Color { r: 0.714, g: 0.314, b: 0.082, a: 1.0 }), // #b65015
    ("purple", Color { r: 0.533, g: 0.267, b: 0.824, a: 1.0 }), // #8844d2
    ("red", Color { r: 0.784, g: 0.196, b: 0.196, a: 1.0 }),    // #c83232
    ("yellow", Color { r: 0.588, g: 0.396, b: 0.000, a: 1.0 }), // #966500
    ("gray", Color { r: 0.384, g: 0.455, b: 0.549, a: 1.0 }),   // #62748c
];

const GROUP_ICONS: &[(&str, Icon)] = &[
    ("folder", Icon::Folder),
    ("mic", Icon::Mic),
    ("file", Icon::FileText),
    ("table", Icon::Table),
    ("diagram", Icon::Diagram),
    ("summary", Icon::Summary),
];

fn resolve_group_color(key: &str) -> Color {
    GROUP_COLORS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, c)| *c)
        .unwrap_or(ACCENT)
}

fn resolve_group_icon(key: &str) -> Icon {
    GROUP_ICONS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, i)| *i)
        .unwrap_or(Icon::Folder)
}

const BUSY_BG: Color = Color { r: 0.353, g: 0.459, b: 0.729, a: 1.0 }; // muted indigo-slate for busy/disabled running buttons

fn btn(
    key: impl Into<String>,
    label: impl Into<String>,
    primary: bool,
    t: tok::Theme,
    f: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let lbl = label.into();
    let press_bg = if primary { ACCENT.alpha(0.72) } else { ACCENT.alpha(0.16) };
    row()
        .key(key.into())
        .role("button")
        .label(lbl.clone())
        .focusable(true)
        .cursor(Cursor::Pointer)
        .h(30.0)
        .px(space::S3)
        .center()
        .radius(radius::MD)
        .fill(if primary { ACCENT } else { t.card })
        .border(1.0, if primary { ACCENT } else { t.card_border })
        .hover(if primary { ACCENT.alpha(0.88) } else { t.hover })
        .press(press_bg)
        .on_press_tx(f)
        .child(text(lbl).font(type_::LABEL).color(if primary { WHITE } else { t.text }).nowrap())
}

fn action_btn(
    s: &State,
    key: impl Into<String>,
    label: impl Into<String>,
    primary: bool,
    disabled: bool,
    t: tok::Theme,
    f: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let k = key.into();
    let fb = s.btn_state(&k);
    let (lbl, bg, border_c, fg, is_disabled) = match fb {
        Some(BtnFeedback::Busy(msg)) => (msg.clone(), BUSY_BG, BUSY_BG, WHITE, true),
        Some(BtnFeedback::Success(msg)) => (msg.clone(), OK_GREEN, OK_GREEN, WHITE, false),
        Some(BtnFeedback::Error(msg)) => (msg.clone(), ERR_RED, ERR_RED, WHITE, false),
        None => {
            let l = label.into();
            if primary {
                (l, ACCENT, ACCENT, WHITE, disabled)
            } else {
                (l, t.card, t.card_border, t.text, disabled)
            }
        }
    };
    let mut r = row()
        .key(k)
        .role("button")
        .label(lbl.clone())
        .focusable(!is_disabled)
        .disabled(is_disabled)
        .cursor(if is_disabled { Cursor::Default } else { Cursor::Pointer })
        .h(30.0)
        .px(space::S3)
        .center()
        .radius(radius::MD)
        .fill(bg)
        .border(1.0, border_c);
    if is_disabled {
        r = r.opacity(if matches!(fb, Some(BtnFeedback::Busy(_))) { 0.88 } else { 0.45 });
    } else {
        let hover_bg = match fb {
            Some(BtnFeedback::Success(_)) => OK_GREEN.alpha(0.90),
            Some(BtnFeedback::Error(_)) => ERR_RED.alpha(0.90),
            _ if primary => ACCENT.alpha(0.88),
            _ => t.hover,
        };
        let press_bg = match fb {
            Some(BtnFeedback::Success(_)) => OK_GREEN.alpha(0.75),
            Some(BtnFeedback::Error(_)) => ERR_RED.alpha(0.75),
            _ if primary => ACCENT.alpha(0.72),
            _ => ACCENT.alpha(0.16),
        };
        r = r.hover(hover_bg).press(press_bg).on_press_tx(f);
    }
    r.child(text(lbl).font(type_::LABEL).color(fg).nowrap())
}

fn ibtn(
    key: impl Into<String>,
    icon: Icon,
    label: impl Into<String>,
    primary: bool,
    t: tok::Theme,
    f: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let lbl = label.into();
    let fg = if primary { WHITE } else { t.text };
    let press_bg = if primary { ACCENT.alpha(0.72) } else { ACCENT.alpha(0.16) };
    row()
        .key(key.into())
        .role("button")
        .label(lbl.clone())
        .focusable(true)
        .cursor(Cursor::Pointer)
        .h(30.0)
        .px(space::S2)
        .gap(space::S1)
        .center()
        .radius(radius::MD)
        .fill(if primary { ACCENT } else { t.card })
        .border(1.0, if primary { ACCENT } else { t.card_border })
        .hover(if primary { ACCENT.alpha(0.88) } else { t.hover })
        .press(press_bg)
        .on_press_tx(f)
        .child(ico(icon, 14.0, fg))
        .child(text(lbl).font(type_::LABEL).color(fg).nowrap())
}

fn action_ibtn(
    s: &State,
    key: impl Into<String>,
    icon: Icon,
    label: impl Into<String>,
    primary: bool,
    disabled: bool,
    t: tok::Theme,
    f: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let k = key.into();
    let fb = s.btn_state(&k);
    let (lbl, bg, border_c, fg, is_disabled) = match fb {
        Some(BtnFeedback::Busy(msg)) => (msg.clone(), BUSY_BG, BUSY_BG, WHITE, true),
        Some(BtnFeedback::Success(msg)) => (msg.clone(), OK_GREEN, OK_GREEN, WHITE, false),
        Some(BtnFeedback::Error(msg)) => (msg.clone(), ERR_RED, ERR_RED, WHITE, false),
        None => {
            let l = label.into();
            if primary {
                (l, ACCENT, ACCENT, WHITE, disabled)
            } else {
                (l, t.card, t.card_border, t.text, disabled)
            }
        }
    };
    let mut r = row()
        .key(k)
        .role("button")
        .label(lbl.clone())
        .focusable(!is_disabled)
        .disabled(is_disabled)
        .cursor(if is_disabled { Cursor::Default } else { Cursor::Pointer })
        .h(30.0)
        .px(space::S2)
        .gap(space::S1)
        .center()
        .radius(radius::MD)
        .fill(bg)
        .border(1.0, border_c);
    if is_disabled {
        r = r.opacity(if matches!(fb, Some(BtnFeedback::Busy(_))) { 0.88 } else { 0.45 });
    } else {
        let hover_bg = match fb {
            Some(BtnFeedback::Success(_)) => OK_GREEN.alpha(0.90),
            Some(BtnFeedback::Error(_)) => ERR_RED.alpha(0.90),
            _ if primary => ACCENT.alpha(0.88),
            _ => t.hover,
        };
        let press_bg = match fb {
            Some(BtnFeedback::Success(_)) => OK_GREEN.alpha(0.75),
            Some(BtnFeedback::Error(_)) => ERR_RED.alpha(0.75),
            _ if primary => ACCENT.alpha(0.72),
            _ => ACCENT.alpha(0.16),
        };
        r = r.hover(hover_bg).press(press_bg).on_press_tx(f);
    }
    r.child(ico(icon, 14.0, fg))
        .child(text(lbl).font(type_::LABEL).color(fg).nowrap())
}

fn icon_only_btn(
    key: impl Into<String>,
    icon: Icon,
    label: &'static str,
    active: bool,
    t: tok::Theme,
    f: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let fg = if active { WHITE } else { t.text_secondary };
    let press_bg = if active { ACCENT.alpha(0.72) } else { ACCENT.alpha(0.16) };
    row()
        .key(key.into())
        .role("button")
        .label(label)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .size(30.0, 30.0)
        .center()
        .radius(radius::MD)
        .fill(if active { ACCENT } else { t.card })
        .border(1.0, if active { ACCENT } else { t.card_border })
        .hover(if active { ACCENT.alpha(0.88) } else { t.hover })
        .press(press_bg)
        .on_hover_change(move |s: &mut State, hovered, _| {
            if hovered {
                s.hover_hint = Some(label);
            } else if s.hover_hint == Some(label) {
                s.hover_hint = None;
            }
        })
        .on_press_tx(f)
        .child(ico(icon, 15.0, fg))
}

fn itab_pill(
    key: impl Into<String>,
    icon: Icon,
    label: &'static str,
    active: bool,
    t: tok::Theme,
    f: impl Fn(&mut State) + 'static,
) -> El {
    let fg = t.text;
    let border_col = if active {
        ACCENT
    } else {
        Color { r: 0.796, g: 0.835, b: 0.882, a: 1.0 } // --rule-strong #cbd5e1
    };
    row()
        .key(key.into())
        .role("tab")
        .label(label)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .h(30.0)
        .px(space::S3)
        .gap(space::S1)
        .center()
        .radius(radius::MD)
        .fill(if active { ACCENT.alpha(0.12) } else { t.card })
        .border(if active { 1.5 } else { 1.0 }, border_col)
        .hover(if active { ACCENT.alpha(0.16) } else { t.hover })
        .press(ACCENT.alpha(0.22))
        .on_press(f)
        .child(ico(icon, 14.0, fg))
        .child(text(label).font(type_::LABEL).color(fg).nowrap())
}

fn tab_pill(
    key: impl Into<String>,
    label: &'static str,
    active: bool,
    t: tok::Theme,
    f: impl Fn(&mut State) + 'static,
) -> El {
    let fg = t.text;
    let border_col = if active {
        ACCENT
    } else {
        Color { r: 0.796, g: 0.835, b: 0.882, a: 1.0 }
    };
    row()
        .key(key.into())
        .role("tab")
        .label(label)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .h(30.0)
        .px(space::S3)
        .center()
        .radius(radius::MD)
        .fill(if active { ACCENT.alpha(0.12) } else { t.card })
        .border(if active { 1.5 } else { 1.0 }, border_col)
        .hover(if active { ACCENT.alpha(0.16) } else { t.hover })
        .press(ACCENT.alpha(0.22))
        .on_press(f)
        .child(text(label).font(type_::LABEL).color(fg).nowrap())
}

pub fn root_view(s: &State, _cx: &mut Cx<State>) -> El {
    let t = asir_theme(s.dark_mode);
    let mut main_row = row().w_full().h_full().fill(t.bg).child(nav_rail(s, t));
    if s.view == MainView::Records && s.narrow_queue_open {
        main_row = main_row.child(queue_sidebar(s, t));
    }
    let content = match s.view {
        MainView::Records => record_pane(s, t),
        MainView::LiveRecording => live_recording_pane(s, t),
        MainView::VoiceMemos => voice_memos_pane(s, t),
        MainView::Search => search_pane(s, t),
        MainView::Tasks => tasks_insights_pane(s, t),
        MainView::Settings => settings_pane(s, t),
    };
    let mut shell = if s.diagram_fullscreen
        && let Some(ref px) = s.diagram_pixels
    {
        let use_dark = s.diagram_dark || s.dark_mode;
        let ftitle = s
            .diagram_json
            .as_ref()
            .and_then(|d| d.get("title").and_then(|v| v.as_str()))
            .unwrap_or("Sơ đồ");
        let fs_bar = row()
            .w_full()
            .h(48.0)
            .px(space::S3)
            .pt(14.0)
            .gap(space::S2)
            .items_center()
            .fill(t.card)
            .border(1.0, t.card_border)
            .child(text(ftitle.to_owned()).font(type_::TITLE).color(t.text).grow(1.0).truncate())
            .child(icon_only_btn("fs-z-out", Icon::ZoomOut, "Thu nhỏ sơ đồ", false, t, |s, _| {
                s.diagram_zoom = (s.diagram_zoom - 0.15).max(0.35);
                s.save_diagram_view_settings();
                s.rebuild_diagram_pixels();
            }))
            .child(icon_only_btn("fs-z-fit", Icon::ZoomReset, "Đặt lại thu phóng 100%", (s.diagram_zoom - 1.0).abs() > 0.01, t, |s, tx| {
                s.diagram_zoom = 1.0;
                s.diagram_pan_scroll = (0.0, 0.0);
                tx.scroll_to_x("fs-svg-scroll", 0.0);
                tx.scroll_to_y("fs-svg-scroll", 0.0);
                s.save_diagram_view_settings();
                s.rebuild_diagram_pixels();
            }))
            .child(icon_only_btn("fs-z-in", Icon::ZoomIn, "Phóng to sơ đồ", false, t, |s, _| {
                s.diagram_zoom = (s.diagram_zoom + 0.15).min(2.5);
                s.save_diagram_view_settings();
                s.rebuild_diagram_pixels();
            }))
            .child(icon_only_btn(
                "fs-theme",
                if s.diagram_dark { Icon::Moon } else { Icon::Sun },
                if s.diagram_dark { "Đang dùng nền tối (bấm để đổi nền sáng)" } else { "Đang dùng nền sáng (bấm để đổi nền tối)" },
                s.diagram_dark,
                t,
                |s, _| {
                    s.diagram_dark = !s.diagram_dark;
                    s.save_diagram_view_settings();
                    s.rebuild_diagram_pixels();
                },
            ))
            .child(icon_only_btn("fs-close", Icon::Shrink, "Thoát toàn màn hình (Esc)", true, t, |s, _| {
                s.diagram_fullscreen = false;
                s.rebuild_diagram_pixels();
            }));
        let (sw_fs, sh_fs) = s.diagram_svg_size;
        let base_fs_h = 820.0_f32;
        let aspect_fs = if sw_fs > 1.0 && sh_fs > 1.0 { sw_fs / sh_fs } else { 16.0 / 9.0 };
        let fs_h = (base_fs_h * s.diagram_zoom).clamp(360.0, 2600.0);
        let fs_w = (fs_h * aspect_fs).clamp(520.0, 3800.0);

        let mut fs_stage = el()
            .key("fs-svg-hit")
            .w(fs_w)
            .h(fs_h)
            .cursor(if s.diagram_panning.is_some() { Cursor::Grabbing } else { Cursor::Grab })
            .pixels_fit(px, SurfaceFit::Fit)
            .on_any_press(|s: &mut State, button, p, tx| {
                if button != PointerButton::Primary {
                    return;
                }
                if s.diagram_editing_node.is_some()
                    && let Some((nx, ny)) = s.diagram_note_pos
                    && p.x >= nx - 8.0
                    && p.x <= nx + 286.0
                    && p.y >= ny - 8.0
                    && p.y <= ny + 196.0
                {
                    return;
                }
                let (sw, sh) = s.diagram_svg_size;
                if sw <= 1.0 || sh <= 1.0 || p.w <= 1.0 || p.h <= 1.0 {
                    return;
                }
                let fit = (p.w / sw).min(p.h / sh);
                let ox = (p.w - sw * fit) * 0.5;
                let oy = (p.h - sh * fit) * 0.5;
                let sx = (p.x - ox) / fit;
                let sy = (p.y - oy) / fit;
                if let Some((prev_nid, _)) = s.diagram_editing_node.take() {
                    let txt = s.diagram_note_edit.text.clone();
                    s.save_diagram_node_note(&prev_nid, &txt, None);
                    s.diagram_note_pos = None;
                }
                if let Some(hb) = diagram_ui::hit_test(&s.diagram_hitboxes, sx, sy).cloned() {
                    let existing = s
                        .diagram_json
                        .as_ref()
                        .and_then(|d| diagram_ui::find_attached_node_note(d, &hb.base_id))
                        .map(|(txt, _)| txt)
                        .unwrap_or_default();
                    let pop_w = 228.0_f32;
                    let pop_h = 68.0_f32;
                    let left = (ox + (hb.x + hb.w) * fit + 10.0)
                        .min((p.w - pop_w - 12.0).max(8.0))
                        .max(8.0);
                    let top = (oy + hb.y * fit)
                        .min((p.h - pop_h - 12.0).max(8.0))
                        .max(8.0);
                    s.diagram_note_edit = TextEdit::new(existing);
                    s.diagram_editing_node = Some((hb.base_id.clone(), hb.label.clone()));
                    s.diagram_note_pos = Some((left, top));
                    s.diagram_focus_node = Some(hb.base_id);
                    s.rebuild_diagram_pixels();
                    tx.focus("fs-node-note-input", true);
                } else {
                    s.rebuild_diagram_pixels();
                }
            })
            .on_drag(|s: &mut State, d: &mut Drag, tx| {
                let (sw, sh) = s.diagram_svg_size;
                if sw <= 1.0 || sh <= 1.0 || d.w <= 1.0 || d.h <= 1.0 {
                    return;
                }
                let fit = (d.w / sw).min(d.h / sh);
                let ox = (d.w - sw * fit) * 0.5;
                let oy = (d.h - sh * fit) * 0.5;
                match d.phase {
                    Phase::Down => {
                        let sx = (d.start_x - ox) / fit;
                        let sy = (d.start_y - oy) / fit;
                        if let Some(hb) = diagram_ui::hit_test(&s.diagram_hitboxes, sx, sy)
                            && hb.is_user_note
                            && let Some((nx, ny)) = hb.note_xy
                            && let Some((txt, _)) = s
                                .diagram_json
                                .as_ref()
                                .and_then(|diag| diagram_ui::find_attached_node_note(diag, &hb.base_id))
                        {
                            s.diagram_drag_note = Some((hb.base_id.clone(), txt, nx, ny));
                            s.diagram_panning = None;
                        } else {
                            s.diagram_drag_note = None;
                            s.diagram_panning = Some(s.diagram_pan_scroll);
                        }
                    }
                    Phase::Move => {
                        if let Some((_, ref txt, _, _)) = s.diagram_drag_note {
                            s.diagram_drag_preview = Some((d.x + 10.0, d.y + 10.0, txt.clone()));
                        } else if let Some((sx0, sy0)) = s.diagram_panning {
                            let nx = (sx0 - d.dx).max(0.0);
                            let ny = (sy0 - d.dy).max(0.0);
                            s.diagram_pan_scroll = (nx, ny);
                            tx.scroll_to_x("fs-svg-scroll", nx);
                            tx.scroll_to_y("fs-svg-scroll", ny);
                        }
                    }
                    Phase::Up => {
                        s.diagram_drag_preview = None;
                        s.diagram_panning = None;
                        if let Some((nid, txt, nx, ny)) = s.diagram_drag_note.take()
                            && (d.dx.abs() > 4.0 || d.dy.abs() > 4.0)
                        {
                            let new_x = nx + (d.dx / fit) as f64;
                            let new_y = ny + (d.dy / fit) as f64;
                            s.save_diagram_node_note(&nid, &txt, Some((new_x, new_y)));
                            s.rebuild_diagram_pixels();
                        }
                    }
                }
            });
        if let Some((dx, dy, ref preview_txt)) = s.diagram_drag_preview {
            fs_stage = fs_stage.child(
                row()
                    .key("fs-drag-ghost")
                    .absolute(dx, dy)
                    .px(space::S2)
                    .py(4.0)
                    .radius(radius::SM)
                    .fill(Color { r: 1.0, g: 0.96, b: 0.80, a: 0.95 })
                    .border(1.5, TOUR_RING)
                    .child(text(preview_txt.clone()).font(type_::LABEL).color(t.text).truncate().max_w(200.0)),
            );
        }

        if let Some((ref edit_nid, _)) = s.diagram_editing_node {
            let nid_submit = edit_nid.clone();
            let (left, top) = s.diagram_note_pos.unwrap_or((16.0, 16.0));
            fs_stage = fs_stage.child(
                col()
                    .key("fs-inline-note-pop")
                    .absolute(left, top)
                    .w(228.0)
                    .min_h(44.0)
                    .padding(space::S2)
                    .radius(radius::MD)
                    .fill(if s.dark_mode { t.card } else { Color { r: 1.0, g: 0.992, b: 0.953, a: 0.98 } })
                    .border(1.5, TOUR_RING)
                    .on_any_press(|_: &mut State, _, _, _| {})
                    .child(
                        text_input(&s.diagram_note_edit, type_::BODY)
                            .key("fs-node-note-input")
                            .w_full()
                            .label("Ghi chú nút")
                            .placeholder("Ghi chú… (Enter để lưu)", t.text_secondary)
                            .color(t.text)
                            .wrap()
                            .on_edit(|s: &mut State| &mut s.diagram_note_edit)
                            .on_submit(move |s: &mut State, _| {
                                let txt = s.diagram_note_edit.text.clone();
                                s.save_diagram_node_note(&nid_submit, &txt, None);
                                s.diagram_editing_node = None;
                                s.diagram_note_pos = None;
                                s.rebuild_diagram_pixels();
                            }),
                    ),
            );
        }

        let mut fs_root = col()
            .w_full()
            .h_full()
            .fill(if use_dark {
                Color { r: 0.094, g: 0.094, b: 0.106, a: 1.0 }
            } else {
                DIAGRAM_PAPER_LIGHT
            })
            .child(fs_bar)
            .child(
                col()
                    .key("fs-svg-scroll")
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .padding(space::S3)
                    .items_center()
                    .scroll_xy()
                    .child(fs_stage),
            );
        if let Some(ref d) = s.diagram_json
            && let Some(uncs) = d.get("uncertainties").and_then(|v| v.as_array())
            && !uncs.is_empty()
        {
            let mut urow = row()
                .key("fs-uncertainties")
                .w_full()
                .flex_wrap()
                .px(space::S3)
                .py(space::S2)
                .gap(space::S2)
                .items_center()
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(
                    text(format!("Cần xác nhận ({}):", uncs.len()))
                        .font(type_::LABEL)
                        .color(Color { r: 0.851, g: 0.467, b: 0.024, a: 1.0 }),
                );
            for (idx, u) in uncs.iter().take(4).enumerate() {
                let item = u.get("item").and_then(|v| v.as_str()).unwrap_or("").to_owned();
                let nid = u.get("nodeId").and_then(|v| v.as_str()).map(|x| x.to_owned());
                let focused = nid.is_some() && s.diagram_focus_node == nid;
                urow = urow.child(
                    row()
                        .key(format!("fs-unc-{idx}"))
                        .role("button")
                        .label(item.clone())
                        .cursor(Cursor::Pointer)
                        .px(space::S2)
                        .h(26.0)
                        .gap(4.0)
                        .items_center()
                        .radius(radius::SM)
                        .fill(if focused {
                            Color { r: 0.961, g: 0.620, b: 0.043, a: 0.22 }
                        } else {
                            t.bg
                        })
                        .border(1.0, Color { r: 0.851, g: 0.467, b: 0.024, a: 0.45 })
                        .on_press(move |s: &mut State| {
                            s.diagram_focus_node = nid.clone();
                            s.rebuild_diagram_pixels();
                        })
                        .child(
                            text(format!("?{}", idx + 1))
                                .font(type_::LABEL)
                                .color(Color { r: 0.851, g: 0.467, b: 0.024, a: 1.0 }),
                        )
                        .child(text(item).font(type_::LABEL).color(t.text).truncate().max_w(220.0)),
                );
            }
            fs_root = fs_root.child(urow);
        }
        fs_root
    } else {
        col().w_full().h_full().fill(t.bg).child(main_row.child(content).grow(1.0).min_h(0.0))
    };
    if s.onboarding_open && !s.diagram_fullscreen {
        let model_ready = s.backend.models.are_ready();
        let has_key = !s.key_hints.is_empty();
        shell = shell.child(
            row()
                .key("onboarding-bar")
                .w_full()
                .padding(space::S3)
                .gap(space::S2)
                .items_center()
                .fill(ACCENT.alpha(0.10))
                .border(1.5, ACCENT)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(text("Chào mừng đến với A-Sir — Thiết lập nhanh 2 bước").font(type_::LABEL).color(ACCENT))
                        .child(
                            text(format!(
                                "1) Model chép lời: {}  ·  2) Tài khoản AI: {}",
                                if model_ready { "✓ Đã sẵn sàng" } else { "Chưa tải" },
                                if has_key { "✓ Đã cấu hình" } else { "Chưa nhập API key" }
                            ))
                            .font(type_::BODY)
                            .color(t.text),
                        ),
                )
                .child(btn("ob-speech", "Tải model giọng nói", !model_ready, t, |s, _| {
                    s.view = MainView::Settings;
                    s.settings_tab = SettingsTab::Speech;
                    s.refresh_settings();
                }))
                .child(text("Model cần để chép lời tại máy. API key chỉ dùng cho tính năng AI trực tuyến.").font(type_::BODY).color(t.text_secondary).wrap())
                .child(btn("ob-ai", "Nhập API key AI", !has_key, t, |s, _| {
                    s.view = MainView::Settings;
                    s.settings_tab = SettingsTab::Ai;
                    s.refresh_settings();
                }))
                .child(btn("ob-done", "Bắt đầu dùng", false, t, |s, _| {
                    s.dismiss_onboarding();
                })),
        );
    }
    if s.tour_open && !s.diagram_fullscreen {
        let step = s.tour_step.min(4);
        let (target_key, side, stitle, sdesc) = tour_step_meta(step);
        shell = shell.child(
            col()
                .key(format!("tour-pop-{step}"))
                .w(340.0)
                .padding(space::S3)
                .gap(space::S2)
                .radius(radius::MD)
                .fill(t.card)
                .border(2.0, TOUR_RING)
                .anchored_fit(target_key, side, Align::Start, 10.0)
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .child(text(stitle).font(type_::LABEL).color(TOUR_RING).grow(1.0))
                        .child(btn("tour-close", "Bỏ qua", false, t, |s, _| {
                            s.tour_open = false;
                        })),
                )
                .child(text(sdesc).font(type_::BODY).color(t.text).wrap())
                .child(
                    row()
                        .w_full()
                        .gap(space::S2)
                        .child(action_btn(s, "tour-prev", "Trước", false, step == 0, t, |s, _| {
                            s.tour_step = s.tour_step.saturating_sub(1);
                            s.view = MainView::Records;
                        }))
                        .child(el().grow(1.0))
                        .child(btn(
                            "tour-next",
                            if step >= 4 { "Hoàn tất" } else { "Tiếp theo →" },
                            true,
                            t,
                            move |s, _| {
                                if step >= 4 {
                                    s.tour_open = false;
                                    s.tour_step = 0;
                                } else {
                                    s.tour_step = step + 1;
                                    s.view = MainView::Records;
                                }
                            },
                        )),
                ),
        );
    }
    if s.file_drop_hover {
        shell = shell.child(
            row()
                .key("drop-hover-banner")
                .w_full()
                .h(34.0)
                .px(space::S3)
                .center()
                .fill(ACCENT.alpha(0.16))
                .border(1.5, ACCENT)
                .child(
                    text("⬇ Thả file âm thanh / video / văn bản vào đây để thêm ngay vào danh sách")
                        .font(type_::LABEL)
                        .color(ACCENT),
                ),
        );
    }
    if s.clear_queue_confirm {
        let count = s.jobs.iter().filter(|job| !matches!(job.state, JobState::Running { .. })).count();
        shell = shell.child(
            col().key("clear-queue-confirm").w_full().padding(space::S3).gap(space::S2)
                .fill(t.card).border(1.5, ERR_RED)
                .child(text(format!("Xoá {count} bản ghi khỏi danh sách? Tệp chép lời đã xuất sẽ được giữ lại.")).font(type_::LABEL).color(t.text).wrap())
                .child(row().gap(space::S2)
                    .child(btn("clear-queue-cancel", "Huỷ", false, t, |s, _| s.clear_queue_confirm = false))
                    .child(btn("clear-queue-confirm-action", "Xoá khỏi danh sách", true, t, |s, _| {
                        let removed = s.backend.runner.clear_removable();
                        s.merge_selection.clear();
                        s.clear_queue_confirm = false;
                        s.sync_jobs(s.backend.runner.jobs());
                        s.set_status(format!("Đã dọn {} bản ghi. Tệp chép lời đã xuất vẫn được giữ.", removed.len()), false);
                    })))
        );
    }
    if s.status_error
        && let Some(msg) = &s.status_msg
    {
        shell = shell.child(floating_toast(msg, true, false, false, t));
    }

    // Floating anchored popover for job '...' menu (never shifts layout!)
    if let Some(jid) = s.menu_job_id
        && let Some(job) = s.jobs.iter().find(|j| j.id == jid)
    {
        let jname = job_display_name(job);
        let in_g = job.group.is_some();
        let mut pop = col()
            .key(format!("job-pop-{jid}"))
            .w(156.0)
            .padding(space::S1)
            .gap(2.0)
            .radius(radius::MD)
            .fill(t.card)
            .border(1.0, BORDER_STRONG)
            .anchored_fit(format!("more-{jid}"), Side::Bottom, Align::End, 4.0);
        let menu_item = |key: String, icon: Icon, label: &'static str, danger: bool, f: Box<dyn Fn(&mut State, &mut Tx)>| {
            let fg = if danger { ERR_RED } else { t.text };
            row()
                .key(key)
                .role("menuitem")
                .label(label)
                .focusable(true)
                .cursor(Cursor::Pointer)
                .w_full()
                .h(28.0)
                .px(space::S2)
                .gap(space::S2)
                .items_center()
                .radius(radius::SM)
                .hover(t.hover)
                .on_press_tx(move |st, tx| f(st, tx))
                .child(ico(icon, 14.0, fg))
                .child(text(label).font(type_::LABEL).color(fg).nowrap())
        };
        pop = pop.child(menu_item(
            format!("jp-ren-{jid}"),
            Icon::Edit,
            "Đổi tên",
            false,
            Box::new(move |st, tx| {
                st.menu_job_id = None;
                st.select_job(jid);
                st.rename_edit = TextEdit::new(jname.clone());
                st.rename_open = true;
                tx.focus("rename-input", true);
            }),
        ));
        if let Some(target_g) = s.groups.first().cloned() {
            pop = pop.child(menu_item(
                format!("jp-grp-{jid}"),
                Icon::Folder,
                if in_g { "Bỏ khỏi nhóm" } else { "Chuyển vào nhóm" },
                false,
                Box::new(move |st, _| {
                    st.menu_job_id = None;
                    let next = if in_g { None } else { Some(target_g.clone()) };
                    let _ = st.backend.runner.set_job_group(jid, next);
                    let jobs = st.backend.runner.jobs();
                    st.sync_jobs(jobs);
                }),
            ));
        }
        pop = pop.child(el().w_full().h(1.0).fill(t.card_border));
        pop = pop.child(menu_item(
            format!("jp-del-{jid}"),
            Icon::Trash,
            "Xoá bản ghi",
            true,
            Box::new(move |st, _| {
                st.menu_job_id = None;
                st.backend.runner.remove(jid);
                let jobs = st.backend.runner.jobs();
                st.sync_jobs(jobs);
            }),
        ));
        shell = shell.child(pop);
    }

    // Floating anchored popover for group '...' menu (color + icon + delete)
    if let Some(ref gname) = s.menu_group {
        let g = gname.clone();
        let cur_style = s.group_styles.get(&g).cloned().unwrap_or_default();
        let mut color_row = row().w_full().gap(space::S1).items_center();
        for (ckey, cval) in GROUP_COLORS {
            let g_c = g.clone();
            let k_str = (*ckey).to_owned();
            let active = cur_style.color == *ckey;
            color_row = color_row.child(
                el()
                    .key(format!("gpop-c-{g}-{ckey}"))
                    .role("button")
                    .label(format!("Màu {ckey}"))
                    .cursor(Cursor::Pointer)
                    .size(18.0, 18.0)
                    .radius(9.0)
                    .fill(*cval)
                    .border(if active { 2.0 } else { 1.0 }, if active { t.text } else { Color::TRANSPARENT })
                    .on_press(move |st: &mut State| {
                        st.set_group_style(&g_c, Some(k_str.clone()), None);
                    }),
            );
        }
        let mut icon_row = row().w_full().gap(space::S1).items_center();
        for (ikey, ival) in GROUP_ICONS {
            let g_i = g.clone();
            let k_str = (*ikey).to_owned();
            let active = cur_style.icon == *ikey;
            let fg = if active { resolve_group_color(&cur_style.color) } else { t.text_secondary };
            icon_row = icon_row.child(
                row()
                    .key(format!("gpop-i-{g}-{ikey}"))
                    .role("button")
                    .label(format!("Biểu tượng {ikey}"))
                    .cursor(Cursor::Pointer)
                    .size(24.0, 24.0)
                    .center()
                    .radius(radius::SM)
                    .fill(if active { fg.alpha(0.14) } else { Color::TRANSPARENT })
                    .border(1.0, if active { fg } else { t.card_border })
                    .on_press(move |st: &mut State| {
                        st.set_group_style(&g_i, None, Some(k_str.clone()));
                    })
                    .child(ico(*ival, 14.0, fg)),
            );
        }
        let g_del = g.clone();
        let g_open = g.clone();
        let pop = col()
            .key(format!("grp-pop-{g}"))
            .w(188.0)
            .padding(space::S2)
            .gap(space::S2)
            .radius(radius::MD)
            .fill(t.card)
            .border(1.0, BORDER_STRONG)
            .anchored_fit(format!("grp-more-{g}"), Side::Bottom, Align::End, 4.0)
            .child(text("Màu & biểu tượng").font(type_::LABEL).color(t.text_secondary))
            .child(color_row)
            .child(icon_row)
            .child(el().w_full().h(1.0).fill(t.card_border))
            .child(
                row()
                    .key(format!("gpop-open-{g}"))
                    .role("menuitem")
                    .label("Mở thư mục nhóm")
                    .focusable(true)
                    .cursor(Cursor::Pointer)
                    .w_full()
                    .h(28.0)
                    .px(space::S2)
                    .gap(space::S2)
                    .items_center()
                    .radius(radius::SM)
                    .hover(t.hover)
                    .on_press_tx(move |st: &mut State, tx| {
                        st.menu_group = None;
                        let dir = st.backend.output_dir.join(&g_open);
                        let _ = std::fs::create_dir_all(&dir);
                        let _ = tx.open_path(&dir);
                        st.set_status(format!("Đã mở thư mục nhóm {g_open}."), false);
                    })
                    .child(ico(Icon::Folder, 14.0, t.text))
                    .child(text("Mở thư mục nhóm").font(type_::LABEL).color(t.text).nowrap()),
            )
            .child(
                row()
                    .key(format!("gpop-del-{g}"))
                    .role("menuitem")
                    .label("Xoá nhóm")
                    .focusable(true)
                    .cursor(Cursor::Pointer)
                    .w_full()
                    .h(28.0)
                    .px(space::S2)
                    .gap(space::S2)
                    .items_center()
                    .radius(radius::SM)
                    .hover(t.hover)
                    .on_press(move |st: &mut State| {
                        st.menu_group = None;
                        if let Err(e) = st.backend.runner.delete_group(&g_del) {
                            st.set_status(e, true);
                        } else {
                            st.groups = st.backend.runner.groups();
                            let jobs = st.backend.runner.jobs();
                            st.sync_jobs(jobs);
                            if st.selected_group.as_deref() == Some(g_del.as_str()) {
                                st.selected_group = None;
                            }
                            st.set_status("Đã xoá nhóm.", false);
                        }
                    })
                    .child(ico(Icon::Trash, 14.0, ERR_RED))
                    .child(text("Xoá nhóm").font(type_::LABEL).color(ERR_RED).nowrap()),
            );
        shell = shell.child(pop);
    }
    shell
        .on_drop_hover(|s: &mut State, hovered, _| {
            s.file_drop_hover = hovered;
        })
        .on_drop_files(|s: &mut State, files, _| {
            s.file_drop_hover = false;
            if s.view == MainView::Records
                && s.record_tab == RecordTab::Context
                && let Some(jid) = s.selected_job
            {
                match s.backend.workspace.context_store().add_files(jid, files) {
                    Ok(added) => {
                        s.context = added.context;
                        if added.errors.is_empty() {
                            s.set_status(format!("Đã đính kèm {} tệp vào ngữ cảnh.", files.len()), false);
                        } else {
                            s.set_status(added.errors.join(" | "), true);
                        }
                    }
                    Err(e) => s.set_status(format!("Lỗi đính kèm tệp: {e}"), true),
                }
                return;
            }
            let skipped = s.backend.enqueue_paths(files.to_vec(), s.selected_group.clone());
            s.jobs = s.backend.runner.jobs();
            s.groups = s.backend.runner.groups();
            if skipped.is_empty() {
                s.set_status(format!("Đã thêm {} file vào danh sách.", files.len()), false);
            } else {
                s.set_status(skipped.join(" | "), true);
            }
        })
}

fn floating_toast(msg: &str, error: bool, working: bool, is_hint: bool, t: tok::Theme) -> El {
    let (accent, badge) = if error {
        (ERR_RED, "✕")
    } else if working {
        (ACCENT, "⏳")
    } else if is_hint {
        (t.text_secondary, "ℹ")
    } else {
        (OK_GREEN, "✓")
    };
    let mut toast = row()
        .key("floating-toast")
        .pin(None, None, Some(16.0), Some(16.0))
        .max_w(440.0)
        .px(space::S3)
        .py(space::S2)
        .gap(space::S2)
        .items_center()
        .radius(radius::MD)
        .fill(t.card)
        .border(1.5, accent.alpha(if is_hint { 0.45 } else { 0.75 }))
        .child(
            el().size(20.0, 20.0)
                .center()
                .radius(999.0)
                .fill(accent.alpha(0.14))
                .child(text(badge).font(type_::LABEL).color(accent)),
        )
        .child(
            text(msg.to_owned())
                .font(type_::LABEL)
                .color(if error { ERR_RED } else if working { ACCENT } else { t.text })
                .wrap()
                .max_w(340.0),
        );
    if !working && !is_hint {
        toast = toast.child(icon_only_btn("toast-dismiss", Icon::Close, "Đóng thông báo", false, t, |s, _| {
            s.status_msg = None;
        }));
    }
    toast
}

fn nav_rail(s: &State, t: tok::Theme) -> El {
    let tour_key = tour_target_key(s);
    let nav_btn = |key: &'static str, icon: Icon, label: &'static str, active: bool, f: Box<dyn Fn(&mut State, &mut Tx)>| {
        let fg = t.text;
        let is_spot = tour_key == Some(key);
        let mut r = row()
            .key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .cursor(Cursor::Pointer)
            .w_full()
            .h(38.0)
            .px(space::S2)
            .gap(space::S2)
            .items_center()
            .radius(radius::MD)
            .fill(if is_spot {
                TOUR_RING.alpha(0.22)
            } else if active {
                ACCENT.alpha(0.10)
            } else {
                Color::TRANSPARENT
            })
            .hover(t.hover)
            .press(ACCENT.alpha(0.18))
            .on_press_tx(move |s, tx| f(s, tx))
            .child(ico(icon, 16.0, fg))
            .child(
                text(label)
                    .font(type_::LABEL)
                    .color(fg)
                    .truncate(),
            );
        if is_spot {
            r = r.border(2.5, TOUR_RING);
        }
        r
    };

    let divider = || el().w_full().h(1.0).fill(t.card_border);

    col()
        .key("nav-rail")
        .w(202.0)
        .h_full()
        .px(space::S3)
        .pb(space::S3)
        .pt(36.0)
        .gap(space::S1)
        .fill(if s.dark_mode { t.card } else { PAPER_LIGHT })
        .border(1.0, t.card_border)
        // Top utility group (exact Tauri .app-nav-utilities)
            .child(nav_btn("nav-add-file", Icon::Plus, "Thêm file âm thanh", false, Box::new(|s, tx| {
            let group = s.selected_group.clone();
            let exts: Vec<String> = asr_core::audio::EXTENSIONS
                .iter()
                .map(|e| (*e).to_owned())
                .collect();
            let opts = FileDialogOptions {
                title: "Chọn file âm thanh hoặc video".into(),
                filters: vec![("Âm thanh & video".into(), exts)],
                ..Default::default()
            };
            tx.open_files(opts, move |s: &mut State, res, _| {
                if let Ok(Some(files)) = res {
                    let skipped = s.backend.enqueue_paths(files.clone(), group.clone());
                    let jobs = s.backend.runner.jobs();
                    s.sync_jobs(jobs);
                    s.groups = s.backend.runner.groups();
                    s.queue_kind = QueueKind::Audio;
                    s.view = MainView::Records;
                    if skipped.is_empty() {
                        s.set_status(format!("Đã thêm {} file ghi âm.", files.len()), false);
                    } else {
                        s.set_status(skipped.join(" | "), true);
                    }
                }
            });
        })))
            .child(nav_btn("nav-add-text", Icon::FileText, "Nhập văn bản", false, Box::new(|s, tx| {
            let group = s.selected_group.clone();
            let opts = FileDialogOptions {
                title: "Nhập file văn bản (.txt, .md)".into(),
                filters: vec![("Văn bản / Phụ đề".into(), vec!["txt".into(), "md".into(), "srt".into(), "vtt".into()])],
                ..Default::default()
            };
            tx.open_files(opts, move |s: &mut State, res, _| {
                if let Ok(Some(files)) = res {
                    let skipped = s.backend.enqueue_paths(files.clone(), group.clone());
                    let jobs = s.backend.runner.jobs();
                    s.sync_jobs(jobs);
                    s.groups = s.backend.runner.groups();
                    s.queue_kind = QueueKind::Text;
                    s.view = MainView::Records;
                    if skipped.is_empty() {
                        s.set_status("Đã nhập văn bản (bỏ qua Whisper).", false);
                    } else {
                        s.set_status(skipped.join(" | "), true);
                    }
                }
            });
        })))
        .child(nav_btn("nav-search-toggle", Icon::Search, "Tìm bản ghi", s.search_open, Box::new(|s, tx| {
            s.search_open = !s.search_open;
            if !s.search_open {
                s.search_edit = TextEdit::new("");
            } else {
                tx.focus("queue-search", true);
            }
            s.view = MainView::Records;
        })))
        .child(el().h(space::S1))
        .child(divider())
        .child(el().h(space::S1))
        // Main nav group (exact Tauri .app-nav-items)
        .child(nav_btn("nav-records", Icon::FileText, if s.view == MainView::Records && !s.narrow_queue_open { "Hiện danh sách" } else { "Bản ghi" }, s.view == MainView::Records, Box::new(|s, _| {
            if s.view == MainView::Records {
                s.narrow_queue_open = !s.narrow_queue_open;
            } else {
                s.view = MainView::Records;
                s.narrow_queue_open = true;
            }
        })))
        .child(nav_btn("nav-live", Icon::Mic, "Ghi âm trực tiếp", s.view == MainView::LiveRecording, Box::new(|s, _| {
            s.view = MainView::LiveRecording;
        })))
        .child(nav_btn("nav-memos", Icon::Folder, "Ghi âm", s.view == MainView::VoiceMemos, Box::new(|s, _| {
            s.view = MainView::VoiceMemos;
            s.load_voice_memos();
        })))
        .child(el().grow(1.0))
        .child(divider())
        .child(el().h(space::S1))
        // Bottom group (exact Tauri .app-nav-bottom)
        .child(nav_btn("nav-tour", Icon::FileText, "Hướng dẫn", s.tour_open, Box::new(|s, _| {
            s.tour_open = !s.tour_open;
            s.tour_step = 0;
            if s.tour_open {
                s.view = MainView::Records;
            }
        })))
        .child(nav_btn("nav-settings", Icon::Sliders, "Cấu hình", s.view == MainView::Settings, Box::new(|s, _| {
            s.view = MainView::Settings;
            s.refresh_settings();
        })))
        .child(nav_btn(
            "nav-theme",
            if s.dark_mode { Icon::Sun } else { Icon::Moon },
            if s.dark_mode { "Chế độ Sáng" } else { "Chế độ Tối" },
            false,
            Box::new(|s, _| {
                s.dark_mode = !s.dark_mode;
            }),
        ))
        .child(nav_btn("nav-open-dir", Icon::Folder, "Mở thư mục", false, Box::new(|s, tx| {
            let _ = tx.reveal_path(&s.backend.output_dir);
        })))
}

fn queue_sidebar(s: &State, t: tok::Theme) -> El {
    let query = s.search_edit.text.trim().to_lowercase();
    let can_merge = s.merge_selection.len() >= 2;
    let has_selection = !s.merge_selection.is_empty();
    let has_removable = s.jobs.iter().any(|j| !matches!(j.state, JobState::Running { .. }));
    let can_pause_queue = s.busy
        || (s.paused
            && s.jobs
                .iter()
                .any(|j| matches!(j.state, JobState::Queued | JobState::Running { .. })));

    let mut header_actions = row()
        .w_full()
        .items_center()
        .gap(space::S1)
        .child(text("Bản ghi").font(type_::TITLE).color(t.text).grow(1.0))
        .child(icon_only_btn(
            "queue-hide",
            Icon::Close,
            "Thu gọn danh sách bản ghi",
            false,
            t,
            |s, _| s.narrow_queue_open = false,
        ))
        .child(icon_only_btn(
            "queue-new-grp-ico",
            if s.new_group_open { Icon::Close } else { Icon::FolderPlus },
            if s.new_group_open { "Đóng tạo nhóm" } else { "Tạo nhóm mới" },
            s.new_group_open,
            t,
            |s, tx| {
                s.new_group_open = !s.new_group_open;
                if s.new_group_open {
                    tx.focus("new-grp-input", true);
                }
            },
        ));

    if has_selection {
        header_actions = header_actions
            .child(icon_only_btn(
                "queue-delete-selected",
                Icon::Trash,
                "Xoá các bản ghi đã tích chọn",
                false,
                t,
                |s, _| {
                    let ids: Vec<u64> = s
                        .merge_selection
                        .iter()
                        .copied()
                        .filter(|id| {
                            s.jobs
                                .iter()
                                .find(|j| j.id == *id)
                                .is_some_and(|j| !matches!(j.state, JobState::Running { .. }))
                        })
                        .collect();
                    let count = ids.len();
                    for id in ids {
                        s.backend.runner.remove(id);
                    }
                    s.merge_selection.clear();
                    let jobs = s.backend.runner.jobs();
                    s.sync_jobs(jobs);
                    s.set_status(format!("Đã xoá {count} bản ghi đã chọn."), false);
                },
            ))
            .child(icon_only_btn(
                "queue-merge-run",
                Icon::Merge,
                if can_merge {
                    "Ghép các bản ghi đã chọn"
                } else {
                    "Tích chọn ít nhất 2 bản ghi để ghép"
                },
                can_merge,
                t,
                |s, _| {
                    if s.merge_selection.len() < 2 {
                        s.set_status("Tích chọn ít nhất 2 bản ghi để ghép.", true);
                        return;
                    }
                    let ids = s.merge_selection.clone();
                    let count = ids.len();
                    let backend = s.backend.clone();
                    let handle = s.handle.clone();
                    s.working_msg = Some(format!("Đang ghép {count} bản ghi…"));
                    s.merge_selection.clear();
                    std::thread::spawn(move || {
                        let res = backend.runner.merge_sources(ids);
                        if let Some(h) = handle {
                            h.update(move |s, _| {
                                s.working_msg = None;
                                let jobs = s.backend.runner.jobs();
                                s.sync_jobs(jobs);
                                match res {
                                    Ok(new_id) => {
                                        s.set_status(format!("Đã tạo bản ghi ghép #{new_id}."), false);
                                    }
                                    Err(e) => s.set_status(format!("Ghép thất bại: {e}"), true),
                                }
                            });
                        }
                    });
                },
            ));
    } else if has_removable {
        header_actions = header_actions.child(icon_only_btn(
            "queue-clear",
            Icon::Trash,
            "Dọn danh sách bản ghi",
            false,
            t,
            |s, _| {
                s.clear_queue_confirm = true;
            },
        ));
    }

    if can_pause_queue {
        header_actions = header_actions.child(icon_only_btn(
            "queue-pause",
            if s.paused { Icon::Play } else { Icon::Pause },
            if s.paused { "Tiếp tục hàng chờ" } else { "Tạm dừng hàng chờ" },
            false,
            t,
            |s, _| {
                s.backend.runner.set_paused(!s.paused);
                s.paused = s.backend.runner.is_paused();
            },
        ));
    }

    let search_box = row()
        .key("queue-search-wrap")
        .w_full()
        .h(32.0)
        .px(space::S2)
        .gap(space::S1)
        .items_center()
        .radius(radius::MD)
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(ico(Icon::Search, 14.0, t.text_secondary))
        .child(
            text_input(&s.search_edit, type_::BODY)
                .key("queue-search")
                .w_full()
                .label("Tìm bản ghi")
                .placeholder("Tìm ghi âm & văn bản…", t.text_secondary)
                .color(t.text)
                .on_edit(|s: &mut State| &mut s.search_edit),
        );

    let search_active = !s.search_edit.text.trim().is_empty();
    let audio_count = s.jobs.iter().filter(|j| !is_text_job(j)).count();
    let text_count = s.jobs.iter().filter(|j| is_text_job(j)).count();
    let matches_kind = |j: &asr_core::Job| {
        if search_active {
            return true;
        }
        match s.queue_kind {
            QueueKind::Audio => !is_text_job(j),
            QueueKind::Text => is_text_job(j),
        }
    };

    let kind_tabs = row()
        .key("queue-kind-tabs")
        .w_full()
        .gap(space::S1)
        .child(
            row()
                .key("qk-audio")
                .role("tab")
                .label("Ghi âm")
                .focusable(true)
                .cursor(Cursor::Pointer)
                .grow(1.0)
                .h(30.0)
                .px(space::S2)
                .gap(space::S1)
                .center()
                .radius(radius::MD)
                .fill(if s.queue_kind == QueueKind::Audio { ACCENT.alpha(0.12) } else { t.card })
                .border(
                    if s.queue_kind == QueueKind::Audio { 1.5 } else { 1.0 },
                    if s.queue_kind == QueueKind::Audio { ACCENT } else { t.card_border },
                )
                .on_press(|s: &mut State| s.queue_kind = QueueKind::Audio)
                .child(ico(Icon::Mic, 13.0, if s.queue_kind == QueueKind::Audio { ACCENT } else { t.text }))
                .child(
                    text(format!("Ghi âm ({audio_count})"))
                        .font(type_::LABEL)
                        .color(if s.queue_kind == QueueKind::Audio { ACCENT } else { t.text })
                        .nowrap(),
                ),
        )
        .child(
            row()
                .key("qk-text")
                .role("tab")
                .label("Văn bản")
                .focusable(true)
                .cursor(Cursor::Pointer)
                .grow(1.0)
                .h(30.0)
                .px(space::S2)
                .gap(space::S1)
                .center()
                .radius(radius::MD)
                .fill(if s.queue_kind == QueueKind::Text { ACCENT.alpha(0.12) } else { t.card })
                .border(
                    if s.queue_kind == QueueKind::Text { 1.5 } else { 1.0 },
                    if s.queue_kind == QueueKind::Text { ACCENT } else { t.card_border },
                )
                .on_press(|s: &mut State| s.queue_kind = QueueKind::Text)
                .child(ico(Icon::FileText, 13.0, if s.queue_kind == QueueKind::Text { ACCENT } else { t.text }))
                .child(
                    text(format!("Văn bản ({text_count})"))
                        .font(type_::LABEL)
                        .color(if s.queue_kind == QueueKind::Text { ACCENT } else { t.text })
                        .nowrap(),
                ),
        );

    let build_job_card = |job: &asr_core::Job| -> El {
        let name = job_display_name(job);
        let id = job.id;
        let selected = s.selected_job == Some(id);
        let in_merge = s.merge_selection.contains(&id);
        let status = job_status_label(&job.state);
        let status_color = match job.state {
            JobState::Done { .. } => OK_GREEN,
            JobState::Running { .. } => ACCENT,
            JobState::Failed { .. } => ERR_RED,
            _ => t.text_secondary,
        };
        let is_queued = matches!(job.state, JobState::Queued);
        let is_running = matches!(job.state, JobState::Running { .. });
        let is_failed = matches!(job.state, JobState::Failed { .. } | JobState::Cancelled);

        let checkbox = row()
            .key(format!("job-chk-{id}"))
            .role("checkbox")
            .label(format!("Chọn {name} để ghép"))
            .focusable(true)
            .cursor(Cursor::Pointer)
            .size(18.0, 18.0)
            .center()
            .radius(radius::SM)
            .fill(if in_merge { ACCENT } else { t.card })
            .border(1.5, if in_merge { ACCENT } else { BORDER_STRONG })
            .on_press(move |s: &mut State| {
                if let Some(pos) = s.merge_selection.iter().position(|x| *x == id) {
                    s.merge_selection.remove(pos);
                } else if s.merge_selection.len() < 5 {
                    s.merge_selection.push(id);
                }
            })
            .child(
                text(if in_merge { "✓" } else { "" })
                    .font(type_::LABEL)
                    .color(WHITE),
            );

        let status_dot = el()
            .size(8.0, 8.0)
            .radius(4.0)
            .fill(status_color);

        let mut right_actions = row().items_center().gap(space::S1);
        if is_queued {
            right_actions = right_actions.child(btn(format!("start-{id}"), "Chép", true, t, move |s, _| {
                if let Err(e) = s.backend.runner.start_job(id) {
                    s.set_status(e, true);
                }
            }));
        } else if is_running {
            right_actions = right_actions.child(btn(format!("cancel-{id}"), "Huỷ", false, t, move |s, _| {
                s.backend.runner.cancel(id);
            }));
        } else if is_failed {
            right_actions = right_actions.child(btn(format!("retry-{id}"), "Thử lại", false, t, move |s, _| {
                s.backend.runner.retry(id);
            }));
        }
        let menu_open = s.menu_job_id == Some(id);
        let more_btn = row()
            .key(format!("more-{id}"))
            .role("button")
            .label("Tùy chọn bản ghi")
            .focusable(true)
            .cursor(Cursor::Pointer)
            .size(26.0, 26.0)
            .center()
            .radius(radius::SM)
            .fill(if menu_open { ACCENT.alpha(0.14) } else { Color::TRANSPARENT })
            .hover(t.hover)
            .on_hover_change(|s: &mut State, hovered, _| {
                if hovered {
                    s.hover_hint = Some("Tùy chọn bản ghi (hoặc nhấp chuột phải)");
                } else if s.hover_hint == Some("Tùy chọn bản ghi (hoặc nhấp chuột phải)") {
                    s.hover_hint = None;
                }
            })
            .on_press(move |s: &mut State| {
                s.menu_group = None;
                s.menu_job_id = if s.menu_job_id == Some(id) { None } else { Some(id) };
            })
            .child(ico(Icon::More, 15.0, if menu_open { ACCENT } else { t.text_secondary }));
        right_actions = right_actions.child(more_btn);

        let mut card_body = col()
            .grow(1.0)
            .min_w(0.0)
            .gap(space::S1)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(space::S2)
                    .child(status_dot)
                    .child(
                        text(name.clone())
                            .font(type_::LABEL)
                            .color(t.text)
                            .truncate()
                            .grow(1.0)
                            .min_w(0.0),
                    ),
            );
        if is_running || is_failed || is_queued {
            card_body = card_body.child(
                text(match &job.state {
                    JobState::Failed { message } => format!("Lỗi: {message}"),
                    _ => status.clone(),
                })
                    .font(type_::LABEL)
                    .color(status_color)
                    .wrap()
                    .w_full()
                    .min_w(0.0),
            );
        }

        row()
            .key(format!("job-card-{id}"))
            .role("button")
            .label(format!("Mở bản ghi {name}. Trạng thái: {status}"))
            .focusable(true)
            .w_full()
            .padding(space::S2)
            .gap(space::S2)
            .items_center()
            .cursor(Cursor::Pointer)
            .radius(radius::MD)
            .fill(if selected || in_merge {
                if s.dark_mode { CARD_SELECTED_DARK } else { CARD_SELECTED_LIGHT }
            } else {
                t.card
            })
            .border(
                if selected || in_merge { 1.5 } else { 1.0 },
                if selected || in_merge { ACCENT } else { t.card_border },
            )
            .hover(if selected || in_merge {
                if s.dark_mode { CARD_SELECTED_DARK } else { CARD_SELECTED_LIGHT }
            } else {
                t.hover
            })
            .on_press(move |s: &mut State| {
                s.menu_job_id = None;
                s.menu_group = None;
                s.select_job(id);
            })
            .on_secondary_press(move |s: &mut State, _, _| {
                s.menu_group = None;
                s.menu_job_id = if s.menu_job_id == Some(id) { None } else { Some(id) };
            })
            .child(checkbox)
            .child(card_body)
            .child(right_actions)
    };

    let mut list = col().key("job-list").w_full().gap(space::S2);

    // Render each group as a collapsible folder section inside the queue list (exact Tauri queueList)
    for g in &s.groups {
        let g_jobs: Vec<&asr_core::Job> = s
            .jobs
            .iter()
            .filter(|j| j.group.as_deref() == Some(g.as_str()))
            .filter(|j| matches_kind(j))
            .filter(|j| query.is_empty() || job_display_name(j).to_lowercase().contains(&query))
            .collect();
        if !query.is_empty() && g_jobs.is_empty() && !g.to_lowercase().contains(&query) {
            continue;
        }
        let g_tog = g.clone();
        let g_menu_key = g.clone();
        let g_menu_key2 = g.clone();
        let g_menu_open = s.menu_group.as_deref() == Some(g.as_str());
        let g_style = s.group_styles.get(g.as_str()).cloned().unwrap_or_default();
        let g_color = resolve_group_color(&g_style.color);
        let g_icon = resolve_group_icon(&g_style.icon);
        let collapsed = s.collapsed_groups.contains(g.as_str());
        let is_selected_group = s.selected_group.as_deref() == Some(g.as_str());
        let mut g_block = col()
            .key(format!("grp-sec-{g}"))
            .w_full()
            .padding(space::S2)
            .gap(space::S1)
            .radius(radius::MD)
            .fill(if is_selected_group {
                if s.dark_mode { CARD_SELECTED_DARK } else { CARD_SELECTED_LIGHT }
            } else {
                t.bg
            })
            .border(1.0, if is_selected_group { g_color } else { t.card_border })
            .child(
                row()
                    .key(format!("grp-hdr-{g}"))
                    .w_full()
                    .items_center()
                    .gap(space::S1)
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut State| {
                        s.menu_group = None;
                        s.menu_job_id = None;
                        if s.collapsed_groups.contains(&g_tog) {
                            s.collapsed_groups.remove(&g_tog);
                        } else {
                            s.collapsed_groups.insert(g_tog.clone());
                        }
                    })
                    .on_secondary_press(move |s: &mut State, _, _| {
                        s.menu_job_id = None;
                        if s.menu_group.as_deref() == Some(g_menu_key2.as_str()) {
                            s.menu_group = None;
                        } else {
                            s.menu_group = Some(g_menu_key2.clone());
                        }
                    })
                    .child(ico(
                        if collapsed { Icon::ChevronRight } else { Icon::ChevronDown },
                        14.0,
                        t.text_secondary,
                    ))
                    .child(ico(g_icon, 15.0, g_color))
                    .child(
                        text(format!("{g} ({})", g_jobs.len()))
                            .font(type_::LABEL)
                            .color(t.text)
                            .grow(1.0)
                            .truncate()
                            .min_w(0.0),
                    )
                    .child(
                        row()
                            .key(format!("grp-more-{g}"))
                            .role("button")
                            .label("Tùy chọn nhóm")
                            .focusable(true)
                            .cursor(Cursor::Pointer)
                            .size(26.0, 26.0)
                            .center()
                            .radius(radius::SM)
                            .fill(if g_menu_open { ACCENT.alpha(0.14) } else { Color::TRANSPARENT })
                            .hover(t.hover)
                            .on_press(move |s: &mut State| {
                                s.menu_job_id = None;
                                if s.menu_group.as_deref() == Some(g_menu_key.as_str()) {
                                    s.menu_group = None;
                                } else {
                                    s.menu_group = Some(g_menu_key.clone());
                                }
                            })
                            .child(ico(Icon::More, 15.0, if g_menu_open { ACCENT } else { t.text_secondary })),
                    ),
            );
        if !collapsed {
            for j in g_jobs {
                g_block = g_block.child(build_job_card(j));
            }
        }
        list = list.child(g_block);
    }

    // Ungrouped items matching the selected tab (Audio vs Text)
    for job in &s.jobs {
        if job.group.is_some() || !matches_kind(job) {
            continue;
        }
        let name = job_display_name(job);
        if !query.is_empty() && !name.to_lowercase().contains(&query) {
            continue;
        }
        list = list.child(build_job_card(job));
    }

    let spot_queue = tour_target_key(s) == Some("queue-sidebar");
    let mut side = col()
        .key("queue-sidebar")
        .w(248.0)
        .h_full()
        .px(space::S3)
        .pb(space::S3)
        .pt(36.0)
        .gap(space::S2)
        .fill(if spot_queue {
            TOUR_RING.alpha(0.10)
        } else if s.dark_mode {
            t.card
        } else {
            PAPER_LIGHT
        })
        .border(if spot_queue { 2.5 } else { 1.0 }, if spot_queue { TOUR_RING } else { t.card_border })
        .child(header_actions)
        .child(kind_tabs);

    if s.search_open || !s.search_edit.text.is_empty() {
        side = side.child(search_box);
    }

    if s.new_group_open {
        let mut color_row = row().w_full().gap(space::S1).items_center();
        for (ckey, cval) in GROUP_COLORS {
            let k_str = (*ckey).to_owned();
            let active = s.new_group_color == *ckey;
            color_row = color_row.child(
                el()
                    .key(format!("ng-c-{ckey}"))
                    .role("button")
                    .label(format!("Màu {ckey}"))
                    .cursor(Cursor::Pointer)
                    .size(18.0, 18.0)
                    .radius(9.0)
                    .fill(*cval)
                    .border(if active { 2.0 } else { 1.0 }, if active { t.text } else { Color::TRANSPARENT })
                    .on_press(move |st: &mut State| st.new_group_color = k_str.clone()),
            );
        }
        let mut icon_row = row().w_full().gap(space::S1).items_center();
        let preview_col = resolve_group_color(&s.new_group_color);
        for (ikey, ival) in GROUP_ICONS {
            let k_str = (*ikey).to_owned();
            let active = s.new_group_icon == *ikey;
            let fg = if active { preview_col } else { t.text_secondary };
            icon_row = icon_row.child(
                row()
                    .key(format!("ng-i-{ikey}"))
                    .role("button")
                    .label(format!("Biểu tượng {ikey}"))
                    .cursor(Cursor::Pointer)
                    .size(26.0, 26.0)
                    .center()
                    .radius(radius::SM)
                    .fill(if active { preview_col.alpha(0.14) } else { t.card })
                    .border(1.0, if active { preview_col } else { t.card_border })
                    .on_press(move |st: &mut State| st.new_group_icon = k_str.clone())
                    .child(ico(*ival, 14.0, fg)),
            );
        }

        side = side.child(
            col()
                .key("new-grp-card")
                .w_full()
                .padding(space::S2)
                .gap(space::S2)
                .radius(radius::MD)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(
                    row()
                        .w_full()
                        .gap(space::S1)
                        .child(
                            el()
                                .grow(1.0)
                                .h(28.0)
                                .px(space::S2)
                                .radius(radius::SM)
                                .fill(t.bg)
                                .border(1.0, ACCENT)
                                .center_y()
                                .child(
                                    text_input(&s.new_group_edit, type_::BODY)
                                        .key("new-grp-input")
                                        .w_full()
                                        .label("Tên nhóm")
                                        .placeholder("Tên nhóm mới…", t.text_secondary)
                                        .color(t.text)
                                        .on_edit(|s: &mut State| &mut s.new_group_edit),
                                ),
                        )
                        .child(btn("new-grp-save", "Tạo", true, t, |s, _| {
                            let name = s.new_group_edit.text.trim().to_owned();
                            if !name.is_empty() {
                                match s.backend.runner.create_group(&name) {
                                    Ok(created) => {
                                        let c = s.new_group_color.clone();
                                        let i = s.new_group_icon.clone();
                                        s.set_group_style(&created, Some(c), Some(i));
                                        s.groups = s.backend.runner.groups();
                                        s.selected_group = Some(created);
                                        s.new_group_edit = TextEdit::new("");
                                        s.new_group_open = false;
                                        s.set_status("Đã tạo nhóm mới.", false);
                                    }
                                    Err(e) => s.set_status(e, true),
                                }
                            }
                        })),
                )
                .child(color_row)
                .child(icon_row),
        );
    }

    side.child(
        list.scroll(ScrollSpec { stick_bottom: false })
            .grow(1.0)
            .min_h(0.0),
    )
}

fn record_pane(s: &State, t: tok::Theme) -> El {
    let Some(id) = s.selected_job else {
        return col()
            .key("empty-reader")
            .grow(1.0)
            .h_full()
            .center()
            .gap(space::S2)
            .child(text("Chọn một bản ghi bên trái hoặc kéo thả file âm thanh / .txt vào cửa sổ").font(type_::BODY).color(t.text_secondary));
    };
    let job = s.jobs.iter().find(|j| j.id == id);
    let title = job.map(job_display_name).unwrap_or_else(|| format!("Bản ghi #{id}"));

    let spot_tabs = tour_target_key(s) == Some("record-tabs");
    let tabs = row()
        .key("record-tabs")
        .w_full()
        .flex_wrap()
        .padding(if spot_tabs { space::S1 } else { 0.0 })
        .radius(radius::MD)
        .fill(if spot_tabs { TOUR_RING.alpha(0.14) } else { Color::TRANSPARENT })
        .border(if spot_tabs { 2.5 } else { 0.0 }, TOUR_RING)
        .items_center()
        .gap(space::S1)
        .child(itab_pill("rt-tr", Icon::FileText, "Bản chép", s.record_tab == RecordTab::Transcript, t, |s| s.record_tab = RecordTab::Transcript))
        .child(itab_pill("rt-ctx", Icon::Folder, "Ngữ cảnh", s.record_tab == RecordTab::Context, t, |s| s.record_tab = RecordTab::Context))
        .child(el().w(1.0).h(16.0).fill(t.card_border))
        .child(itab_pill("rt-clean", Icon::Sync, "Bản làm sạch", s.record_tab == RecordTab::AiClean, t, |s| s.record_tab = RecordTab::AiClean))
        .child(itab_pill("rt-note", Icon::Table, "Biên bản", s.record_tab == RecordTab::Note, t, |s| s.record_tab = RecordTab::Note))
        .child(itab_pill("rt-diag", Icon::Diagram, "Sơ đồ", s.record_tab == RecordTab::Diagram, t, |s| {
            s.record_tab = RecordTab::Diagram;
            if s.diagram_pixels.is_none() {
                s.rebuild_diagram_pixels();
            }
        }))
        .child(itab_pill("rt-chat", Icon::Summary, "Hỏi AI", s.record_tab == RecordTab::Chat, t, |s| {
            s.record_tab = RecordTab::Chat;
        }));

    let mut body = match s.record_tab {
        RecordTab::Transcript => transcript_tab(s, id, t),
        RecordTab::AiClean => ai_clean_tab(s, id, t),
        RecordTab::Note => note_tab(s, id, &title, t),
        RecordTab::Diagram => diagram_tab(s, id, &title, t),
        RecordTab::Chat => chat_tab(s, id, t),
        RecordTab::Context => context_tab(s, id, t),
    };
    if let Some(asr_core::Job { state: JobState::Failed { message }, .. }) = job {
        body = col().w_full().gap(space::S2)
            .child(row().key("job-failure-reason").w_full().padding(space::S2).gap(space::S2)
                .fill(t.card).border(1.0, ERR_RED)
                .child(text(format!("Không thể chép lời: {message}")).font(type_::BODY).color(t.text).wrap())
                .child(btn("job-failure-retry", "Thử lại", false, t, move |s, _| { s.backend.runner.retry(id); })))
            .child(body);
    }

    let header_bar = if s.rename_open {
        let save_rename = move |s: &mut State| {
            let next = s.rename_edit.text.trim().to_owned();
            if !next.is_empty() {
                match s.backend.runner.rename_job(id, &next) {
                    Ok(()) => {
                        s.jobs = s.backend.runner.jobs();
                        s.set_status("Đã tự động lưu tên bản ghi.", false);
                    }
                    Err(e) => s.set_status(e, true),
                }
            }
            s.rename_open = false;
        };
        let save_blur = save_rename;
        row()
            .w_full()
            .items_center()
            .gap(space::S2)
            .child(
                el()
                    .grow(1.0)
                    .h(32.0)
                    .px(space::S2)
                    .radius(radius::MD)
                    .fill(t.card)
                    .border(1.5, ACCENT)
                    .center_y()
                    .child(
                        text_input(&s.rename_edit, type_::BODY)
                            .key("rename-input")
                            .w_full()
                            .label("Tên bản ghi (Enter hoặc click ra ngoài để tự lưu)")
                            .placeholder("Nhập tên mới…", t.text_secondary)
                            .color(t.text)
                            .on_edit(|s: &mut State| &mut s.rename_edit)
                            .on_submit(move |s: &mut State, _| save_rename(s))
                            .on_focus_lost(move |s: &mut State, _| save_blur(s)),
                    ),
            )
    } else {
        let title_for_edit = title.clone();
        let mut hrow = row()
            .w_full()
            .items_center()
            .gap(space::S2)
            .child(
                row()
                    .key("rec-title-btn")
                    .role("button")
                    .label("Bấm để đổi tên")
                    .focusable(true)
                    .cursor(Cursor::Pointer)
                    .grow(1.0)
                    .min_w(0.0)
                    .px(space::S1)
                    .py(space::S1)
                    .radius(radius::SM)
                    .hover(t.hover)
                    .on_press_tx(move |s: &mut State, tx| {
                        s.rename_edit = TextEdit::new(title_for_edit.clone());
                        s.rename_open = true;
                        tx.focus("rename-input", true);
                    })
                    .child(
                        text(title.clone())
                            .font(type_::TITLE)
                            .color(t.text)
                            .truncate()
                            .min_w(0.0),
                    ),
            );
        if s.record_tab == RecordTab::Transcript {
            let has_tr = !s.transcript_text.trim().is_empty();
            hrow = hrow
                .child(action_ibtn(s, "hdr-copy", Icon::Copy, "Sao chép", true, !has_tr, t, |s, tx| {
                    tx.copy(s.transcript_text.clone());
                    s.btn_flash("hdr-copy", "✓ Đã sao chép", false);
                    s.set_status("Đã sao chép bản chép lời.", false);
                }))
                .child(action_ibtn(s, "hdr-rerun", Icon::Sync, "Chép lời lại", false, false, t, move |s, _| {
                    match s.backend.runner.rerun(id) {
                        Ok(new_id) => {
                            s.jobs = s.backend.runner.jobs();
                            s.btn_flash("hdr-rerun", "✓ Đã đưa vào hàng chờ", false);
                            s.set_status(format!("Đã đưa bản ghi #{new_id} vào hàng đợi chép lại."), false);
                        }
                        Err(e) => {
                            s.btn_flash("hdr-rerun", "✕ Lỗi", true);
                            s.set_status(e.to_string(), true);
                        }
                    }
                }))
                .child(action_ibtn(s, "hdr-reveal", Icon::Folder, "Mở thư mục", false, false, t, move |s, tx| {
                    if let Some(job) = s.jobs.iter().find(|j| j.id == id)
                        && let JobState::Done { ref txt, .. } = job.state
                    {
                        let _ = tx.reveal_path(txt);
                        s.btn_flash("hdr-reveal", "✓ Đã mở", false);
                    } else {
                        s.btn_flash("hdr-reveal", "Chưa có tệp", true);
                    }
                }));
        }
        hrow
    };

    col()
        .key("record-pane")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .px(space::S3)
        .pb(space::S3)
        .pt(36.0)
        .gap(space::S2)
        .child(header_bar)
        .child(tabs)
        .child(el().w_full().h(1.0).fill(t.card_border))
        .child(body.grow(1.0).min_h(0.0))
}

fn parse_timestamp_seconds(raw: &str) -> f64 {
    let parts: Vec<f64> = raw
        .trim()
        .split(':')
        .filter_map(|p| p.trim().parse::<f64>().ok())
        .collect();
    match parts.as_slice() {
        [h, m, s] => h * 3600.0 + m * 60.0 + s,
        [m, s] => m * 60.0 + s,
        [s] => *s,
        _ => 0.0,
    }
}

/// Finds the first `MM:SS` or `HH:MM:SS` timestamp inside arbitrary note text.
fn extract_first_timestamp(raw: &str) -> Option<(String, f64)> {
    let bytes = raw.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i].is_ascii_digit() {
            let mut j = i;
            let mut colons = 0;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b':') {
                if bytes[j] == b':' {
                    colons += 1;
                }
                j += 1;
            }
            if colons >= 1 && j - i >= 4 && j - i <= 8 {
                let tok = &raw[i..j];
                let parts: Vec<&str> = tok.split(':').collect();
                if (parts.len() == 2 || parts.len() == 3)
                    && parts.iter().all(|p| !p.is_empty() && p.len() <= 2)
                {
                    let secs = parse_timestamp_seconds(tok);
                    return Some((tok.to_owned(), secs));
                }
            }
        }
    }
    None
}

fn format_clock(seconds: f64) -> String {
    let total = seconds.max(0.0).floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn transcript_tab(s: &State, id: u64, t: tok::Theme) -> El {
    let current_sec = s
        .audio_player
        .as_ref()
        .filter(|_| s.audio_job_id == Some(id))
        .map(|p| p.time());
    let has_audio = s.audio_path.is_some();

    let tr_toolbar = row()
        .w_full()
        .flex_wrap()
        .gap(space::S2)
        .items_center()
        .child(action_ibtn(
            s,
            "tr-dict-clean",
            Icon::Sync,
            "Làm sạch bằng từ điển",
            false,
            s.transcript_text.trim().is_empty(),
            t,
            move |s, _| {
                let terms = s.backend.workspace.glossary();
                match s
                    .backend
                    .runner
                    .transcript(id)
                    .and_then(|tr| tr.write_cleaned_with_glossary(&terms))
                {
                    Ok(_) => {
                        s.btn_flash("tr-dict-clean", "✓ Đã làm sạch từ điển", false);
                        s.set_status("Đã xuất bản làm sạch bằng từ điển (không tốn AI).", false);
                    }
                    Err(e) => {
                        s.btn_flash("tr-dict-clean", "✕ Lỗi", true);
                        s.set_status(format!("Làm sạch từ điển lỗi: {e}"), true);
                    }
                }
            },
        ))
        .child(
            text("💡 Bấm vào dòng bất kỳ để sửa nội dung trực tiếp")
                .font(type_::LABEL)
                .color(t.text_secondary)
                .truncate(),
        );

    let mut content = col().w_full().selection_group(true).padding(space::S2).gap(space::S1);
    if let Some(bms) = s.bookmarks.get(&id)
        && !bms.is_empty()
    {
        let copy_all_bms: String = bms
            .iter()
            .map(|b| format!("[{}] {}", b.timestamp, b.excerpt))
            .collect::<Vec<_>>()
            .join("\n");
        let send_ctx_bms = copy_all_bms.clone();
        let mut bm_card = col()
            .key("tr-bookmarks")
            .w_full()
            .padding(space::S2)
            .gap(space::S1)
            .radius(radius::MD)
            .fill(Color { r: 0.961, g: 0.620, b: 0.043, a: 0.09 })
            .border(1.0, Color { r: 0.851, g: 0.467, b: 0.024, a: 0.4 })
            .child(
                row()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .gap(space::S1)
                    .child(
                        text(format!("★ Điểm đã đánh dấu ({})", bms.len()))
                            .font(type_::LABEL)
                            .color(Color { r: 0.851, g: 0.467, b: 0.024, a: 1.0 })
                            .grow(1.0),
                    )
                    .child(action_ibtn(s, "bm-copy-all", Icon::Copy, "Chép tất cả", false, false, t, move |s, tx| {
                        tx.copy(copy_all_bms.clone());
                        s.btn_flash("bm-copy-all", "✓ Đã chép", false);
                        s.set_status("Đã sao chép toàn bộ các điểm đánh dấu.", false);
                    }))
                    .child(action_btn(s, "bm-to-ctx", "Đưa vào Ngữ cảnh", true, false, t, move |s, _| {
                        let block = format!("\n\n[Điểm người dùng đánh dấu quan trọng — bắt buộc giữ lại]\n{send_ctx_bms}");
                        let mut next = s.context.notes.trim().to_owned();
                        if !next.contains(&send_ctx_bms) {
                            next.push_str(&block);
                            if let Ok(ctx) = s.backend.workspace.context_store().save_notes(id, next.trim()) {
                                s.context = ctx;
                                s.context_notes_edit = TextEdit::new(s.context.notes.clone());
                                s.note_use_context = true;
                            }
                        }
                        s.btn_flash("bm-to-ctx", "✓ Đã đưa vào Ngữ cảnh", false);
                        s.set_status("Đã đưa các điểm đánh dấu vào tab Ngữ cảnh để AI giữ lại khi tạo Biên bản & Sơ đồ.", false);
                    })),
            );
        for (bi, bm) in bms.iter().enumerate() {
            let bsec = bm.seconds;
            bm_card = bm_card.child(
                row()
                    .key(format!("bm-item-{bi}"))
                    .w_full()
                    .gap(space::S2)
                    .items_center()
                    .child(btn(format!("bm-go-{bi}"), format!("▶ {}", bm.timestamp), false, t, move |s, _| {
                        s.play_audio_at(id, bsec);
                    }))
                    .child(
                        text(if bm.note.is_empty() { bm.excerpt.clone() } else { format!("{} — {}", bm.note, bm.excerpt) })
                            .font(type_::BODY)
                            .color(t.text)
                            .grow(1.0)
                            .truncate()
                            .min_w(0.0),
                    )
                    .child(btn(format!("bm-del-{bi}"), "✕", false, t, move |s, _| {
                        s.remove_bookmark(id, bi);
                    })),
            );
        }
        content = content.child(bm_card);
    }
    if s.transcript_lines.is_empty() {
        content = content.child(
            text(if s.transcript_text.is_empty() {
                "Chưa có nội dung bản chép.".to_owned()
            } else {
                s.transcript_text.clone()
            })
            .font(type_::BODY)
            .color(t.text)
            .wrap()
            .selectable(true),
        );
    } else {
        for (idx, line) in s.transcript_lines.iter().enumerate() {
            let start_sec = parse_timestamp_seconds(&line.start);
            let next_sec = s
                .transcript_lines
                .get(idx + 1)
                .map(|n| parse_timestamp_seconds(&n.start))
                .unwrap_or(f64::MAX);
            let is_active = current_sec.is_some_and(|now| now >= start_sec && now < next_sec);
            let is_editing = s.tr_editing_line == Some(idx);
            let display_time = line.start.strip_prefix("00:").unwrap_or(&line.start).to_owned();

            let time_btn = if !display_time.is_empty() {
                row()
                    .key(format!("tl-time-{idx}"))
                    .role("button")
                    .label(format!("Nghe từ {display_time}"))
                    .focusable(true)
                    .cursor(Cursor::Pointer)
                    .w(72.0)
                    .h(26.0)
                    .px(space::S1)
                    .gap(space::S1)
                    .center()
                    .radius(radius::SM)
                    .fill(if is_active {
                        ACCENT
                    } else if s.dark_mode {
                        t.card
                    } else {
                        PAPER_LIGHT
                    })
                    .hover(if is_active { ACCENT } else { ACCENT.alpha(0.14) })
                    .on_press(move |s: &mut State| {
                        s.play_audio_at(id, start_sec);
                    })
                    .child(ico(Icon::PlaySm, 11.0, if is_active { WHITE } else { ACCENT }))
                    .child(
                        text(display_time.clone())
                            .font(type_::LABEL)
                            .color(if is_active { WHITE } else { ACCENT })
                            .nowrap(),
                    )
            } else {
                el().w(72.0)
            };

            let line_body = if is_editing {
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(space::S1)
                    .child(
                        col()
                            .w_full()
                            .min_h(44.0)
                            .padding(space::S2)
                            .radius(radius::SM)
                            .fill(t.card)
                            .border(1.5, ACCENT)
                            .child(
                                text_input(&s.tr_line_edit, type_::BODY)
                                    .key("tr-line-edit-input")
                                    .w_full()
                                    .label("Sửa dòng bản chép")
                                    .color(t.text)
                                    .wrap()
                                    .on_edit(|s: &mut State| &mut s.tr_line_edit),
                            ),
                    )
                    .child(
                        row()
                            .gap(space::S1)
                            .child(btn(format!("tl-save-{idx}"), "Lưu dòng", true, t, move |s, _| {
                                let next = s.tr_line_edit.text.clone();
                                match s
                                    .backend
                                    .runner
                                    .transcript(id)
                                    .and_then(|tr| tr.update_line(idx, &next))
                                {
                                    Ok(updated_text) => {
                                        s.transcript_text = updated_text;
                                        s.transcript_lines = asr_core::transcript::lines(&s.transcript_text);
                                        s.tr_editing_line = None;
                                        s.recompute_diagram_stale();
                                        s.set_status("Đã lưu thay đổi dòng bản chép.", false);
                                    }
                                    Err(e) => s.set_status(format!("Lưu dòng lỗi: {e}"), true),
                                }
                            }))
                            .child(btn(format!("tl-cancel-{idx}"), "Huỷ", false, t, |s, _| {
                                s.tr_editing_line = None;
                            })),
                    )
            } else {
                let raw_line_txt = line.text.clone();
                row()
                    .key(format!("tl-txt-{idx}"))
                    .grow(1.0)
                    .min_w(0.0)
                    .cursor(Cursor::Pointer)
                    .hover(t.hover)
                    .radius(radius::SM)
                    .on_press_tx(move |s: &mut State, tx| {
                        s.tr_editing_line = Some(idx);
                        s.tr_line_edit = TextEdit::new(raw_line_txt.clone());
                        tx.focus("tr-line-edit-input", true);
                    })
                    .child(
                        text(line.text.clone())
                            .font(type_::BODY)
                            .color(t.text)
                            .grow(1.0)
                            .min_w(0.0)
                            .wrap()
                            .selectable(true),
                    )
            };

            let bm_ts = if display_time.is_empty() { format!("#{}", idx + 1) } else { display_time.clone() };
            let bm_excerpt: String = line.text.chars().take(120).collect();
            let bm_idx = s
                .bookmarks
                .get(&id)
                .and_then(|v| v.iter().position(|b| b.timestamp == bm_ts));
            let is_bm = bm_idx.is_some();
            let line_col = col().grow(1.0).min_w(0.0).gap(space::S1).child(line_body);

            content = content.child(
                row()
                    .key(format!("tl-row-{idx}"))
                    .w_full()
                    .padding(space::S2)
                    .gap(space::S2)
                    .radius(radius::SM)
                    .fill(if is_active {
                        if s.dark_mode { ACCENT.alpha(0.14) } else { CARD_SELECTED_LIGHT }
                    } else if is_bm {
                        Color { r: 0.961, g: 0.620, b: 0.043, a: 0.08 }
                    } else {
                        Color::TRANSPARENT
                    })
                    .border(
                        1.0,
                        if is_active {
                            ACCENT.alpha(0.35)
                        } else if is_bm {
                            Color { r: 0.851, g: 0.467, b: 0.024, a: 0.45 }
                        } else {
                            Color::TRANSPARENT
                        },
                    )
                    .child(time_btn)
                    .child(line_col)
                    .child(icon_only_btn(format!("tl-cp-{idx}"), Icon::Copy, "Chép dòng này", false, t, {
                        let cp_txt = line.text.clone();
                        move |s, tx| {
                            tx.copy(cp_txt.clone());
                            s.set_status("Đã sao chép dòng bản chép.", false);
                        }
                    }))
                    .child(btn(format!("tl-bm-{idx}"), "★", is_bm, t, move |s, _| {
                        if let Some(bi) = bm_idx {
                            s.remove_bookmark(id, bi);
                        } else {
                            s.add_bookmark(id, bm_ts.clone(), start_sec, String::new(), bm_excerpt.clone());
                        }
                    })),
            );
        }
    }

    let mut out = col()
        .w_full()
        .h_full()
        .gap(space::S2)
        .child(tr_toolbar)
        .child(content.scroll(ScrollSpec { stick_bottom: false }).grow(1.0).min_h(0.0));

    if has_audio {
        let player_ref = s.audio_player.as_ref().filter(|_| s.audio_job_id == Some(id));
        let playing = player_ref.is_some_and(|p| p.is_playing());
        let cur = player_ref.map(|p| p.time()).unwrap_or(0.0);
        let dur = player_ref.and_then(|p| p.duration()).unwrap_or(0.0);
        let ratio = if dur > 0.0 { (cur / dur).clamp(0.0, 1.0) } else { 0.0 };

        let mut seek_bar = row()
            .grow(1.0)
            .h(6.0)
            .items_center()
            .radius(radius::SM)
            .fill(t.card_border);
        const SEGS: usize = 48;
        for seg in 0..SEGS {
            let frac = (seg as f64) / (SEGS as f64);
            let filled = frac <= ratio && dur > 0.0;
            seek_bar = seek_bar.child(
                el()
                    .key(format!("aud-seg-{seg}"))
                    .role("button")
                    .label(format!("Tua tới {}%", (frac * 100.0) as u32))
                    .cursor(Cursor::Pointer)
                    .grow(1.0)
                    .h(6.0)
                    .fill(if filled { ACCENT } else { t.card_border })
                    .on_press(move |s: &mut State| {
                        if s.ensure_audio_player(id)
                            && let Some(ref p) = s.audio_player
                            && let Some(d) = p.duration()
                        {
                            p.seek(d * frac);
                            if !p.is_playing() {
                                p.play();
                            }
                        }
                    }),
            );
        }

        let dock = row()
            .key("audio-player-dock")
            .w_full()
            .padding(space::S2)
            .gap(space::S2)
            .items_center()
            .radius(radius::MD)
            .fill(t.card)
            .border(1.0, t.card_border)
            .child(icon_only_btn(
                "aud-toggle",
                if playing { Icon::Pause } else { Icon::Play },
                if playing { "Tạm dừng" } else { "Phát âm thanh" },
                true,
                t,
                move |s, _| {
                    s.toggle_audio_play(id);
                },
            ))
            .child(
                text(format!(
                    "{} / {}",
                    format_clock(cur),
                    if dur > 0.0 { format_clock(dur) } else { "--:--".into() }
                ))
                .font(type_::LABEL)
                .color(t.text)
                .nowrap(),
            )
            .child(seek_bar)
            .child(btn("aud-rate", format!("{:.2}x", s.audio_rate).replace(".00", ""), false, t, |s, _| {
                s.cycle_audio_rate();
            }))
            .child(icon_only_btn(
                "aud-ext",
                Icon::Folder,
                "Mở thư mục chứa file âm thanh",
                false,
                t,
                move |s, tx| {
                    if let Some(ref p) = s.audio_path {
                        let _ = tx.reveal_path(p);
                    }
                },
            ));
        out = out.child(dock);
    }

    out
}

fn provider_dropdown_label(p: Option<Provider>) -> &'static str {
    match p {
        None => "AI: Tự động",
        Some(Provider::Claude) => "AI: Claude",
        Some(Provider::ChatGpt) => "AI: ChatGPT",
        Some(Provider::Gemini) => "AI: Gemini",
    }
}

fn trigger_ai_clean(s: &mut State, id: u64) {
    if s.is_btn_busy("ai-clean-run") {
        return;
    }
    let backend = s.backend.clone();
    let handle = s.handle.clone();
    let prov_override = s.ai_clean_provider;
    let local_cfg = s.local_llm.clone();
    s.btn_busy("ai-clean-run", "Đang làm sạch…");
    s.start_working("Đang gửi AI làm sạch bản chép…", 18);
    std::thread::spawn(move || {
        let res = (|| -> Result<(String, serde_json::Value), String> {
            let tr = backend.runner.transcript(id)?;
            let raw = tr.text()?;
            let (ctx_notes, ctx_atts) = backend
                .workspace
                .context_store()
                .load_ai_attachments(id)
                .unwrap_or_default();
            let proposal = if local_cfg.effective_mode() == crate::features::AiRoutingMode::Cloud {
                let provider = prov_override.unwrap_or_else(|| backend.active_provider());
                backend
                    .workspace
                    .propose_ai_clean(provider, &raw, &ctx_notes, &ctx_atts)
                    .map_err(|e| e.to_string())?
            } else {
                let terms = backend.workspace.glossary();
                let clients = crate::features::build_routing_clients(&backend, &local_cfg, prov_override);
                if clients.is_empty() {
                    return Err("Chưa cấu hình nguồn AI khả dụng trong Cài đặt → AI.".into());
                }
                let mut last_err = String::from("Không thể làm sạch bản chép.");
                let mut ok_prop = None;
                for (client, label) in clients {
                    match asr_core::clean::propose_ai_clean(&client, &raw, &terms, &ctx_notes, &ctx_atts) {
                        Ok(p) => {
                            ok_prop = Some(p);
                            break;
                        }
                        Err(e) => {
                            last_err = format!("{label}: {e}");
                        }
                    }
                }
                ok_prop.ok_or(last_err)?
            };
            let meta = serde_json::to_value(&proposal).unwrap_or_default();
            tr.write_ai_cleaned(&proposal.cleaned_text)?;
            tr.save_ai_clean_meta(&meta)?;
            Ok((proposal.cleaned_text, meta))
        })();
        if let Some(h) = handle {
            h.update(move |s, _| {
                s.stop_working();
                match res {
                    Ok((cleaned, meta)) => {
                        s.ai_clean_text = cleaned;
                        s.ai_clean_meta = Some(meta);
                        s.ai_clean_view_full = false;
                        s.recompute_diagram_stale();
                        s.btn_flash("ai-clean-run", "✓ Đã làm sạch", false);
                    }
                    Err(e) => {
                        s.btn_flash("ai-clean-run", "✕ Làm sạch lỗi", true);
                        s.set_status(format!("Làm sạch AI lỗi: {e}"), true);
                    }
                }
            });
        }
    });
}

fn ai_clean_tab(s: &State, id: u64, t: tok::Theme) -> El {
    let edits: Vec<&serde_json::Value> = s
        .ai_clean_meta
        .as_ref()
        .and_then(|m| m.get("edits"))
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().collect())
        .unwrap_or_default();
    let edit_count = edits.len();

    let has_cleaned = !s.ai_clean_text.trim().is_empty();
    let bar = row()
        .w_full()
        .flex_wrap()
        .gap(space::S2)
        .items_center()
        .child(action_ibtn(s, "ai-clean-run", Icon::Sync, "Làm sạch bằng AI", true, false, t, move |s, _| {
            trigger_ai_clean(s, id);
        }))
        .child(action_ibtn(
            s,
            "ac-prov-dd",
            Icon::ChevronDown,
            provider_dropdown_label(s.ai_clean_provider),
            s.ai_clean_prov_open,
            false,
            t,
            |s, _| s.ai_clean_prov_open = !s.ai_clean_prov_open,
        ))
        .child(action_ibtn(s, "ai-clean-copy", Icon::Copy, "Chép bản sạch", false, !has_cleaned, t, |s, tx| {
            if s.ai_clean_text.trim().is_empty() {
                s.btn_flash("ai-clean-copy", "Chưa có dữ liệu", true);
                return;
            }
            tx.copy(s.ai_clean_text.clone());
            s.btn_flash("ai-clean-copy", "✓ Đã chép", false);
            s.set_status("Đã sao chép bản làm sạch AI.", false);
        }))
        .child(el().w(1.0).h(18.0).fill(t.card_border))
        .child(tab_pill(
            "ac-mode-diff",
            "Đoạn sửa",
            !s.ai_clean_view_full,
            t,
            |s| s.ai_clean_view_full = false,
        ))
        .child(tab_pill(
            "ac-mode-full",
            "Toàn văn",
            s.ai_clean_view_full,
            t,
            |s| s.ai_clean_view_full = true,
        ));

    let mut body = col().w_full().padding(space::S2).gap(space::S2);
    if s.ai_clean_prov_open {
        body = body.child(
            row()
                .key("ac-prov-menu")
                .w_full()
                .padding(space::S2)
                .gap(space::S1)
                .items_center()
                .radius(radius::MD)
                .fill(t.card)
                .border(1.5, ACCENT)
                .child(text("Chọn AI:").font(type_::LABEL).color(t.text_secondary))
                .child(tab_pill("ac-p-def", "Tự động (Mặc định)", s.ai_clean_provider.is_none(), t, |s| {
                    s.ai_clean_provider = None;
                    s.ai_clean_prov_open = false;
                }))
                .child(tab_pill("ac-p-cl", "Claude", s.ai_clean_provider == Some(Provider::Claude), t, |s| {
                    s.ai_clean_provider = Some(Provider::Claude);
                    s.ai_clean_prov_open = false;
                }))
                .child(tab_pill("ac-p-gpt", "ChatGPT", s.ai_clean_provider == Some(Provider::ChatGpt), t, |s| {
                    s.ai_clean_provider = Some(Provider::ChatGpt);
                    s.ai_clean_prov_open = false;
                }))
                .child(tab_pill("ac-p-gem", "Gemini", s.ai_clean_provider == Some(Provider::Gemini), t, |s| {
                    s.ai_clean_provider = Some(Provider::Gemini);
                    s.ai_clean_prov_open = false;
                })),
        );
    }
    if s.is_btn_busy("ai-clean-run") {
        let elapsed_ms = s.working_started.map(|st| st.elapsed().as_millis() as u64).unwrap_or(0);
        body = body.child(crate::loader_anim::process_loader_card(
            "ac-loading-stage",
            crate::loader_anim::CLEAN_STAGES,
            elapsed_ms,
            None,
            s.dark_mode,
            t,
        ));
    } else if s.ai_clean_text.is_empty() && edits.is_empty() {
        body = body.child(
            text("Chưa có bản làm sạch AI. Bấm 'Làm sạch bằng AI' để rà soát và sửa lỗi chính tả, thuật ngữ.")
                .font(type_::BODY)
                .color(t.text_secondary)
                .wrap(),
        );
    } else if !s.ai_clean_view_full && !edits.is_empty() {
        let provider_label = s
            .ai_clean_meta
            .as_ref()
            .and_then(|m| m.get("providerName").or_else(|| m.get("provider")))
            .and_then(|v| v.as_str())
            .unwrap_or("AI");
        body = body
            .child(
                text(format!("Bản làm sạch đã lưu ({edit_count} đoạn sửa)"))
                    .font(type_::TITLE)
                    .color(t.text),
            )
            .child(
                text(format!("Nguồn xử lý: {provider_label}"))
                    .font(type_::LABEL)
                    .color(t.text_secondary),
            );
        for (idx, edit) in edits.iter().enumerate() {
            let time_raw = edit.get("time").and_then(|v| v.as_str()).unwrap_or("");
            let display_time = time_raw.strip_prefix("00:").unwrap_or(time_raw).to_owned();
            let reason = edit.get("reason").and_then(|v| v.as_str()).unwrap_or("").to_owned();
            let orig = edit.get("original").and_then(|v| v.as_str()).unwrap_or("").to_owned();
            let sugg = edit
                .get("suggested")
                .and_then(|v| v.as_str())
                .filter(|x| !x.is_empty())
                .unwrap_or("(đã loại bỏ)")
                .to_owned();
            let secs = parse_timestamp_seconds(time_raw);
            let has_time = !display_time.is_empty();

            let mut head = row().w_full().items_center().gap(space::S2);
            if has_time {
                head = head.child(
                    row()
                        .key(format!("ac-time-{idx}"))
                        .role("button")
                        .label(format!("Nghe lại {display_time}"))
                        .cursor(Cursor::Pointer)
                        .h(24.0)
                        .px(space::S2)
                        .gap(space::S1)
                        .center()
                        .radius(radius::SM)
                        .fill(if s.dark_mode { t.bg } else { PAPER_LIGHT })
                        .hover(ACCENT.alpha(0.16))
                        .on_press(move |s: &mut State| s.play_audio_at(id, secs))
                        .child(ico(Icon::PlaySm, 11.0, ACCENT))
                        .child(text(display_time).font(type_::LABEL).color(ACCENT).nowrap()),
                );
            }
            if !reason.is_empty() {
                head = head.child(
                    text(reason)
                        .font(type_::LABEL)
                        .color(t.text_secondary)
                        .grow(1.0)
                        .wrap(),
                );
            }

            let old_tag_color = if s.dark_mode {
                Color { r: 0.94, g: 0.56, b: 0.56, a: 1.0 }
            } else {
                Color { r: 0.62, g: 0.24, b: 0.24, a: 1.0 }
            };
            let new_tag_color = if s.dark_mode {
                Color { r: 0.52, g: 0.85, b: 0.64, a: 1.0 }
            } else {
                Color { r: 0.12, g: 0.44, b: 0.25, a: 1.0 }
            };

            let mut old_box = col()
                .w_full()
                .padding(space::S2)
                .gap(2.0)
                .radius(radius::SM)
                .fill(ERR_RED.alpha(if s.dark_mode { 0.09 } else { 0.045 }))
                .border(1.0, ERR_RED.alpha(if s.dark_mode { 0.24 } else { 0.18 }))
                .child(text("Bản gốc").font(type_::LABEL).color(old_tag_color))
                .child(text(orig).font(type_::BODY).color(t.text_secondary).wrap().selectable(true));
            if has_time {
                old_box = old_box
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut State| s.play_audio_at(id, secs));
            }

            let new_box = if s.ai_clean_editing_idx == Some(idx) {
                let prev_sugg = sugg.clone();
                col()
                    .w_full()
                    .padding(space::S2)
                    .gap(space::S1)
                    .radius(radius::SM)
                    .fill(t.bg)
                    .border(1.5, ACCENT)
                    .child(
                        col()
                            .w_full()
                            .min_h(44.0)
                            .child(
                                text_input(&s.ai_clean_line_edit, type_::BODY)
                                    .key("ac-line-edit-input")
                                    .w_full()
                                    .label("Sửa đoạn làm sạch")
                                    .color(t.text)
                                    .wrap()
                                    .on_edit(|s: &mut State| &mut s.ai_clean_line_edit),
                            ),
                    )
                    .child(
                        row()
                            .gap(space::S1)
                            .child(btn(format!("ac-save-{idx}"), "Lưu đoạn sửa", true, t, move |s, _| {
                                let next = s.ai_clean_line_edit.text.trim().to_owned();
                                if !prev_sugg.is_empty() && prev_sugg != "(đã loại bỏ)" {
                                    s.ai_clean_text = s.ai_clean_text.replacen(&prev_sugg, &next, 1);
                                }
                                if let Some(ref mut meta) = s.ai_clean_meta
                                    && let Some(arr) = meta.get_mut("edits").and_then(|v| v.as_array_mut())
                                    && let Some(item) = arr.get_mut(idx).and_then(|v| v.as_object_mut())
                                {
                                    item.insert("suggested".into(), serde_json::json!(next));
                                }
                                if let Ok(tr) = s.backend.runner.transcript(id) {
                                    let _ = tr.write_ai_cleaned(&s.ai_clean_text);
                                    if let Some(ref meta) = s.ai_clean_meta {
                                        let _ = tr.save_ai_clean_meta(meta);
                                    }
                                }
                                s.ai_clean_editing_idx = None;
                                s.recompute_diagram_stale();
                                s.set_status("Đã lưu chỉnh sửa bản làm sạch AI.", false);
                            }))
                            .child(btn(format!("ac-cancel-{idx}"), "Huỷ", false, t, |s, _| {
                                s.ai_clean_editing_idx = None;
                            })),
                    )
            } else {
                let edit_val = if sugg == "(đã loại bỏ)" { String::new() } else { sugg.clone() };
                col()
                    .w_full()
                    .padding(space::S2)
                    .gap(2.0)
                    .radius(radius::SM)
                    .cursor(Cursor::Pointer)
                    .fill(OK_GREEN.alpha(if s.dark_mode { 0.09 } else { 0.045 }))
                    .border(1.0, OK_GREEN.alpha(if s.dark_mode { 0.24 } else { 0.20 }))
                    .hover(OK_GREEN.alpha(if s.dark_mode { 0.14 } else { 0.09 }))
                    .on_press_tx(move |s: &mut State, tx| {
                        s.ai_clean_editing_idx = Some(idx);
                        s.ai_clean_line_edit = TextEdit::new(edit_val.clone());
                        tx.focus("ac-line-edit-input", true);
                    })
                    .child(text("Đã sửa · bấm để chỉnh").font(type_::LABEL).color(new_tag_color))
                    .child(text(sugg).font(type_::BODY).color(t.text).wrap().selectable(true))
            };

            body = body.child(
                col()
                    .key(format!("ac-edit-{idx}"))
                    .w_full()
                    .padding(space::S2)
                    .gap(space::S1)
                    .radius(radius::MD)
                    .fill(t.card)
                    .border(1.0, t.card_border)
                    .child(head)
                    .child(old_box)
                    .child(new_box),
            );
        }
    } else {
        let lines = asr_core::transcript::lines(&s.ai_clean_text);
        if lines.is_empty() {
            body = body.child(text(s.ai_clean_text.clone()).font(type_::BODY).color(t.text).wrap().selectable(true));
        } else {
            for (idx, line) in lines.iter().enumerate() {
                let display_time = line.start.strip_prefix("00:").unwrap_or(&line.start).to_owned();
                let secs = parse_timestamp_seconds(&line.start);
                body = body.child(
                    row()
                        .key(format!("ac-line-{idx}"))
                        .w_full()
                        .padding(space::S1)
                        .gap(space::S3)
                        .child(if !display_time.is_empty() {
                            row()
                                .cursor(Cursor::Pointer)
                                .w(72.0)
                                .h(26.0)
                                .px(space::S1)
                                .gap(space::S1)
                                .center()
                                .radius(radius::SM)
                                .fill(if s.dark_mode { t.card } else { PAPER_LIGHT })
                                .on_press(move |s: &mut State| s.play_audio_at(id, secs))
                                .child(ico(Icon::PlaySm, 11.0, ACCENT))
                                .child(text(display_time).font(type_::LABEL).color(ACCENT).nowrap())
                        } else {
                            el().w(72.0)
                        })
                        .child(text(line.text.clone()).font(type_::BODY).color(t.text).grow(1.0).min_w(0.0).wrap().selectable(true)),
                );
            }
        }
    }

    col()
        .w_full()
        .h_full()
        .gap(space::S2)
        .child(bar)
        .child(body.scroll(ScrollSpec { stick_bottom: false }).grow(1.0).min_h(0.0))
}

fn trigger_note_generate(s: &mut State, id: u64, mode_override: Option<crate::features::NoteOutputMode>) {
    let note_prov = s.note_provider;
    let note_prof = s.note_profile_id.clone();
    let note_use_ctx = s.note_use_context;
    let note_mode = mode_override.unwrap_or(s.note_output_mode);
    let note_lang = s.note_output_lang.clone();
    let local_llm_snap = s.local_llm.clone();

    if s.is_btn_busy("note-gen") {
        return;
    }
    let backend = s.backend.clone();
    let handle = s.handle.clone();
    let prov_override = note_prov;
    let prof_override = note_prof.clone();
    let use_ctx = note_use_ctx;
    let mode = note_mode;
    let lang = note_lang.clone();
    let local_cfg = local_llm_snap.clone();
    s.btn_busy("note-gen", "Đang tạo nội dung…");
    s.start_working(format!("Đang tạo {}…", mode.label()), 22);
    std::thread::spawn(move || {
        let res = (|| -> Result<serde_json::Value, String> {
            let tr = backend.runner.transcript(id)?;
            let source_text = tr
                .read_ai_cleaned()
                .ok()
                .flatten()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| tr.text().unwrap_or_default());
            let (ctx_notes, ctx_atts) = if use_ctx {
                backend
                    .workspace
                    .context_store()
                    .load_ai_attachments(id)
                    .unwrap_or_default()
            } else {
                (String::new(), Vec::new())
            };
            let val = if local_cfg.effective_mode() != crate::features::AiRoutingMode::Cloud
                || mode != crate::features::NoteOutputMode::Meeting
                || lang != "vi"
            {
                let clients = crate::features::build_routing_clients(&backend, &local_cfg, prov_override);
                if clients.is_empty() {
                    return Err("Chưa cấu hình nguồn AI khả dụng trong Cài đặt → AI.".into());
                }
                let mut last_err = String::from("Không tạo được biên bản.");
                let mut ok_val = None;
                for (client, label) in clients {
                    let attempt = if mode == crate::features::NoteOutputMode::Meeting && lang == "vi" {
                        let terms = backend.workspace.glossary();
                        let style = backend.workspace.ai_settings().summary_style;
                        let cols = backend.workspace.active_template_columns();
                        let prof_cfg = backend.workspace.summary_profiles();
                        let selected_prof_id = prof_override
                            .as_deref()
                            .unwrap_or(prof_cfg.active_id.as_str());
                        let prof_mode = if !prof_cfg.enabled && prof_override.is_none() {
                            asr_core::summary::SummaryProfileMode::Disabled
                        } else if selected_prof_id == "none" {
                            asr_core::summary::SummaryProfileMode::Disabled
                        } else if let Some(custom) = prof_cfg.custom.iter().find(|p| p.id == selected_prof_id) {
                            asr_core::summary::SummaryProfileMode::Custom {
                                name: custom.name.as_str(),
                                content: custom.content.as_str(),
                            }
                        } else {
                            asr_core::summary::SummaryProfileMode::BaOpenKit
                        };
                        asr_core::summary::summarize_with_context(
                            &client,
                            &source_text,
                            &terms,
                            style,
                            &cols,
                            prof_mode,
                            &ctx_notes,
                            &ctx_atts,
                        )
                        .map_err(|e| e.to_string())
                        .and_then(|d| serde_json::to_value(&d).map_err(|e| e.to_string()))
                    } else {
                        crate::features::generate_custom_mode_note(
                            &client,
                            mode,
                            &lang,
                            &source_text,
                            &ctx_notes,
                        )
                    };
                    match attempt {
                        Ok(v) => {
                            ok_val = Some(v);
                            break;
                        }
                        Err(e) => {
                            last_err = format!("{label}: {e}");
                        }
                    }
                }
                ok_val.ok_or(last_err)?
            } else {
                let provider = prov_override.unwrap_or_else(|| backend.active_provider());
                let draft = backend
                    .workspace
                    .summarize_with_context(
                        provider,
                        &source_text,
                        prof_override.as_deref(),
                        &ctx_notes,
                        &ctx_atts,
                    )
                    .map_err(|e| e.to_string())?;
                serde_json::to_value(&draft).map_err(|e| e.to_string())?
            };
            let html = note_value_to_email_html(&val);
            tr.save_note(&val, &html)?;
            Ok(val)
        })();
        if let Some(h) = handle {
            h.update(move |s, _| {
                s.stop_working();
                match res {
                    Ok(val) => {
                        s.note_json = Some(val);
                        s.refresh_tasks_and_insights();
                        s.btn_flash("note-gen", "✓ Đã tạo xong", false);
                        s.set_status("Đã tạo và lưu nội dung bản ghi.", false);
                    }
                    Err(e) => {
                        s.btn_flash("note-gen", "✕ Tạo lỗi", true);
                        s.set_status(format!("Tạo nội dung lỗi: {e}"), true);
                    }
                }
            });
        }
    });
}

fn note_tab(s: &State, id: u64, title: &str, t: tok::Theme) -> El {
    let title_owned = title.to_owned();
    let title_md = title.to_owned();
    let title_gn = title.to_owned();

    let has_note = s.note_json.is_some();
    let active_prof_label = s
        .note_profile_id
        .as_deref()
        .and_then(|pid| s.summary_profiles.custom.iter().find(|p| p.id == pid))
        .map(|p| format!("Hồ sơ: {}", p.name))
        .unwrap_or_else(|| "Hồ sơ: Mặc định".into());

    let lang_label = match s.note_output_lang.as_str() {
        "en" => "EN",
        "bilingual" => "VI–EN",
        _ => "VI",
    };
    let bar = row()
        .w_full()
        .flex_wrap()
        .gap(space::S1)
        .items_center()
        .child(action_btn(s, "note-gen", "Tạo biên bản AI", true, false, t, move |s, _| {
            trigger_note_generate(s, id, None);
        }))
        .child(action_ibtn(
            s,
            "note-mode-dd",
            Icon::ChevronDown,
            format!("Mẫu: {}", s.note_output_mode.label()),
            s.note_mode_open,
            false,
            t,
            |s, _| {
                s.note_mode_open = !s.note_mode_open;
                s.note_lang_open = false;
                s.note_prov_open = false;
                s.note_prof_open = false;
                s.note_export_open = false;
            },
        ))
        .child(action_ibtn(
            s,
            "note-lang-dd",
            Icon::ChevronDown,
            lang_label,
            s.note_lang_open,
            false,
            t,
            |s, _| {
                s.note_lang_open = !s.note_lang_open;
                s.note_mode_open = false;
                s.note_prov_open = false;
                s.note_prof_open = false;
                s.note_export_open = false;
            },
        ))
        .child(action_ibtn(
            s,
            "note-prov-dd",
            Icon::ChevronDown,
            if s.local_llm.enabled {
                "🔒 Local LLM"
            } else {
                provider_dropdown_label(s.note_provider)
            },
            s.note_prov_open,
            false,
            t,
            |s, _| {
                s.note_prov_open = !s.note_prov_open;
                s.note_mode_open = false;
                s.note_lang_open = false;
                s.note_prof_open = false;
                s.note_export_open = false;
            },
        ))
        .child(action_ibtn(
            s,
            "note-prof-dd",
            Icon::ChevronDown,
            &active_prof_label,
            s.note_prof_open,
            false,
            t,
            |s, _| {
                s.note_prof_open = !s.note_prof_open;
                s.note_prov_open = false;
                s.note_export_open = false;
            },
        ))
        .child(tab_pill(
            "np-ctx",
            if s.note_use_context { "✓ Ngữ cảnh" } else { "○ Ngữ cảnh" },
            s.note_use_context,
            t,
            |s| s.note_use_context = !s.note_use_context,
        ))
        .child(el().w(1.0).h(18.0).fill(t.card_border))
        .child(action_ibtn(
            s,
            "note-edit-toggle",
            Icon::Edit,
            if s.note_editing { "Đang sửa" } else { "Chỉnh sửa" },
            s.note_editing,
            !has_note,
            t,
            |s, _| {
                if s.note_editing {
                    s.note_editing = false;
                } else {
                    s.begin_note_edit();
                }
            },
        ))
        .child(action_ibtn(
            s,
            "note-sync-gl",
            Icon::Sync,
            "Từ điển",
            false,
            !has_note,
            t,
            move |s, _| {
                let Some(cur) = s.note_json.clone() else { return };
                let terms = s.backend.workspace.glossary();
                let res = asr_core::summary::sync_note_value_glossary(cur, &terms);
                let html = note_value_to_email_html(&res.draft);
                if let Ok(tr) = s.backend.runner.transcript(id) {
                    let _ = tr.save_note(&res.draft, &html);
                }
                s.note_json = Some(res.draft);
                s.btn_flash(
                    "note-sync-gl",
                    format!("✓ Đã sửa {} chỗ", res.replacements),
                    false,
                );
                s.set_status(
                    format!("Đã đồng bộ từ điển vào biên bản ({} lượt thay thế).", res.replacements),
                    false,
                );
            },
        ))
        .child(action_ibtn(
            s,
            "note-export-dd",
            Icon::ChevronDown,
            "Xuất",
            s.note_export_open || s.goodnotes.open,
            !has_note,
            t,
            |s, _| {
                s.note_export_open = !s.note_export_open;
                s.note_prov_open = false;
                s.note_prof_open = false;
            },
        ));

    let mut root = col().w_full().h_full().gap(space::S2).child(bar);

    if s.note_mode_open {
        let mut mmenu = row()
            .key("note-mode-menu")
            .w_full()
            .padding(space::S2)
            .gap(space::S1)
            .items_center()
            .radius(radius::MD)
            .fill(t.card)
            .border(1.5, ACCENT)
            .child(text("Loại đầu ra:").font(type_::LABEL).color(t.text_secondary));
        for m in crate::features::NoteOutputMode::ALL {
            mmenu = mmenu.child(tab_pill(
                match m {
                    crate::features::NoteOutputMode::Meeting => "nm-meet",
                    crate::features::NoteOutputMode::Lecture => "nm-lec",
                    crate::features::NoteOutputMode::Workshop => "nm-ws",
                    crate::features::NoteOutputMode::Interview => "nm-int",
                    crate::features::NoteOutputMode::SelfNote => "nm-self",
                },
                m.label(),
                s.note_output_mode == m,
                t,
                move |s| {
                    s.note_output_mode = m;
                    s.note_mode_open = false;
                },
            ));
        }
        root = root.child(mmenu);
    }

    if s.note_lang_open {
        root = root.child(
            row()
                .key("note-lang-menu")
                .w_full()
                .padding(space::S2)
                .gap(space::S1)
                .items_center()
                .radius(radius::MD)
                .fill(t.card)
                .border(1.5, ACCENT)
                .child(text("Ngôn ngữ đầu ra:").font(type_::LABEL).color(t.text_secondary))
                .child(tab_pill("nl-vi", "Tiếng Việt", s.note_output_lang == "vi", t, |s| {
                    s.note_output_lang = "vi".into();
                    s.note_lang_open = false;
                }))
                .child(tab_pill("nl-en", "English", s.note_output_lang == "en", t, |s| {
                    s.note_output_lang = "en".into();
                    s.note_lang_open = false;
                }))
                .child(tab_pill("nl-bi", "Song ngữ Việt–Anh", s.note_output_lang == "bilingual", t, |s| {
                    s.note_output_lang = "bilingual".into();
                    s.note_lang_open = false;
                })),
        );
    }

    if s.note_prov_open {
        root = root.child(
            row()
                .key("note-prov-menu")
                .w_full()
                .padding(space::S2)
                .gap(space::S1)
                .items_center()
                .radius(radius::MD)
                .fill(t.card)
                .border(1.5, ACCENT)
                .child(text("Chọn AI:").font(type_::LABEL).color(t.text_secondary))
                .child(tab_pill("np-def", "Tự động (Mặc định)", s.note_provider.is_none(), t, |s| {
                    s.note_provider = None;
                    s.note_prov_open = false;
                }))
                .child(tab_pill("np-cl", "Claude", s.note_provider == Some(Provider::Claude), t, |s| {
                    s.note_provider = Some(Provider::Claude);
                    s.note_prov_open = false;
                }))
                .child(tab_pill("np-gpt", "ChatGPT", s.note_provider == Some(Provider::ChatGpt), t, |s| {
                    s.note_provider = Some(Provider::ChatGpt);
                    s.note_prov_open = false;
                }))
                .child(tab_pill("np-gem", "Gemini", s.note_provider == Some(Provider::Gemini), t, |s| {
                    s.note_provider = Some(Provider::Gemini);
                    s.note_prov_open = false;
                })),
        );
    }

    if s.note_prof_open {
        let mut pmenu = row()
            .key("note-prof-menu")
            .w_full()
            .padding(space::S2)
            .gap(space::S1)
            .items_center()
            .radius(radius::MD)
            .fill(t.card)
            .border(1.5, ACCENT)
            .child(text("Hồ sơ:").font(type_::LABEL).color(t.text_secondary))
            .child(tab_pill("nprof-def", "Mặc định", s.note_profile_id.is_none(), t, |s| {
                s.note_profile_id = None;
                s.note_prof_open = false;
            }));
        for p in &s.summary_profiles.custom {
            let pid = p.id.clone();
            let active = s.note_profile_id.as_deref() == Some(p.id.as_str());
            pmenu = pmenu.child(btn(format!("nprof-{}", p.id), p.name.clone(), active, t, move |s, _| {
                s.note_profile_id = Some(pid.clone());
                s.note_prof_open = false;
            }));
        }
        root = root.child(pmenu);
    }

    if s.note_export_open {
        let menu = row()
            .key("note-export-menu")
            .w_full()
            .flex_wrap()
            .padding(space::S2)
            .gap(space::S2)
            .radius(radius::MD)
            .fill(t.card)
            .border(1.5, ACCENT)
            .child(ibtn("note-gn-toggle", Icon::FileText, "Goodnotes PDF…", s.goodnotes.open, t, |s, _| {
                s.goodnotes.open = !s.goodnotes.open;
                s.note_export_open = false;
            }))
            .child(action_ibtn(s, "note-copy-html", Icon::Copy, "Chép Email (HTML)", false, !has_note, t, |s, tx| {
                if let Some(ref note) = s.note_json {
                    let md = note_value_to_markdown("", note);
                    let html = note_value_to_email_html(note);
                    tx.copy_rich(ClipboardContent::new(md).with_html(html));
                    s.btn_flash("note-export-dd", "✓ Đã chép HTML", false);
                    s.set_status("Đã chép bảng HTML để dán vào email.", false);
                }
                s.note_export_open = false;
            }))
            .child(ibtn("note-xlsx", Icon::Table, "Excel (.xlsx)", false, t, move |s, tx| {
                s.note_export_open = false;
                let Some(note) = s.note_json.clone() else {
                    s.set_status("Chưa có biên bản để xuất.", true);
                    return;
                };
                let opts = FileDialogOptions {
                    title: "Xuất Excel (.xlsx)".into(),
                    file_name: Some("bien-ban.xlsx".into()),
                    filters: vec![("Excel".into(), vec!["xlsx".into()])],
                    ..Default::default()
                };
                tx.save_file(opts, move |s: &mut State, res, tx| {
                    if let Ok(Some(path)) = res {
                        let rows = note_value_to_meeting_rows(&note);
                        match s.backend.workspace.export_excel(&rows, &path) {
                            Ok(()) => {
                                s.btn_flash("note-export-dd", "✓ Đã xuất Excel", false);
                                s.set_status("Đã xuất Excel (.xlsx).", false);
                                let _ = tx.reveal_path(&path);
                            }
                            Err(e) => {
                                s.btn_flash("note-export-dd", "✕ Xuất lỗi", true);
                                s.set_status(format!("Xuất Excel lỗi: {e}"), true);
                            }
                        }
                    }
                });
            }))
            .child(ibtn("note-docx", Icon::FileText, "Word (.docx)", false, t, move |s, tx| {
                s.note_export_open = false;
                let Some(note) = s.note_json.clone() else {
                    s.set_status("Chưa có biên bản để xuất.", true);
                    return;
                };
                let title_w = title_owned.clone();
                let opts = FileDialogOptions {
                    title: "Xuất Word (.docx)".into(),
                    file_name: Some("bien-ban.docx".into()),
                    filters: vec![("Word".into(), vec!["docx".into()])],
                    ..Default::default()
                };
                tx.save_file(opts, move |s: &mut State, res, tx| {
                    if let Ok(Some(path)) = res {
                        let rows = note_value_to_meeting_rows(&note);
                        let greeting = strip_html_tags(note.get("greeting").and_then(|v| v.as_str()).unwrap_or(""));
                        let intro = strip_html_tags(note.get("intro").and_then(|v| v.as_str()).unwrap_or(""));
                        match s.backend.workspace.export_docx(&title_w, &greeting, &intro, &rows, &path) {
                            Ok(()) => {
                                s.btn_flash("note-export-dd", "✓ Đã xuất Word", false);
                                s.set_status("Đã xuất Word (.docx).", false);
                                let _ = tx.reveal_path(&path);
                            }
                            Err(e) => {
                                s.btn_flash("note-export-dd", "✕ Xuất lỗi", true);
                                s.set_status(format!("Xuất Word lỗi: {e}"), true);
                            }
                        }
                    }
                });
            }))
            .child(ibtn("note-md", Icon::Summary, "Markdown (.md)", false, t, move |s, tx| {
                s.note_export_open = false;
                let Some(note) = s.note_json.clone() else {
                    s.set_status("Chưa có biên bản để xuất.", true);
                    return;
                };
                let md = note_value_to_markdown(&title_md, &note);
                let opts = FileDialogOptions {
                    title: "Xuất Markdown (.md)".into(),
                    file_name: Some("bien-ban.md".into()),
                    filters: vec![("Markdown".into(), vec!["md".into()])],
                    ..Default::default()
                };
                tx.save_file(opts, move |s: &mut State, res, tx| {
                    if let Ok(Some(path)) = res {
                        match std::fs::write(&path, md.as_bytes()) {
                            Ok(()) => {
                                s.btn_flash("note-export-dd", "✓ Đã xuất MD", false);
                                s.set_status("Đã xuất Markdown (.md).", false);
                                let _ = tx.reveal_path(&path);
                            }
                            Err(e) => {
                                s.btn_flash("note-export-dd", "✕ Xuất lỗi", true);
                                s.set_status(format!("Xuất Markdown lỗi: {e}"), true);
                            }
                        }
                    }
                });
            }));
        root = root.child(menu);
    }

    if s.goodnotes.open {
        let mut tpl_cards = row().w_full().gap(space::S2);
        for (tpl_id, tpl_name, tpl_desc, px) in &s.goodnotes_previews {
            let api_id = match *tpl_id {
                "meeting" => "meeting_notes",
                "product" => "product_planning",
                "graph" => "graph_paper",
                other => other,
            };
            let active = s.goodnotes.template == api_id;
            let set_id = api_id.to_owned();
            tpl_cards = tpl_cards.child(
                col()
                    .key(format!("gn-card-{tpl_id}"))
                    .role("button")
                    .label(*tpl_name)
                    .focusable(true)
                    .cursor(Cursor::Pointer)
                    .grow(1.0)
                    .min_w(0.0)
                    .padding(space::S2)
                    .gap(space::S1)
                    .items_center()
                    .radius(radius::MD)
                    .fill(if active {
                        if s.dark_mode { CARD_SELECTED_DARK } else { CARD_SELECTED_LIGHT }
                    } else {
                        t.bg
                    })
                    .border(if active { 2.0 } else { 1.0 }, if active { ACCENT } else { t.card_border })
                    .on_press(move |s: &mut State| s.goodnotes.template = set_id.clone())
                    .child(el().w(68.0).h(88.0).radius(radius::SM).pixels_fit(px, SurfaceFit::Fit))
                    .child(text(*tpl_name).font(type_::LABEL).color(if active { ACCENT } else { t.text }).truncate())
                    .child(text(*tpl_desc).font(type_::LABEL).color(t.text_secondary).truncate()),
            );
        }
        let tpl_row = tpl_cards;
        let size_row = row()
            .gap(space::S1)
            .child(tab_pill("gn-a4", "A4", s.goodnotes.page_size == "a4", t, |s| s.goodnotes.page_size = "a4".into()))
            .child(tab_pill("gn-ipad11", "iPad 11\"", s.goodnotes.page_size == "ipad_11", t, |s| s.goodnotes.page_size = "ipad_11".into()))
            .child(tab_pill("gn-ipad13", "iPad 13\"", s.goodnotes.page_size == "ipad_13", t, |s| s.goodnotes.page_size = "ipad_13".into()))
            .child(tab_pill("gn-a5", "A5", s.goodnotes.page_size == "a5", t, |s| s.goodnotes.page_size = "a5".into()))
            .child(tab_pill("gn-orient", if s.goodnotes.orientation == "portrait" { "Dọc" } else { "Ngang" }, true, t, |s| {
                s.goodnotes.orientation = if s.goodnotes.orientation == "portrait" { "landscape".into() } else { "portrait".into() };
            }));
        let opt_row = row()
            .gap(space::S1)
            .child(tab_pill("gn-diag", if s.goodnotes.include_diagram { "✓ Kèm sơ đồ" } else { "○ Kèm sơ đồ" }, s.goodnotes.include_diagram, t, |s| s.goodnotes.include_diagram = !s.goodnotes.include_diagram))
            .child(tab_pill("gn-imgs", if s.goodnotes.include_context_images { "✓ Kèm ảnh slide" } else { "○ Kèm ảnh slide" }, s.goodnotes.include_context_images, t, |s| s.goodnotes.include_context_images = !s.goodnotes.include_context_images))
            .child(tab_pill("gn-icloud", if s.goodnotes.sync_to_icloud { "✓ Đồng bộ iCloud" } else { "○ Đồng bộ iCloud" }, s.goodnotes.sync_to_icloud, t, |s| s.goodnotes.sync_to_icloud = !s.goodnotes.sync_to_icloud))
            .child(tab_pill("gn-blank", if s.goodnotes.blank_template { "✓ Template rỗng" } else { "○ Template rỗng" }, s.goodnotes.blank_template, t, |s| s.goodnotes.blank_template = !s.goodnotes.blank_template))
            .child(action_btn(s, "gn-export-go", "Xuất PDF…", true, false, t, move |s, tx| {
                if s.is_btn_busy("gn-export-go") {
                    return;
                }
                let opts_gn = GoodnotesPdfOptions {
                    title: title_gn.clone(),
                    template: s.goodnotes.template.clone(),
                    page_size: s.goodnotes.page_size.clone(),
                    orientation: s.goodnotes.orientation.clone(),
                    include_diagram: s.goodnotes.include_diagram,
                    diagram_template: s.goodnotes.diagram_template.clone(),
                    blank_template: s.goodnotes.blank_template,
                    include_context_images: s.goodnotes.include_context_images,
                    sync_to_icloud: s.goodnotes.sync_to_icloud,
                };
                let dlg = FileDialogOptions {
                    title: "Lưu PDF Goodnotes".into(),
                    file_name: Some(format!("{}_{}.pdf", opts_gn.template, opts_gn.page_size)),
                    filters: vec![("PDF".into(), vec!["pdf".into()])],
                    ..Default::default()
                };
                tx.save_file(dlg, move |s: &mut State, res, _| {
                    if let Ok(Some(path)) = res {
                        let backend = s.backend.clone();
                        let handle = s.handle.clone();
                        let job_id = if opts_gn.blank_template { None } else { Some(id) };
                        s.btn_busy("gn-export-go", "Đang xuất PDF…");
                        s.working_msg = Some("Đang xuất PDF Goodnotes…".into());
                        std::thread::spawn(move || {
                            let out = backend.export_goodnotes_pdf(job_id, &opts_gn, &path);
                            if let Some(h) = handle {
                                h.update(move |s, tx| {
                                    s.working_msg = None;
                                    match out {
                                        Ok(r) => {
                                            let msg = if r.icloud_path.is_some() {
                                                "Đã xuất PDF Goodnotes & đồng bộ sang iCloud Drive."
                                            } else {
                                                "Đã xuất PDF Goodnotes."
                                            };
                                            s.btn_flash("gn-export-go", "✓ Đã xuất PDF", false);
                                            s.set_status(msg, false);
                                            let _ = tx.reveal_path(&r.pdf_path);
                                        }
                                        Err(e) => {
                                            s.btn_flash("gn-export-go", "✕ Xuất PDF lỗi", true);
                                            s.set_status(format!("Xuất PDF lỗi: {e}"), true);
                                        }
                                    }
                                });
                            }
                        });
                    }
                });
            }));
        root = root.child(
            col()
                .key("gn-panel")
                .w_full()
                .padding(space::S2)
                .gap(space::S1)
                .radius(radius::MD)
                .fill(t.card)
                .border(1.0, ACCENT)
                .child(tpl_row)
                .child(size_row)
                .child(opt_row),
        );
    }

    let note_body = if s.is_btn_busy("note-gen") {
        let elapsed_ms = s.working_started.map(|st| st.elapsed().as_millis() as u64).unwrap_or(0);
        col().w_full().padding(space::S2).child(crate::loader_anim::process_loader_card(
            "note-loading-stage",
            crate::loader_anim::NOTE_STAGES,
            elapsed_ms,
            Some(&active_prof_label),
            s.dark_mode,
            t,
        ))
    } else if s.note_editing {
        let mut editor = col().w_full().padding(space::S2).gap(space::S3);
        editor = editor
            .child(
                row()
                    .w_full()
                    .gap(space::S2)
                    .child(action_btn(s, "note-save-edit", "Lưu biên bản", true, false, t, |s, _| {
                        s.save_note_edit();
                        s.btn_flash("note-edit-toggle", "✓ Đã lưu", false);
                    }))
                    .child(btn("note-cancel-edit", "Huỷ", false, t, |s, _| {
                        s.note_editing = false;
                    }))
                    .child(btn("note-add-row", "+ Thêm dòng", false, t, |s, _| {
                        s.note_rows_edit.push((
                            TextEdit::new(""),
                            TextEdit::new(""),
                            TextEdit::new(""),
                        ));
                    }))
                    .child(
                        text("Hỗ trợ **in đậm** và [tên link](https://...) khi chép Email HTML")
                            .font(type_::LABEL)
                            .color(t.text_secondary)
                            .truncate(),
                    ),
            )
            .child(text("Tóm tắt chung").font(type_::LABEL).color(t.text_secondary))
            .child(
                col()
                    .w_full()
                    .min_h(84.0)
                    .padding(space::S2)
                    .radius(radius::MD)
                    .fill(t.card)
                    .border(1.0, t.card_border)
                    .child(
                        text_input(&s.note_summary_edit, type_::BODY)
                            .key("note-sum-ed")
                            .w_full()
                            .label("Tóm tắt")
                            .placeholder("Nhập tóm tắt cuộc họp…", t.text_secondary)
                            .color(t.text)
                            .wrap()
                            .on_edit(|s: &mut State| &mut s.note_summary_edit),
                    ),
            )
            .child(text("Thảo luận chính (mỗi dòng 1 ý)").font(type_::LABEL).color(t.text_secondary))
            .child(
                col()
                    .w_full()
                    .min_h(110.0)
                    .padding(space::S2)
                    .radius(radius::MD)
                    .fill(t.card)
                    .border(1.0, t.card_border)
                    .child(
                        text_input(&s.note_discussion_edit, type_::BODY)
                            .key("note-disc-ed")
                            .w_full()
                            .label("Thảo luận chính")
                            .placeholder("Mỗi dòng là một điểm thảo luận…", t.text_secondary)
                            .color(t.text)
                            .wrap()
                            .on_edit(|s: &mut State| &mut s.note_discussion_edit),
                    ),
            )
            .child(text("Bảng nội dung thống nhất").font(type_::LABEL).color(t.text_secondary));

        for (i, (topic_ed, content_ed, note_ed)) in s.note_rows_edit.iter().enumerate() {
            editor = editor.child(
                col()
                    .key(format!("note-row-ed-{i}"))
                    .w_full()
                    .padding(space::S2)
                    .gap(space::S1)
                    .radius(radius::MD)
                    .fill(t.card)
                    .border(1.0, t.card_border)
                    .child(
                        row()
                            .w_full()
                            .gap(space::S2)
                            .items_center()
                            .child(
                                el()
                                    .grow(1.0)
                                    .h(30.0)
                                    .px(space::S2)
                                    .radius(radius::SM)
                                    .fill(t.bg)
                                    .border(1.0, t.card_border)
                                    .center_y()
                                    .child(
                                        text_input(topic_ed, type_::LABEL)
                                            .key(format!("nr-t-{i}"))
                                            .w_full()
                                            .label("Chủ đề")
                                            .placeholder("Chủ đề…", t.text_secondary)
                                            .color(t.text)
                                            .on_edit(move |s: &mut State| &mut s.note_rows_edit[i].0),
                                    ),
                            )
                            .child(btn(format!("nr-del-{i}"), "Xoá", false, t, move |s, _| {
                                if i < s.note_rows_edit.len() {
                                    s.note_rows_edit.remove(i);
                                }
                            })),
                    )
                    .child(
                        col()
                            .w_full()
                            .min_h(72.0)
                            .padding(space::S2)
                            .radius(radius::SM)
                            .fill(t.bg)
                            .border(1.0, t.card_border)
                            .child(
                                text_input(content_ed, type_::BODY)
                                    .key(format!("nr-c-{i}"))
                                    .w_full()
                                    .label("Nội dung")
                                    .placeholder("Nội dung chi tiết…", t.text_secondary)
                                    .color(t.text)
                                    .wrap()
                                    .on_edit(move |s: &mut State| &mut s.note_rows_edit[i].1),
                            ),
                    )
                    .child(
                        el()
                            .w_full()
                            .h(30.0)
                            .px(space::S2)
                            .radius(radius::SM)
                            .fill(t.bg)
                            .border(1.0, t.card_border)
                            .center_y()
                            .child(
                                text_input(note_ed, type_::LABEL)
                                    .key(format!("nr-n-{i}"))
                                    .w_full()
                                    .label("Ghi chú")
                                    .placeholder("Ghi chú / nguồn slide…", t.text_secondary)
                                    .color(t.text_secondary)
                                    .on_edit(move |s: &mut State| &mut s.note_rows_edit[i].2),
                            ),
                    ),
            );
        }
        editor = editor
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(space::S2)
                    .child(text("Action Items").font(type_::LABEL).color(t.text_secondary).grow(1.0))
                    .child(btn("note-add-act", "+ Thêm việc cần làm", false, t, |s, _| {
                        s.note_actions_edit.push(TextEdit::new(""));
                    })),
            );
        for (i, act_ed) in s.note_actions_edit.iter().enumerate() {
            editor = editor.child(
                row()
                    .key(format!("nact-ed-{i}"))
                    .w_full()
                    .gap(space::S2)
                    .items_center()
                    .child(
                        el().grow(1.0).h(30.0).px(space::S2).radius(radius::SM).fill(t.card).border(1.0, t.card_border).center_y()
                            .child(text_input(act_ed, type_::BODY).key(format!("nact-in-{i}")).w_full().label("Việc cần làm").placeholder("Mô tả đầu việc & người phụ trách…", t.text_secondary).color(t.text).on_edit(move |s: &mut State| &mut s.note_actions_edit[i])),
                    )
                    .child(btn(format!("nact-del-{i}"), "Xoá", false, t, move |s, _| {
                        if i < s.note_actions_edit.len() {
                            s.note_actions_edit.remove(i);
                        }
                    })),
            );
        }
        editor = editor.child(
            row()
                .w_full()
                .items_center()
                .gap(space::S2)
                .child(text("Điểm chờ xác nhận").font(type_::LABEL).color(t.text_secondary).grow(1.0))
                .child(btn("note-add-pend", "+ Thêm điểm chờ", false, t, |s, _| {
                    s.note_pending_edit.push((TextEdit::new(""), TextEdit::new("")));
                })),
        );
        for (i, (pt_ed, pr_ed)) in s.note_pending_edit.iter().enumerate() {
            editor = editor.child(
                row()
                    .key(format!("npend-ed-{i}"))
                    .w_full()
                    .gap(space::S2)
                    .items_center()
                    .child(
                        el().w(200.0).h(30.0).px(space::S2).radius(radius::SM).fill(t.card).border(1.0, t.card_border).center_y()
                            .child(text_input(pt_ed, type_::LABEL).key(format!("npend-t-{i}")).w_full().label("Hạng mục").placeholder("Hạng mục…", t.text_secondary).color(t.text).on_edit(move |s: &mut State| &mut s.note_pending_edit[i].0)),
                    )
                    .child(
                        el().grow(1.0).h(30.0).px(space::S2).radius(radius::SM).fill(t.card).border(1.0, t.card_border).center_y()
                            .child(text_input(pr_ed, type_::BODY).key(format!("npend-r-{i}")).w_full().label("Lý do chờ").placeholder("Lý do cần xác nhận…", t.text_secondary).color(t.text).on_edit(move |s: &mut State| &mut s.note_pending_edit[i].1)),
                    )
                    .child(btn(format!("npend-del-{i}"), "Xoá", false, t, move |s, _| {
                        if i < s.note_pending_edit.len() {
                            s.note_pending_edit.remove(i);
                        }
                    })),
            );
        }
        editor
    } else if let Some(ref note) = s.note_json {
        let profile_id = note
            .get("profileId")
            .and_then(|v| v.as_str())
            .or(s.note_profile_id.as_deref())
            .unwrap_or("recording-meeting");
        let (lbl_title, lbl_detail, lbl_note, lbl_disc, lbl_actions, lbl_pending) = match profile_id {
            "recording-interview" => (
                "Chủ đề",
                "Thông tin và quan điểm",
                "Trích dẫn / ghi chú",
                "Điểm nổi bật trong buổi phỏng vấn",
                "Câu hỏi tiếp theo",
                "Cần xác minh",
            ),
            "recording-self-note" => (
                "Ý chính",
                "Nội dung",
                "Điều cần nhớ",
                "Ý tưởng và ghi nhớ",
                "Việc bản thân cần làm",
                "Cần tìm hiểu",
            ),
            "recording-lecture" => (
                "Khái niệm",
                "Diễn giải",
                "Ví dụ / ghi chú",
                "Ghi chú bài giảng",
                "Việc ôn tập",
                "Cần làm rõ",
            ),
            _ => (
                "Hạng mục",
                "Nội dung thống nhất",
                "Ghi chú",
                "Nội dung trao đổi chính",
                "Việc cần làm",
                "Cần xác nhận",
            ),
        };
        let mut sheet = col().w_full().selection_group(true).padding(space::S2).gap(space::S3);
        let has_audio = s.audio_path.is_some();
        let greeting = strip_html_tags(note.get("greeting").and_then(|v| v.as_str()).unwrap_or(""));
        let intro = strip_html_tags(note.get("intro").and_then(|v| v.as_str()).unwrap_or(""));
        if !greeting.is_empty() || !intro.is_empty() {
            let mut gcard = col()
                .w_full()
                .padding(space::S3)
                .gap(space::S1)
                .radius(radius::MD)
                .fill(t.card)
                .border(1.0, t.card_border);
            if !greeting.is_empty() {
                gcard = gcard.child(text(greeting).font(type_::LABEL).color(t.text).wrap().selectable(true));
            }
            if !intro.is_empty() {
                gcard = gcard.child(text(intro).font(type_::BODY).color(t.text_secondary).wrap().selectable(true));
            }
            sheet = sheet.child(gcard);
        }
        let summary = note.get("summary").and_then(|v| v.as_str()).unwrap_or("").trim();
        if !summary.is_empty() {
            sheet = sheet.child(
                col()
                    .w_full()
                    .padding(space::S3)
                    .gap(space::S1)
                    .radius(radius::MD)
                    .fill(t.card)
                    .border(1.0, t.card_border)
                    .child(text("Tóm tắt chung").font(type_::LABEL).color(ACCENT))
                    .child(text(summary.to_owned()).font(type_::BODY).color(t.text).wrap().selectable(true)),
            );
        }
        if let Some(disc) = note.get("discussion").and_then(|v| v.as_array())
            && !disc.is_empty()
        {
            let mut dcard = col()
                .w_full()
                .padding(space::S3)
                .gap(space::S1)
                .radius(radius::MD)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(text(lbl_disc).font(type_::LABEL).color(ACCENT));
            for (idx, item) in disc.iter().enumerate() {
                if let Some(line) = item.as_str() {
                    let clean = strip_html_tags(line);
                    dcard = dcard.child(
                        text(format!("• {clean}"))
                            .key(format!("ndisc-{idx}"))
                            .font(type_::BODY)
                            .color(t.text)
                            .wrap()
                            .selectable(true),
                    );
                }
            }
            sheet = sheet.child(dcard);
        }
        let raw_rows = note
            .get("rows")
            .or_else(|| note.get("items"))
            .and_then(|v| v.as_array());
        let rows = note_value_to_meeting_rows(note);
        if !rows.is_empty() {
            let mut table = col()
                .w_full()
                .radius(radius::MD)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(
                    row()
                        .w_full()
                        .padding(space::S2)
                        .gap(space::S2)
                        .fill(if s.dark_mode { t.bg } else { PAPER_LIGHT })
                        .child(text("STT").font(type_::LABEL).color(t.text_secondary).w(32.0))
                        .child(text(lbl_title).font(type_::LABEL).color(t.text_secondary).w(140.0))
                        .child(text(lbl_detail).font(type_::LABEL).color(t.text_secondary).grow(1.0).min_w(0.0))
                        .child(text(lbl_note).font(type_::LABEL).color(t.text_secondary).w(160.0)),
                );
            for (idx, r) in rows.iter().enumerate() {
                let row_bg = if idx % 2 == 1 && !s.dark_mode {
                    Color { r: 0.973, g: 0.980, b: 0.988, a: 1.0 }
                } else {
                    t.card
                };
                let mut ev_list: Vec<(String, String, f64)> = raw_rows
                    .and_then(|arr| arr.get(idx))
                    .and_then(|v| v.get("evidence"))
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|ev| {
                                let t_str = ev.get("time").and_then(|v| v.as_str())?.trim().to_owned();
                                let q_str = ev.get("quote").and_then(|v| v.as_str()).unwrap_or("").trim().to_owned();
                                let secs = ev.get("seconds").and_then(|v| v.as_f64()).unwrap_or_else(|| parse_timestamp_seconds(&t_str));
                                (!t_str.is_empty()).then_some((t_str, q_str, secs))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if ev_list.is_empty()
                    && let Some((ts_lbl, ts_sec)) =
                        extract_first_timestamp(&r.note).or_else(|| extract_first_timestamp(&r.agreed))
                {
                    ev_list.push((ts_lbl, String::new(), ts_sec));
                }

                // Match context slide / attachment references (e.g. "IMG_1528") in note or agreed text
                let ref_haystack = format!("{} {}", r.note, r.agreed).to_lowercase();
                let mut matched_atts: Vec<(String, std::path::PathBuf)> = s
                    .context
                    .attachments
                    .iter()
                    .filter(|att| {
                        let stem = std::path::Path::new(&att.name)
                            .file_stem()
                            .and_then(|x| x.to_str())
                            .unwrap_or(&att.name)
                            .to_lowercase();
                        stem.len() >= 3 && ref_haystack.contains(&stem)
                    })
                    .map(|att| {
                        let stem = std::path::Path::new(&att.name)
                            .file_stem()
                            .and_then(|x| x.to_str())
                            .unwrap_or(&att.name)
                            .to_owned();
                        let path = s
                            .backend
                            .workspace
                            .context_store()
                            .attachment_path(id, &att.stored_file);
                        (stem, path)
                    })
                    .collect();
                if matched_atts.is_empty()
                    && let Ok(ctx_dirs) = std::fs::read_dir(s.backend.data_dir.join("contexts"))
                {
                    for entry in ctx_dirs.flatten() {
                        let files_dir = entry.path().join("files");
                        if let Ok(files) = std::fs::read_dir(&files_dir) {
                            for f in files.flatten() {
                                let p = f.path();
                                let fname = p.file_stem().and_then(|x| x.to_str()).unwrap_or("");
                                // Strip "<ts>-<n>_" prefix if present (e.g. "1796691566696-1_IMG_1528")
                                let clean_stem = fname
                                    .split_once('_')
                                    .filter(|(pre, _)| pre.chars().all(|c| c.is_ascii_digit() || c == '-'))
                                    .map(|(_, rest)| rest)
                                    .unwrap_or(fname);
                                if clean_stem.len() >= 3
                                    && ref_haystack.contains(&clean_stem.to_lowercase())
                                    && !matched_atts.iter().any(|(s, _)| s.eq_ignore_ascii_case(clean_stem))
                                {
                                    matched_atts.push((clean_stem.to_owned(), p));
                                }
                            }
                        }
                    }
                }

                let ev_open = s.note_open_evidence == Some(idx);
                let mut note_cell = col().w(160.0).gap(4.0).child(
                    text(r.note.clone()).font(type_::LABEL).color(t.text_secondary).wrap().selectable(true),
                );
                if !ev_list.is_empty() || !matched_atts.is_empty() {
                    let mut pills = row().w_full().flex_wrap().gap(4.0);
                    for (eidx, (ts_lbl, _, ts_sec)) in ev_list.iter().enumerate() {
                        let sec_copy = *ts_sec;
                        let lbl_copy = ts_lbl.clone();
                        pills = pills.child(
                            row()
                                .key(format!("nrow-ts-{idx}-{eidx}"))
                                .role("button")
                                .label(format!("Xem bằng chứng {lbl_copy}"))
                                .cursor(Cursor::Pointer)
                                .h(22.0)
                                .px(6.0)
                                .gap(4.0)
                                .items_center()
                                .radius(radius::SM)
                                .fill(if ev_open { ACCENT } else { ACCENT.alpha(0.12) })
                                .hover(if ev_open { ACCENT.alpha(0.88) } else { ACCENT.alpha(0.22) })
                                .on_press(move |s: &mut State| {
                                    s.note_open_evidence = if s.note_open_evidence == Some(idx) {
                                        None
                                    } else {
                                        Some(idx)
                                    };
                                    if s.audio_path.is_some() {
                                        s.play_audio_at(id, sec_copy);
                                    }
                                })
                                .child(ico(Icon::PlaySm, 10.0, if ev_open { WHITE } else { ACCENT }))
                                .child(
                                    text(lbl_copy)
                                        .font(type_::LABEL)
                                        .color(if ev_open { WHITE } else { ACCENT })
                                        .nowrap(),
                                ),
                        );
                    }
                    for (aidx, (stem, att_path)) in matched_atts.iter().enumerate() {
                        let p_open = att_path.clone();
                        let stem_lbl = stem.clone();
                        let stem_msg = stem.clone();
                        pills = pills.child(
                            row()
                                .key(format!("nrow-att-{idx}-{aidx}"))
                                .role("button")
                                .label(format!("Mở tệp {stem_lbl}"))
                                .cursor(Cursor::Pointer)
                                .h(22.0)
                                .px(6.0)
                                .gap(4.0)
                                .items_center()
                                .radius(radius::SM)
                                .fill(Color { r: 0.086, g: 0.639, b: 0.290, a: 0.12 })
                                .hover(Color { r: 0.086, g: 0.639, b: 0.290, a: 0.22 })
                                .on_press_tx(move |s: &mut State, tx| {
                                    let _ = tx.open_path(&p_open);
                                    s.set_status(format!("Đã mở tệp bằng chứng {stem_msg}."), false);
                                })
                                .child(ico(Icon::Folder, 10.0, OK_GREEN))
                                .child(text(stem_lbl).font(type_::LABEL).color(OK_GREEN).nowrap()),
                        );
                    }
                    note_cell = note_cell.child(pills);
                }
                table = table.child(
                    row()
                        .key(format!("nrow-{idx}"))
                        .w_full()
                        .padding(space::S2)
                        .gap(space::S2)
                        .fill(row_bg)
                        .border(1.0, t.card_border)
                        .child(text(format!("{}", idx + 1)).font(type_::LABEL).color(t.text_secondary).w(32.0))
                        .child(text(r.title.clone()).font(type_::LABEL).color(t.text).w(140.0).wrap().selectable(true))
                        .child(text(r.agreed.clone()).font(type_::BODY).color(t.text).grow(1.0).min_w(0.0).wrap().selectable(true))
                        .child(note_cell),
                );
                if ev_open {
                    let mut ev_box = col()
                        .key(format!("nrow-evbox-{idx}"))
                        .w_full()
                        .padding(space::S2)
                        .gap(space::S1)
                        .fill(if s.dark_mode { ACCENT.alpha(0.10) } else { Color { r: 0.945, g: 0.969, b: 1.0, a: 1.0 } })
                        .border(1.0, ACCENT.alpha(0.4))
                        .child(
                            row()
                                .w_full()
                                .items_center()
                                .gap(space::S2)
                                .child(text("Bằng chứng trích dẫn từ bản ghi").font(type_::LABEL).color(ACCENT).grow(1.0))
                                .child(btn(format!("nrow-ev-tr-{idx}"), "Mở Bản chép", false, t, |s, _| {
                                    s.record_tab = RecordTab::Transcript;
                                }))
                                .child(btn(format!("nrow-ev-close-{idx}"), "Đóng", false, t, |s, _| {
                                    s.note_open_evidence = None;
                                })),
                        );
                    for (eidx, (ts_lbl, quote, ts_sec)) in ev_list.iter().enumerate() {
                        let matched_line = s
                            .transcript_lines
                            .iter()
                            .filter(|l| !l.start.is_empty())
                            .min_by(|a, b| {
                                let da = (parse_timestamp_seconds(&a.start) - *ts_sec).abs();
                                let db = (parse_timestamp_seconds(&b.start) - *ts_sec).abs();
                                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                            })
                            .map(|l| format!("[{}] {}", l.start, l.text));
                        let mut item_col = col().key(format!("ev-it-{idx}-{eidx}")).w_full().gap(2.0);
                        if !quote.is_empty() {
                            item_col = item_col.child(
                                text(format!("{ts_lbl} · “{quote}”"))
                                    .font(type_::LABEL)
                                    .color(t.text)
                                    .wrap()
                                    .selectable(true),
                            );
                        }
                        if let Some(ctx_line) = matched_line {
                            item_col = item_col.child(
                                text(ctx_line)
                                    .font(type_::BODY)
                                    .color(t.text_secondary)
                                    .wrap()
                                    .selectable(true),
                            );
                        }
                        ev_box = ev_box.child(item_col);
                    }
                    table = table.child(ev_box);
                }
            }
            sheet = sheet.child(table);
        }
        if let Some(actions) = note.get("actions").and_then(|v| v.as_array())
            && !actions.is_empty()
        {
            let mut acard = col()
                .w_full()
                .padding(space::S3)
                .gap(space::S2)
                .radius(radius::MD)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(text(format!("{lbl_actions} ({})", actions.len())).font(type_::LABEL).color(ACCENT));
            for (idx, a) in actions.iter().enumerate() {
                let task = strip_html_tags(a.get("task").and_then(|v| v.as_str()).unwrap_or(""));
                let owner = a.get("owner").and_then(|v| v.as_str()).unwrap_or("").trim();
                let due = a
                    .get("deadline")
                    .or_else(|| a.get("due"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                let done = a.get("done").and_then(|v| v.as_bool()).unwrap_or(false);
                let mut full = task;
                if !owner.is_empty() {
                    full.push_str(&format!(" · @{owner}"));
                }
                if !due.is_empty() {
                    full.push_str(&format!(" (Hạn: {due})"));
                }
                let act_ev = a
                    .get("evidence")
                    .and_then(|v| v.as_array())
                    .and_then(|arr| arr.first())
                    .and_then(|ev| {
                        let t_str = ev.get("time").and_then(|v| v.as_str())?.trim().to_owned();
                        let secs = ev.get("seconds").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        (!t_str.is_empty()).then_some((t_str, secs))
                    })
                    .or_else(|| extract_first_timestamp(&full));
                let mut arow = row()
                    .key(format!("nact-{idx}"))
                    .w_full()
                    .gap(space::S2)
                    .items_center()
                    .child(
                        row()
                            .key(format!("nact-chk-{idx}"))
                            .role("checkbox")
                            .label("Đánh dấu hoàn thành")
                            .cursor(Cursor::Pointer)
                            .size(20.0, 20.0)
                            .center()
                            .radius(radius::SM)
                            .fill(if done { OK_GREEN } else { t.bg })
                            .border(1.5, if done { OK_GREEN } else { BORDER_STRONG })
                            .on_press(move |s: &mut State| s.toggle_note_action(idx))
                            .child(text(if done { "✓" } else { "" }).font(type_::LABEL).color(WHITE)),
                    )
                    .child(
                        text(full.clone())
                            .font(type_::BODY)
                            .color(if done { t.text_secondary } else { t.text })
                            .grow(1.0)
                            .min_w(0.0)
                            .wrap()
                            .selectable(true),
                    );
                if has_audio
                    && let Some((ts_lbl, ts_sec)) = act_ev
                {
                    arow = arow.child(
                        row()
                            .key(format!("nact-ts-{idx}"))
                            .role("button")
                            .label(format!("Nghe từ {ts_lbl}"))
                            .cursor(Cursor::Pointer)
                            .h(22.0)
                            .px(space::S1)
                            .gap(4.0)
                            .items_center()
                            .radius(radius::SM)
                            .fill(ACCENT.alpha(0.12))
                            .on_press(move |s: &mut State| s.play_audio_at(id, ts_sec))
                            .child(ico(Icon::PlaySm, 10.0, ACCENT))
                            .child(text(ts_lbl).font(type_::LABEL).color(ACCENT).nowrap()),
                    );
                }
                acard = acard.child(arow);
            }
            sheet = sheet.child(acard);
        }
        if let Some(pending) = note.get("pending").and_then(|v| v.as_array())
            && !pending.is_empty()
        {
            let mut pcard = col()
                .w_full()
                .padding(space::S3)
                .gap(space::S2)
                .radius(radius::MD)
                .fill(Color { r: 0.961, g: 0.620, b: 0.043, a: 0.10 })
                .border(1.0, Color { r: 0.851, g: 0.467, b: 0.024, a: 0.5 })
                .child(
                    text(format!("{lbl_pending} ({})", pending.len()))
                        .font(type_::LABEL)
                        .color(Color { r: 0.851, g: 0.467, b: 0.024, a: 1.0 }),
                );
            for (idx, p) in pending.iter().enumerate() {
                let pt = strip_html_tags(
                    p.get("row")
                        .and_then(|r| r.get("title"))
                        .and_then(|v| v.as_str())
                        .or_else(|| p.get("title").and_then(|v| v.as_str()))
                        .unwrap_or(""),
                );
                let pr = strip_html_tags(p.get("reason").and_then(|v| v.as_str()).unwrap_or(""));
                pcard = pcard.child(
                    col()
                        .key(format!("npend-{idx}"))
                        .w_full()
                        .gap(2.0)
                        .child(text(format!("• {pt}")).font(type_::LABEL).color(t.text).wrap())
                        .child(text(pr).font(type_::BODY).color(t.text_secondary).wrap()),
                );
            }
            sheet = sheet.child(pcard);
        }
        if rows.is_empty() && summary.is_empty() {
            let md = note_value_to_markdown(title, note);
            sheet = sheet.child(text(md).font(type_::BODY).color(t.text).wrap());
        }
        sheet
    } else {
        col().w_full().padding(space::S2).child(
            text("Chưa có biên bản. Bấm 'Tạo biên bản AI' để tóm tắt bản ghi này.")
                .font(type_::BODY)
                .color(t.text_secondary)
                .wrap(),
        )
    };
    let mut note_out = root.child(note_body.scroll(ScrollSpec { stick_bottom: false }).grow(1.0).min_h(0.0));
    if s.audio_path.is_some()
        && let Some(ref p) = s.audio_player
        && s.audio_job_id == Some(id)
    {
        let playing = p.is_playing();
        let cur = p.time();
        let dur = p.duration().unwrap_or(0.0);
        note_out = note_out.child(
            row()
                .key("note-audio-bar")
                .w_full()
                .h(40.0)
                .px(space::S3)
                .gap(space::S2)
                .items_center()
                .radius(radius::MD)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(icon_only_btn(
                    "naud-toggle",
                    if playing { Icon::Pause } else { Icon::PlaySm },
                    if playing { "Tạm dừng" } else { "Phát" },
                    playing,
                    t,
                    move |s, _| s.toggle_audio_play(id),
                ))
                .child(
                    text(format!("{} / {}", format_clock(cur), format_clock(dur)))
                        .font(type_::LABEL)
                        .color(t.text_secondary)
                        .grow(1.0),
                )
                .child(btn("naud-rate", format!("{:.2}x", s.audio_rate).replace(".00", ""), false, t, |s, _| {
                    s.cycle_audio_rate();
                })),
        );
    }
    note_out
}

fn trigger_diagram_generate(s: &mut State, id: u64, force: bool) {
    if s.is_btn_busy("diag-gen") {
        return;
    }
    let strategy = s.diagram_strategy.clone();
    let umode = s.diagram_uncertainty_mode.clone();
    let source = s.diagram_source.clone();
    let key = diagram_ui::variant_cache_key(&strategy, &umode, &source);

    // Activate cached variant immediately if not forcing regeneration
    if !force
        && let Some(cached) = s.diagram_variants.get(&key).cloned()
    {
        let payload = diagram_ui::build_persist_payload(
            &cached,
            &s.diagram_variants,
            &strategy,
            &umode,
            &source,
        );
        if let Ok(tr) = s.backend.runner.transcript(id) {
            let _ = tr.save_diagram(&payload);
        }
        s.diagram_json = Some(cached.clone());
        s.diagram_initial = Some(cached);
        s.diagram_editing_node = None;
        s.diagram_focus_node = None;
        s.recompute_diagram_stale();
        s.rebuild_diagram_pixels();
        s.btn_flash("diag-gen", "✓ Đã chuyển sơ đồ", false);
        s.set_status(
            format!("Đã chuyển sang biến thể: {}", diagram_ui::strategy_label(&strategy)),
            false,
        );
        return;
    }

    let backend = s.backend.clone();
    let handle = s.handle.clone();
    let variants_snap = s.diagram_variants.clone();
    let local_cfg = s.local_llm.clone();
    s.btn_busy("diag-gen", "Đang tạo sơ đồ…");
    s.start_working(
        format!(
            "Đang vẽ sơ đồ ({}) từ {}…",
            diagram_ui::strategy_label(&strategy),
            if source == "cleaned" { "bản làm sạch" } else { "bản gốc" }
        ),
        25,
    );
    std::thread::spawn(move || {
        let res = (|| -> Result<serde_json::Value, String> {
            let tr = backend.runner.transcript(id)?;
            let text = if source == "cleaned" {
                tr.read_ai_cleaned()
                    .ok()
                    .flatten()
                    .filter(|x| !x.trim().is_empty())
                    .unwrap_or_else(|| tr.text().unwrap_or_default())
            } else {
                tr.text().unwrap_or_default()
            };
            let mut diag = if local_cfg.effective_mode() == crate::features::AiRoutingMode::Cloud {
                backend
                    .workspace
                    .generate_diagram_with_options_and_force(
                        &text,
                        Some(&strategy),
                        Some(&umode),
                        force,
                    )
                    .map_err(|e| e.to_string())?
            } else {
                let terms = backend.workspace.glossary();
                let clients = crate::features::build_routing_clients(&backend, &local_cfg, None);
                if clients.is_empty() {
                    return Err("Chưa cấu hình nguồn AI khả dụng trong Cài đặt → AI.".into());
                }
                let mut last_err = String::from("Không tạo được sơ đồ.");
                let mut ok_diag = None;
                for (client, label) in clients {
                    match asr_core::diagram::generate_with_examples(
                        &client,
                        &label,
                        &text,
                        Some(&strategy),
                        Some(&umode),
                        &terms,
                        &[],
                    ) {
                        Ok(d) => {
                            ok_diag = Some(d);
                            break;
                        }
                        Err(e) => {
                            last_err = format!("{label}: {e}");
                        }
                    }
                }
                ok_diag.ok_or(last_err)?
            };
            diag.transcript_hash = Some(asr_core::diagram::transcript_fingerprint(&text));
            let val = serde_json::to_value(&diag).map_err(|e| e.to_string())?;
            let payload =
                diagram_ui::build_persist_payload(&val, &variants_snap, &strategy, &umode, &source);
            tr.save_diagram(&payload)?;
            Ok(val)
        })();
        if let Some(h) = handle {
            h.update(move |s, _| {
                s.stop_working();
                match res {
                    Ok(val) => {
                        let k = diagram_ui::variant_cache_key(&strategy, &umode, &source);
                        s.diagram_variants.insert(k, val.clone());
                        s.diagram_json = Some(val.clone());
                        s.diagram_initial = Some(val);
                        s.diagram_editing_node = None;
                        s.diagram_focus_node = None;
                        s.recompute_diagram_stale();
                        s.rebuild_diagram_pixels();
                        s.btn_flash("diag-gen", "✓ Đã tạo sơ đồ", false);
                        s.set_status("Đã tạo và lưu sơ đồ.", false);
                    }
                    Err(e) => {
                        s.btn_flash("diag-gen", "✕ Tạo sơ đồ lỗi", true);
                        s.set_status(format!("Tạo sơ đồ lỗi: {e}"), true);
                    }
                }
            });
        }
    });
}

fn diagram_tab(s: &State, id: u64, title: &str, t: tok::Theme) -> El {
    let title_svg = title.to_owned();
    let has_diagram = s.diagram_json.is_some();
    let has_cleaned = !s.ai_clean_text.trim().is_empty();
    let strat_lbl = diagram_ui::strategy_label(&s.diagram_strategy);
    let umode_lbl = diagram_ui::uncertainty_label(&s.diagram_uncertainty_mode);

    let bar = row()
        .w_full()
        .flex_wrap()
        .gap(space::S1)
        .items_center()
        .child(if has_diagram {
            action_btn(s, "diag-export-png-main", "Xuất PNG", true, false, t, |s, tx| {
                export_diagram_fmt(s, tx, "png");
            })
        } else {
            action_btn(s, "diag-gen", "Tạo sơ đồ AI", true, false, t, move |s, _| {
                trigger_diagram_generate(s, id, false);
            })
        })
        .child(action_ibtn(
            s,
            "diag-strat-btn",
            Icon::Diagram,
            format!("Kiểu: {strat_lbl}"),
            s.diagram_strategy_open,
            false,
            t,
            |s, tx| {
                s.diagram_strategy_open = !s.diagram_strategy_open;
                s.diagram_uncertainty_open = false;
                s.diagram_export_open = false;
                if s.diagram_strategy_open {
                    tx.focus("diag-strat-search", true);
                }
            },
        ))
        .child(action_ibtn(
            s,
            "diag-unc-btn",
            Icon::Edit,
            format!("Cần xác nhận: {umode_lbl}"),
            s.diagram_uncertainty_open,
            false,
            t,
            |s, _| {
                s.diagram_uncertainty_open = !s.diagram_uncertainty_open;
                s.diagram_strategy_open = false;
                s.diagram_export_open = false;
            },
        ))
        .child(action_ibtn(
            s,
            "diag-src-toggle",
            Icon::FileText,
            if s.diagram_source == "cleaned" { "Nguồn: Làm sạch" } else { "Nguồn: Bản gốc" },
            s.diagram_source == "cleaned",
            !has_cleaned && s.diagram_source != "cleaned",
            t,
            move |s, _| {
                s.diagram_source = if s.diagram_source == "cleaned" {
                    "raw".into()
                } else {
                    "cleaned".into()
                };
                trigger_diagram_generate(s, id, false);
            },
        ))
        .child(action_ibtn(
            s,
            "diag-export-dd",
            Icon::ChevronDown,
            "Xuất sơ đồ",
            s.diagram_export_open,
            !has_diagram,
            t,
            |s, _| {
                s.diagram_export_open = !s.diagram_export_open;
                s.diagram_strategy_open = false;
                s.diagram_uncertainty_open = false;
            },
        ))
        .child(action_ibtn(
            s,
            "diag-regen",
            Icon::Sync,
            if has_diagram { "Tạo lại" } else { "Tạo sơ đồ" },
            false,
            !has_diagram,
            t,
            move |s, _| trigger_diagram_generate(s, id, has_diagram),
        ));

    let mut content = col().w_full().padding(space::S2).gap(space::S3);

    // Stale transcript banner
    if s.diagram_stale && has_diagram {
        content = content.child(
            row()
                .key("diag-stale-banner")
                .w_full()
                .padding(space::S2)
                .gap(space::S2)
                .items_center()
                .radius(radius::MD)
                .fill(Color { r: 0.961, g: 0.620, b: 0.043, a: 0.14 })
                .border(1.0, Color { r: 0.851, g: 0.467, b: 0.024, a: 0.7 })
                .child(
                    text("⚠ Nội dung bản chép đã thay đổi so với lúc vẽ sơ đồ này.")
                        .font(type_::LABEL)
                        .color(t.text)
                        .grow(1.0),
                )
                .child(btn("diag-regen-stale", "Vẽ lại theo bản mới", true, t, move |s, _| {
                    trigger_diagram_generate(s, id, true);
                })),
        );
    }

    // 24-strategy gallery panel with live search + SVG preview illustrations
    if s.diagram_strategy_open {
        let q = s.diagram_strategy_search.text.trim().to_lowercase();
        let mut search_bar = row()
            .w(260.0)
            .h(30.0)
            .px(space::S2)
            .gap(space::S1)
            .items_center()
            .radius(radius::SM)
            .fill(t.bg)
            .border(1.0, t.card_border)
            .child(ico(Icon::Search, 14.0, t.text_secondary))
            .child(
                text_input(&s.diagram_strategy_search, type_::BODY)
                    .key("diag-strat-search")
                    .grow(1.0)
                    .min_w(0.0)
                    .label("Tìm loại biểu đồ")
                    .placeholder("Tìm loại biểu đồ…", t.text_secondary)
                    .color(t.text)
                    .on_edit(|s: &mut State| &mut s.diagram_strategy_search),
            );
        if !q.is_empty() {
            search_bar = search_bar.child(btn("diag-strat-q-clr", "✕", false, t, |s, _| {
                s.diagram_strategy_search = TextEdit::new("");
            }));
        }

        let mut panel = col()
            .key("diag-strategy-panel")
            .w_full()
            .padding(space::S3)
            .gap(space::S2)
            .radius(radius::MD)
            .fill(t.card)
            .border(1.5, ACCENT)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(space::S2)
                    .child(text("Chọn loại biểu đồ (24 dạng · ● = đã vẽ sẵn)").font(type_::LABEL).color(ACCENT).grow(1.0))
                    .child(search_bar)
                    .child(btn("diag-strat-close", "Đóng", false, t, |s, _| s.diagram_strategy_open = false)),
            );

        let mut total_matches = 0usize;
        for grp in diagram_ui::STRATEGY_GROUPS {
            let items: Vec<&diagram_ui::DiagramStrategy> = diagram_ui::DIAGRAM_STRATEGIES
                .iter()
                .filter(|st| {
                    st.group == *grp
                        && (q.is_empty()
                            || st.label.to_lowercase().contains(&q)
                            || st.desc.to_lowercase().contains(&q)
                            || st.group.to_lowercase().contains(&q)
                            || st.id.to_lowercase().contains(&q))
                })
                .collect();
            if items.is_empty() {
                continue;
            }
            total_matches += items.len();
            panel = panel.child(text(*grp).font(type_::LABEL).color(t.text_secondary));
            for chunk in items.chunks(4) {
                let mut r = row().w_full().gap(space::S2);
                for st in chunk {
                    let active = s.diagram_strategy == st.id;
                    let cached = s.diagram_variants.contains_key(&diagram_ui::variant_cache_key(
                        st.id,
                        &s.diagram_uncertainty_mode,
                        &s.diagram_source,
                    ));
                    let sid = st.id.to_owned();
                    let mut card = col()
                        .key(format!("ds-{}", st.id))
                        .role("button")
                        .label(st.label)
                        .focusable(true)
                        .cursor(Cursor::Pointer)
                        .grow(1.0)
                        .min_w(0.0)
                        .padding(space::S2)
                        .gap(space::S1)
                        .radius(radius::SM)
                        .fill(if active { ACCENT.alpha(0.12) } else { t.bg })
                        .border(if active { 1.5 } else { 1.0 }, if active { ACCENT } else { t.card_border })
                        .hover(t.hover)
                        .press(ACCENT.alpha(0.20))
                        .on_press(move |s: &mut State| {
                            s.diagram_strategy = sid.clone();
                            s.diagram_strategy_open = false;
                            trigger_diagram_generate(s, id, false);
                        });
                    if let Some(px) = s.diagram_strategy_previews.get(st.id) {
                        card = card.child(
                            row()
                                .w_full()
                                .h(54.0)
                                .center()
                                .radius(radius::SM)
                                .fill(if s.diagram_dark || s.dark_mode {
                            Color { r: 0.094, g: 0.094, b: 0.106, a: 1.0 }
                        } else {
                            DIAGRAM_PAPER_LIGHT
                        })
                                .border(1.0, t.card_border.alpha(0.6))
                                .child(el().w(72.0).h(48.0).pixels_fit(px, SurfaceFit::Fit)),
                        );
                    }
                    card = card
                        .child(
                            text(if cached { format!("● {}", st.label) } else { st.label.to_owned() })
                                .font(type_::LABEL)
                                .color(if active { ACCENT } else { t.text })
                                .truncate(),
                        )
                        .child(text(st.desc).font(type_::LABEL).color(t.text_secondary).wrap());
                    r = r.child(card);
                }
                panel = panel.child(r);
            }
        }
        if total_matches == 0 {
            panel = panel.child(
                text("Không tìm thấy loại biểu đồ phù hợp với từ khoá.")
                    .font(type_::BODY)
                    .color(t.text_secondary),
            );
        }
        content = content.child(panel);
    }

    // 4-mode uncertainty picker panel with SVG preview illustrations
    if s.diagram_uncertainty_open {
        let mut upanel = col()
            .key("diag-unc-panel")
            .w_full()
            .padding(space::S3)
            .gap(space::S2)
            .radius(radius::MD)
            .fill(t.card)
            .border(1.5, ACCENT)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .child(text("Chế độ vẽ mục Cần xác nhận").font(type_::LABEL).color(ACCENT).grow(1.0))
                    .child(btn("diag-unc-close", "Đóng", false, t, |s, _| s.diagram_uncertainty_open = false)),
            );
        let mut urow = row().w_full().gap(space::S2);
        for m in diagram_ui::UNCERTAINTY_MODES {
            let active = s.diagram_uncertainty_mode == m.id;
            let mid = m.id.to_owned();
            let mut ucard = col()
                .key(format!("dum-{}", m.id))
                .role("button")
                .label(m.label)
                .focusable(true)
                .cursor(Cursor::Pointer)
                .grow(1.0)
                .min_w(0.0)
                .padding(space::S2)
                .gap(space::S1)
                .radius(radius::SM)
                .fill(if active { ACCENT.alpha(0.12) } else { t.bg })
                .border(if active { 1.5 } else { 1.0 }, if active { ACCENT } else { t.card_border })
                .hover(t.hover)
                .press(ACCENT.alpha(0.20))
                .on_press(move |s: &mut State| {
                    s.diagram_uncertainty_mode = mid.clone();
                    s.diagram_uncertainty_open = false;
                    if mid != "inline"
                        && let Some(mut cur) = s.diagram_json.clone()
                    {
                        if let Some(obj) = cur.as_object_mut() {
                            obj.insert("uncertaintyMode".into(), serde_json::json!(mid));
                        }
                        let k = diagram_ui::variant_cache_key(&s.diagram_strategy, &mid, &s.diagram_source);
                        s.diagram_variants.insert(k, cur.clone());
                        let payload = diagram_ui::build_persist_payload(
                            &cur,
                            &s.diagram_variants,
                            &s.diagram_strategy,
                            &mid,
                            &s.diagram_source,
                        );
                        if let Ok(tr) = s.backend.runner.transcript(id) {
                            let _ = tr.save_diagram(&payload);
                        }
                        s.diagram_json = Some(cur);
                        s.rebuild_diagram_pixels();
                        s.btn_flash("diag-unc-btn", "✓ Đã cập nhật", false);
                        s.set_status(format!("Đã chuyển chế độ: {}", diagram_ui::uncertainty_label(&mid)), false);
                    } else {
                        trigger_diagram_generate(s, id, false);
                    }
                });
            if let Some(px) = s.diagram_uncertainty_previews.get(m.id) {
                ucard = ucard.child(
                    row()
                        .w_full()
                        .h(54.0)
                        .center()
                        .radius(radius::SM)
                        .fill(if s.diagram_dark || s.dark_mode {
                            Color { r: 0.094, g: 0.094, b: 0.106, a: 1.0 }
                        } else {
                            DIAGRAM_PAPER_LIGHT
                        })
                        .border(1.0, t.card_border.alpha(0.6))
                        .child(el().w(72.0).h(48.0).pixels_fit(px, SurfaceFit::Fit)),
                );
            }
            ucard = ucard
                .child(text(m.label).font(type_::LABEL).color(if active { ACCENT } else { t.text }).wrap())
                .child(text(m.desc).font(type_::LABEL).color(t.text_secondary).wrap());
            urow = urow.child(ucard);
        }
        upanel = upanel.child(urow);
        content = content.child(upanel);
    }

    // Export dropdown panel (PNG, drawio, excalidraw, SVG, preview)
    if s.diagram_export_open {
        content = content.child(
            row()
                .key("diag-export-menu")
                .w_full()
                .flex_wrap()
                .padding(space::S2)
                .gap(space::S2)
                .radius(radius::MD)
                .fill(t.card)
                .border(1.5, ACCENT)
                .child(ibtn("diag-png", Icon::FileText, "Xuất .png", true, t, move |s, tx| {
                    s.diagram_export_open = false;
                    export_diagram_fmt(s, tx, "png");
                }))
                .child(ibtn("diag-drawio", Icon::Diagram, "Xuất .drawio", false, t, move |s, tx| {
                    s.diagram_export_open = false;
                    export_diagram_fmt(s, tx, "drawio");
                }))
                .child(ibtn("diag-excal", Icon::Diagram, "Xuất .excalidraw", false, t, move |s, tx| {
                    s.diagram_export_open = false;
                    export_diagram_fmt(s, tx, "excalidraw");
                }))
                .child(ibtn("diag-svg", Icon::FileText, "Xuất .svg", false, t, move |s, tx| {
                    s.diagram_export_open = false;
                    export_diagram_fmt(s, tx, "svg");
                }))
                .child(ibtn("diag-reveal", Icon::Folder, "Mở thư mục", false, t, move |s, tx| {
                    s.diagram_export_open = false;
                    if let Ok(tr) = s.backend.runner.transcript(id) {
                        let p = tr.diagram_path();
                        if p.exists() {
                            let _ = tx.reveal_path(&p);
                        } else if let Some(parent) = p.parent() {
                            let _ = tx.reveal_path(parent);
                        }
                    }
                }))
                .child(ibtn("diag-preview", Icon::Expand, "Mở xem trước SVG", false, t, move |s, tx| {
                    s.diagram_export_open = false;
                    if let Some(ref val) = s.diagram_json
                        && let Ok(diag) = serde_json::from_value::<asr_core::diagram::ProcessDiagram>(diagram_ui::strip_variants(val))
                        && let Ok(rendered) = asr_core::diagram_render::render_diagram(&diag)
                    {
                        let tmp = std::env::temp_dir().join(format!("{}.svg", title_svg.replace('/', "-")));
                        if std::fs::write(&tmp, rendered.svg.as_bytes()).is_ok() {
                            let _ = tx.open_path(&tmp);
                            s.btn_flash("diag-export-dd", "✓ Đã mở SVG", false);
                        }
                    } else {
                        s.btn_flash("diag-export-dd", "✕ Chưa có sơ đồ", true);
                        s.set_status("Chưa có sơ đồ hợp lệ để xem trước.", true);
                    }
                })),
        );
    }

    if s.is_btn_busy("diag-gen") {
        let elapsed_ms = s.working_started.map(|st| st.elapsed().as_millis() as u64).unwrap_or(0);
        content = content.child(crate::loader_anim::process_loader_card(
            "diag-loading-stage",
            crate::loader_anim::DIAGRAM_STAGES,
            elapsed_ms,
            Some(strat_lbl),
            s.dark_mode,
            t,
        ));
    } else if let Some(ref d) = s.diagram_json {
        let dtitle = d.get("title").and_then(|v| v.as_str()).unwrap_or(title);
        let summary = d.get("summary").and_then(|v| v.as_str()).unwrap_or("").trim();
        content = content.child(text(dtitle.to_owned()).font(type_::TITLE).color(t.text).wrap());
        if !summary.is_empty() {
            content = content.child(
                col()
                    .key("diag-summary-panel")
                    .w_full()
                    .padding(space::S3)
                    .gap(space::S1)
                    .radius(radius::MD)
                    .fill(t.card)
                    .border(1.0, t.card_border)
                    .child(text("Tóm tắt sơ đồ").font(type_::LABEL).color(ACCENT))
                    .child(text(summary.to_owned()).font(type_::BODY).color(t.text_secondary).wrap().selectable(true)),
            );
        }

        // Interactive diagram canvas with floating Tauri-style stage controls (top-right) & real X/Y zoom
        if let Some(ref px) = s.diagram_pixels {
            let (sw_d, sh_d) = s.diagram_svg_size;
            let (base_w, base_h) = if sw_d > 1.0 && sh_d > 1.0 {
                // Fit comfortably to ~860x500 at 100% zoom, then scale BOTH dimensions proportionally.
                let k = (860.0 / sw_d).min(500.0 / sh_d).min(1.0);
                (sw_d * k, sh_d * k)
            } else {
                (820.0, 480.0)
            };
            let disp_w = (base_w * s.diagram_zoom).clamp(240.0, 4200.0);
            let disp_h = (base_h * s.diagram_zoom).clamp(180.0, 3200.0);
            let viewport_h = (disp_h + 72.0).clamp(360.0, 620.0);
            let stage_controls = row()
                .key("diag-stage-controls")
                .padding(4.0)
                .gap(4.0)
                .items_center()
                .radius(radius::MD)
                .fill(t.card.alpha(0.94))
                .border(1.0, t.card_border)
                .child(icon_only_btn("diag-zoom-out", Icon::ZoomOut, "Thu nhỏ sơ đồ", false, t, |s, _| {
                    s.diagram_zoom = (s.diagram_zoom - 0.15).max(0.35);
                    s.save_diagram_view_settings();
                    s.rebuild_diagram_pixels();
                }))
                .child(icon_only_btn(
                    "diag-zoom-reset",
                    Icon::ZoomReset,
                    "Đặt lại thu phóng 100%",
                    (s.diagram_zoom - 1.0).abs() > 0.01,
                    t,
                    |s, tx| {
                        s.diagram_zoom = 1.0;
                        s.diagram_pan_scroll = (0.0, 0.0);
                        tx.scroll_to_x("diag-svg-scroll", 0.0);
                        tx.scroll_to_y("diag-svg-scroll", 0.0);
                        s.save_diagram_view_settings();
                        s.rebuild_diagram_pixels();
                    },
                ))
                .child(icon_only_btn("diag-zoom-in", Icon::ZoomIn, "Phóng to sơ đồ", false, t, |s, _| {
                    s.diagram_zoom = (s.diagram_zoom + 0.15).min(2.5);
                    s.save_diagram_view_settings();
                    s.rebuild_diagram_pixels();
                }))
                .child(el().w(1.0).h(18.0).fill(t.card_border))
                .child(icon_only_btn(
                    "diag-theme",
                    if s.diagram_dark { Icon::Moon } else { Icon::Sun },
                    if s.diagram_dark { "Đang dùng nền tối (bấm để đổi nền sáng)" } else { "Đang dùng nền sáng (bấm để đổi nền tối)" },
                    s.diagram_dark,
                    t,
                    |s, _| {
                        s.diagram_dark = !s.diagram_dark;
                        s.save_diagram_view_settings();
                        s.rebuild_diagram_pixels();
                    },
                ))
                .child(icon_only_btn(
                    "diag-fullscreen",
                    if s.diagram_fullscreen { Icon::Shrink } else { Icon::Expand },
                    if s.diagram_fullscreen { "Thu nhỏ sơ đồ" } else { "Xem sơ đồ toàn màn hình" },
                    s.diagram_fullscreen,
                    t,
                    |s, _| {
                        s.diagram_fullscreen = !s.diagram_fullscreen;
                        s.rebuild_diagram_pixels();
                    },
                ));

            let mut stage_hit = el()
                .key("diag-svg-hit")
                .w(disp_w)
                .h(disp_h)
                .cursor(if s.diagram_panning.is_some() { Cursor::Grabbing } else { Cursor::Grab })
                .pixels_fit(px, SurfaceFit::Fit)
                .on_drag(|s: &mut State, d: &mut Drag, tx| {
                    let (sw, sh) = s.diagram_svg_size;
                    if sw <= 1.0 || sh <= 1.0 || d.w <= 1.0 || d.h <= 1.0 {
                        return;
                    }
                    let fit = (d.w / sw).min(d.h / sh);
                    let ox = (d.w - sw * fit) * 0.5;
                    let oy = (d.h - sh * fit) * 0.5;
                    match d.phase {
                        Phase::Down => {
                            if s.diagram_editing_node.is_some()
                                && let Some((nx, ny)) = s.diagram_note_pos
                                && d.start_x >= nx - 10.0
                                && d.start_x <= nx + 240.0
                                && d.start_y >= ny - 10.0
                                && d.start_y <= ny + 120.0
                            {
                                s.diagram_drag_note = None;
                                s.diagram_panning = None;
                                return;
                            }
                            let sx = (d.start_x - ox) / fit;
                            let sy = (d.start_y - oy) / fit;
                            if let Some(hb) = diagram_ui::hit_test(&s.diagram_hitboxes, sx, sy)
                                && hb.is_user_note
                                && let Some((nx, ny)) = hb.note_xy
                                && let Some((txt, _)) = s
                                    .diagram_json
                                    .as_ref()
                                    .and_then(|diag| diagram_ui::find_attached_node_note(diag, &hb.base_id))
                            {
                                s.diagram_drag_note = Some((hb.base_id.clone(), txt, nx, ny));
                                s.diagram_panning = None;
                            } else {
                                s.diagram_drag_note = None;
                                s.diagram_panning = Some(s.diagram_pan_scroll);
                            }
                        }
                        Phase::Move => {
                            if let Some((_, ref txt, _, _)) = s.diagram_drag_note {
                                s.diagram_drag_preview = Some((d.x + 10.0, d.y + 10.0, txt.clone()));
                            } else if let Some((sx0, sy0)) = s.diagram_panning {
                                if d.dx.abs() > 3.0 || d.dy.abs() > 3.0 {
                                    let nx = (sx0 - d.dx).max(0.0);
                                    let ny = (sy0 - d.dy).max(0.0);
                                    s.diagram_pan_scroll = (nx, ny);
                                    tx.scroll_to_x("diag-svg-scroll", nx);
                                    tx.scroll_to_y("diag-svg-scroll", ny);
                                }
                            }
                        }
                        Phase::Up => {
                            s.diagram_drag_preview = None;
                            let was_drag = d.dx.abs() > 5.0 || d.dy.abs() > 5.0;
                            let dragged_note = s.diagram_drag_note.take();
                            s.diagram_panning = None;
                            if let Some((nid, txt, nx, ny)) = dragged_note {
                                if was_drag {
                                    let new_x = nx + (d.dx / fit) as f64;
                                    let new_y = ny + (d.dy / fit) as f64;
                                    s.save_diagram_node_note(&nid, &txt, Some((new_x, new_y)));
                                    return;
                                }
                            }
                            if was_drag {
                                return;
                            }
                            // Click or double-click (no drag): open/keep inline node-note editor right near cursor
                            if s.diagram_editing_node.is_some()
                                && let Some((nx, ny)) = s.diagram_note_pos
                                && d.x >= nx - 10.0
                                && d.x <= nx + 240.0
                                && d.y >= ny - 10.0
                                && d.y <= ny + 120.0
                            {
                                return;
                            }
                            let sx = (d.x - ox) / fit;
                            let sy = (d.y - oy) / fit;
                            if let Some(hb) = diagram_ui::hit_test(&s.diagram_hitboxes, sx, sy).cloned() {
                                if let Some((ref cur_nid, _)) = s.diagram_editing_node
                                    && cur_nid == &hb.base_id
                                {
                                    // Second click (double-click) on same node: keep editor open & focused
                                    tx.focus("diag-node-note-input", true);
                                    return;
                                }
                                if let Some((prev_nid, _)) = s.diagram_editing_node.take() {
                                    let txt = s.diagram_note_edit.text.clone();
                                    s.save_diagram_node_note(&prev_nid, &txt, None);
                                }
                                let existing = s
                                    .diagram_json
                                    .as_ref()
                                    .and_then(|diag| diagram_ui::find_attached_node_note(diag, &hb.base_id))
                                    .map(|(txt, _)| txt)
                                    .unwrap_or_default();
                                let left = (d.x + 12.0).clamp(8.0, (d.w - 236.0).max(8.0));
                                let top = (d.y - 16.0).clamp(8.0, (d.h - 60.0).max(8.0));
                                s.diagram_note_edit = TextEdit::new(existing);
                                s.diagram_editing_node = Some((hb.base_id.clone(), hb.label.clone()));
                                s.diagram_note_pos = Some((left, top));
                                s.diagram_focus_node = Some(hb.base_id);
                                s.rebuild_diagram_pixels();
                                tx.focus("diag-node-note-input", true);
                            } else if let Some((prev_nid, _)) = s.diagram_editing_node.take() {
                                let txt = s.diagram_note_edit.text.clone();
                                s.save_diagram_node_note(&prev_nid, &txt, None);
                                s.diagram_note_pos = None;
                                s.rebuild_diagram_pixels();
                            }
                        }
                    }
                });

            if let Some((dx, dy, ref preview_txt)) = s.diagram_drag_preview {
                stage_hit = stage_hit.child(
                    row()
                        .key("diag-drag-ghost")
                        .absolute(dx, dy)
                        .px(space::S2)
                        .py(4.0)
                        .radius(radius::SM)
                        .fill(Color { r: 1.0, g: 0.96, b: 0.80, a: 0.95 })
                        .border(1.5, TOUR_RING)
                        .child(text(preview_txt.clone()).font(type_::LABEL).color(t.text).truncate().max_w(200.0)),
                );
            }

            // Minimal Tauri-style floating inline note editor (Enter or click outside auto-saves; Esc cancels)
            if let Some((ref edit_nid, _)) = s.diagram_editing_node {
                let nid_submit = edit_nid.clone();
                let (left, top) = s.diagram_note_pos.unwrap_or((16.0, 16.0));
                stage_hit = stage_hit.child(
                    col()
                        .key("diag-node-note-card")
                        .absolute(left, top)
                        .w(228.0)
                        .min_h(44.0)
                        .padding(space::S2)
                        .radius(radius::MD)
                        .fill(if s.dark_mode { t.card } else { Color { r: 1.0, g: 0.992, b: 0.953, a: 0.98 } })
                        .border(1.5, TOUR_RING)
                        .on_any_press(|_: &mut State, _, _, _| {})
                        .child(
                            text_input(&s.diagram_note_edit, type_::BODY)
                                .key("diag-node-note-input")
                                .w_full()
                                .label("Ghi chú nút")
                                .placeholder("Ghi chú… (Enter để lưu)", t.text_secondary)
                                .color(t.text)
                                .wrap()
                                .on_edit(|s: &mut State| &mut s.diagram_note_edit)
                                .on_submit(move |s: &mut State, _| {
                                    let txt = s.diagram_note_edit.text.clone();
                                    s.save_diagram_node_note(&nid_submit, &txt, None);
                                    s.diagram_editing_node = None;
                                    s.diagram_note_pos = None;
                                    s.rebuild_diagram_pixels();
                                }),
                        ),
                );
            }

            let canvas = col()
                .key("diag-svg-canvas")
                .w_full()
                .h(viewport_h)
                .padding(space::S3)
                .gap(space::S2)
                .radius(radius::MD)
                .fill(if s.diagram_dark || s.dark_mode {
                    Color { r: 0.094, g: 0.094, b: 0.106, a: 1.0 }
                } else {
                    DIAGRAM_PAPER_LIGHT
                })
                .border(1.0, t.card_border)
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .child(
                            text("Bấm trực tiếp vào nút để ghi chú · Kéo ghi chú đã lưu để đổi vị trí")
                                .font(type_::LABEL)
                                .color(t.text_secondary)
                                .grow(1.0)
                                .truncate(),
                        )
                        .child(stage_controls),
                )
                .child(
                    col()
                        .key("diag-svg-scroll")
                        .w_full()
                        .grow(1.0)
                        .min_h(0.0)
                        .items_center()
                        .scroll_xy()
                        .child(stage_hit),
                );

            content = content.child(canvas);
        }

        // Attached node notes summary chips
        let notes = diagram_ui::list_attached_notes(d);
        if !notes.is_empty() {
            let mut notes_col = col()
                .w_full()
                .padding(space::S2)
                .gap(space::S1)
                .radius(radius::MD)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(text(format!("Ghi chú đã gắn trên sơ đồ ({})", notes.len())).font(type_::LABEL).color(t.text_secondary));
            for (nid, nlabel, ntext) in notes {
                let nid_edit = nid.clone();
                let nlbl_edit = nlabel.clone();
                let ntxt_edit = ntext.clone();
                let nid_rm = nid.clone();
                notes_col = notes_col.child(
                    row()
                        .key(format!("unote-{nid}"))
                        .w_full()
                        .padding(space::S1)
                        .gap(space::S2)
                        .items_center()
                        .radius(radius::SM)
                        .fill(t.bg)
                        .child(text(format!("{nlabel}: {ntext}")).font(type_::BODY).color(t.text).grow(1.0).wrap())
                        .child(btn(format!("unote-edit-{nid}"), "Sửa", false, t, move |s, tx| {
                            s.diagram_note_edit = TextEdit::new(ntxt_edit.clone());
                            s.diagram_editing_node = Some((nid_edit.clone(), nlbl_edit.clone()));
                            s.diagram_focus_node = Some(nid_edit.clone());
                            s.rebuild_diagram_pixels();
                            tx.focus("diag-node-note-input", true);
                        }))
                        .child(btn(format!("unote-del-{nid}"), "Xoá", false, t, move |s, _| {
                            s.save_diagram_node_note(&nid_rm, "", None);
                        })),
                );
            }
            content = content.child(notes_col);
        }

        // Uncertainties ("Cần xác nhận") list with ?N pill badges, Copy All, per-item Copy icon, & click-to-focus
        if let Some(uncertainties) = d.get("uncertainties").and_then(|v| v.as_array())
            && !uncertainties.is_empty()
        {
            let all_unc_text: String = uncertainties
                .iter()
                .enumerate()
                .map(|(i, u)| {
                    let it = u.get("item").and_then(|v| v.as_str()).unwrap_or("");
                    let rs = u.get("reason").and_then(|v| v.as_str()).unwrap_or("");
                    if rs.is_empty() {
                        format!("?{} {}", i + 1, it)
                    } else {
                        format!("?{} {}: {}", i + 1, it, rs)
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            let mut ucol = col()
                .key("diag-uncertainties")
                .w_full()
                .padding(space::S3)
                .gap(space::S2)
                .radius(radius::MD)
                .fill(t.card)
                .border(1.0, Color { r: 0.851, g: 0.467, b: 0.024, a: 0.45 })
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .gap(space::S2)
                        .child(
                            text(format!("Cần xác nhận ({})", uncertainties.len()))
                                .font(type_::LABEL)
                                .color(Color { r: 0.851, g: 0.467, b: 0.024, a: 1.0 })
                                .grow(1.0),
                        )
                        .child(icon_only_btn(
                            "unc-copy-all",
                            Icon::Copy,
                            "Sao chép tất cả mục cần xác nhận",
                            false,
                            t,
                            move |s, tx| {
                                tx.copy(all_unc_text.clone());
                                s.set_status("Đã sao chép tất cả mục cần xác nhận.", false);
                            },
                        )),
                );
            for (idx, u) in uncertainties.iter().enumerate() {
                let item = u.get("item").and_then(|v| v.as_str()).unwrap_or("").to_owned();
                let reason = u.get("reason").and_then(|v| v.as_str()).unwrap_or("").to_owned();
                let node_id = u.get("nodeId").and_then(|v| v.as_str()).map(|x| x.to_owned());
                let is_focused = node_id.is_some() && s.diagram_focus_node == node_id;
                let copy_str = if reason.is_empty() {
                    format!("?{} {}", idx + 1, item)
                } else {
                    format!("?{} {}: {}", idx + 1, item, reason)
                };
                let k_copy = format!("unc-cp-{idx}");
                let nid_focus = node_id.clone();
                ucol = ucol.child(
                    row()
                        .key(format!("unc-row-{idx}"))
                        .w_full()
                        .padding(space::S2)
                        .gap(space::S2)
                        .items_center()
                        .radius(radius::SM)
                        .fill(if is_focused {
                            Color { r: 0.961, g: 0.620, b: 0.043, a: 0.14 }
                        } else {
                            t.bg
                        })
                        .border(1.0, if is_focused { Color { r: 0.851, g: 0.467, b: 0.024, a: 1.0 } } else { t.card_border })
                        .cursor(Cursor::Pointer)
                        .hover(t.hover)
                        .on_press(move |s: &mut State| {
                            s.diagram_focus_node = nid_focus.clone();
                            s.rebuild_diagram_pixels();
                            if nid_focus.is_some() {
                                s.set_status("Đã tô sáng nút cần xác nhận trên sơ đồ.", false);
                            }
                        })
                        .child(
                            el().px(6.0)
                                .h(22.0)
                                .center()
                                .radius(999.0)
                                .fill(Color { r: 0.961, g: 0.620, b: 0.043, a: 0.18 })
                                .border(1.0, Color { r: 0.851, g: 0.467, b: 0.024, a: 0.5 })
                                .child(
                                    text(format!("?{}", idx + 1))
                                        .font(type_::LABEL)
                                        .color(Color { r: 0.851, g: 0.467, b: 0.024, a: 1.0 }),
                                ),
                        )
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .gap(2.0)
                                .child(text(item).font(type_::LABEL).color(t.text).wrap())
                                .child(text(reason).font(type_::BODY).color(t.text_secondary).wrap()),
                        )
                        .child(icon_only_btn(k_copy, Icon::Copy, "Sao chép mục này", false, t, move |s, tx| {
                            tx.copy(copy_str.clone());
                            s.set_status("Đã sao chép mục cần xác nhận.", false);
                        })),
                );
            }
            content = content.child(ucol);
        }
    } else {
        content = content.child(
            col()
                .key("diag-empty-setup")
                .w_full()
                .padding(space::S6)
                .gap(space::S3)
                .items_center()
                .radius(radius::MD)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(ico(Icon::Diagram, 32.0, ACCENT))
                .child(text("Vẽ sơ đồ từ bản ghi").font(type_::TITLE).color(t.text))
                .child(
                    text(format!(
                        "Kiểu đang chọn: {strat_lbl} · Cần xác nhận: {umode_lbl} · Nguồn: {}",
                        if s.diagram_source == "cleaned" { "Bản làm sạch" } else { "Bản chép gốc" }
                    ))
                    .font(type_::BODY)
                    .color(t.text_secondary)
                    .wrap(),
                )
        );
    }

    col()
        .w_full()
        .h_full()
        .gap(space::S2)
        .child(bar)
        .child(content.scroll(ScrollSpec { stick_bottom: false }).grow(1.0).min_h(0.0))
}

fn export_diagram_fmt(s: &mut State, tx: &mut Tx, fmt: &'static str) {
    let Some(val) = s.diagram_json.clone() else {
        s.set_status("Chưa có sơ đồ để xuất.", true);
        return;
    };
    let clean = diagram_ui::strip_variants(&val);
    let diag = match serde_json::from_value::<asr_core::diagram::ProcessDiagram>(clean.clone()) {
        Ok(d) => d,
        Err(e) => {
            s.set_status(format!("Không đọc được dữ liệu sơ đồ: {e}"), true);
            return;
        }
    };
    let rendered = match asr_core::diagram_render::render_diagram(&diag) {
        Ok(r) => r,
        Err(e) => {
            s.set_status(format!("Lỗi render sơ đồ: {e}"), true);
            return;
        }
    };
    let bytes: Vec<u8> = match fmt {
        "png" => {
            let svg = if s.dark_mode && !rendered.dark_svg.is_empty() {
                &rendered.dark_svg
            } else {
                &rendered.svg
            };
            match diagram_ui::rasterize_svg_to_png(svg, s.dark_mode) {
                Ok(b) => b,
                Err(e) => {
                    s.btn_flash("diag-export-dd", "✕ Lỗi PNG", true);
                    s.set_status(e, true);
                    return;
                }
            }
        }
        "drawio" => rendered.drawio_xml.into_bytes(),
        "excalidraw" => rendered.excalidraw_json.into_bytes(),
        _ => rendered.svg.into_bytes(),
    };
    let initial_opt = s.diagram_initial.clone();
    let source_mode = s.diagram_source.clone();
    let job_id_opt = s.selected_job;
    let opts = FileDialogOptions {
        title: format!("Xuất .{fmt}"),
        file_name: Some(format!("so-do.{fmt}")),
        filters: vec![(fmt.to_uppercase(), vec![fmt.into()])],
        ..Default::default()
    };
    tx.save_file(opts, move |s: &mut State, res, tx| {
        if let Ok(Some(path)) = res {
            match std::fs::write(&path, &bytes) {
                Ok(()) => {
                    if let (Some(jid), Some(initial)) = (job_id_opt, initial_opt.clone())
                        && initial != clean
                        && let Ok(tr) = s.backend.runner.transcript(jid)
                    {
                        let src_text = if source_mode == "cleaned" {
                            tr.text_for_summary().unwrap_or_default()
                        } else {
                            tr.text().unwrap_or_default()
                        };
                        let domain = initial
                            .get("domain")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_owned();
                        let _ = s.backend.workspace.record_diagram_export(
                            &src_text,
                            initial,
                            clean.clone(),
                            domain,
                            fmt.to_owned(),
                        );
                    }
                    s.btn_flash("diag-export-dd", format!("✓ Đã xuất .{fmt}"), false);
                    s.set_status(format!("Đã xuất tệp .{fmt}."), false);
                    let _ = tx.reveal_path(&path);
                }
                Err(e) => {
                    s.btn_flash("diag-export-dd", "✕ Xuất lỗi", true);
                    s.set_status(format!("Xuất .{fmt} lỗi: {e}"), true);
                }
            }
        }
    });
}

fn context_tab(s: &State, id: u64, t: tok::Theme) -> El {
    let notes_field = col()
        .key("ctx-notes-wrap")
        .w_full()
        .min_h(120.0)
        .padding(space::S2)
        .radius(radius::MD)
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(
            text_input(&s.context_notes_edit, type_::BODY)
                .key("ctx-notes")
                .w_full()
                .label("Ghi chú cuộc họp")
                .placeholder("Nhập bối cảnh cuộc họp, tên diễn giả, thuật ngữ quan trọng…", t.text_secondary)
                .color(t.text)
                .wrap()
                .on_edit(|s: &mut State| &mut s.context_notes_edit),
        );

    let actions = row()
        .gap(space::S2)
        .child(action_btn(s, "ctx-save-notes", "Lưu ghi chú", true, false, t, move |s, _| {
            let txt = s.context_notes_edit.text.clone();
            match s.backend.workspace.context_store().save_notes(id, &txt) {
                Ok(ctx) => {
                    s.context = ctx;
                    s.btn_flash("ctx-save-notes", "✓ Đã lưu", false);
                    s.set_status("Đã lưu ghi chú ngữ cảnh.", false);
                }
                Err(e) => {
                    s.btn_flash("ctx-save-notes", "✕ Lưu lỗi", true);
                    s.set_status(e, true);
                }
            }
        }))
        .child(action_btn(s, "ctx-add-files", "+ Thêm tệp đính kèm", false, false, t, move |_, tx| {
            let opts = FileDialogOptions {
                title: "Chọn ảnh slide hoặc tài liệu đính kèm".into(),
                filters: vec![(
                    "Tài liệu & ảnh".into(),
                    vec!["png".into(), "jpg".into(), "jpeg".into(), "pdf".into(), "txt".into(), "md".into()],
                )],
                ..Default::default()
            };
            tx.open_files(opts, move |s: &mut State, res, _| {
                if let Ok(Some(paths)) = res {
                    match s.backend.workspace.context_store().add_files(id, &paths) {
                        Ok(added) => {
                            s.context = added.context;
                            if added.errors.is_empty() {
                                s.btn_flash("ctx-add-files", "✓ Đã đính kèm", false);
                                s.set_status("Đã đính kèm tệp vào ngữ cảnh.", false);
                            } else {
                                s.btn_flash("ctx-add-files", "✕ Có lỗi tệp", true);
                                s.set_status(added.errors.join(" | "), true);
                            }
                        }
                        Err(e) => {
                            s.btn_flash("ctx-add-files", "✕ Lỗi đính kèm", true);
                            s.set_status(format!("Lỗi đính kèm tệp: {e}"), true);
                        }
                    }
                }
            });
        }));

    let mut att_list = col().w_full().gap(space::S1);
    for att in &s.context.attachments {
        let aid = att.id.clone();
        let att_path = s
            .backend
            .workspace
            .context_store()
            .attachment_path(id, &att.stored_file);
        let att_path_open = att_path.clone();
        let att_path_reveal = att_path.clone();
        let att_name_msg = att.name.clone();
        att_list = att_list.child(
            row()
                .key(format!("att-{}", att.id))
                .w_full()
                .padding(space::S2)
                .items_center()
                .gap(space::S2)
                .radius(radius::SM)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(
                    text(format!("{} ({} KB)", att.name, att.bytes / 1024))
                        .font(type_::BODY)
                        .color(t.text)
                        .grow(1.0)
                        .truncate()
                        .min_w(0.0),
                )
                .child(ibtn(format!("att-open-{}", att.id), Icon::Expand, "Xem", false, t, move |s, tx| {
                    let _ = tx.open_path(&att_path_open);
                    s.set_status(format!("Đã mở tệp {att_name_msg}."), false);
                }))
                .child(icon_only_btn(format!("att-rev-{}", att.id), Icon::Folder, "Mở trong Finder", false, t, move |_, tx| {
                    let _ = tx.reveal_path(&att_path_reveal);
                }))
                .child(btn(format!("att-del-{}", att.id), "Xoá", false, t, move |s, _| {
                    if let Ok(ctx) = s.backend.workspace.context_store().remove_file(id, &aid) {
                        s.context = ctx;
                        s.set_status("Đã xoá tệp đính kèm.", false);
                    }
                })),
        );
    }

    col()
        .w_full()
        .h_full()
        .gap(space::S2)
        .child(text("Ghi chú cuộc họp").font(type_::LABEL).color(t.text_secondary))
        .child(notes_field)
        .child(actions)
        .child(text(format!("Tệp đính kèm ({})", s.context.attachments.len())).font(type_::LABEL).color(t.text_secondary))
        .child(att_list.scroll(ScrollSpec { stick_bottom: false }).grow(1.0).min_h(0.0))
}

fn live_recording_pane(s: &State, t: tok::Theme) -> El {
    let model_ready = s.backend.models.are_ready();
    let profile_card = |key: &'static str, kind: RecordingType, icon: Icon, title: &'static str, desc: &'static str| {
        let active = s.live_type == kind;
        col()
            .key(key)
            .role("button")
            .label(title)
            .focusable(true)
            .cursor(Cursor::Pointer)
            .grow(1.0)
            .min_w(0.0)
            .padding(space::S3)
            .gap(space::S1)
            .radius(radius::MD)
            .fill(if active {
                if s.dark_mode { CARD_SELECTED_DARK } else { CARD_SELECTED_LIGHT }
            } else {
                t.card
            })
            .border(if active { 1.5 } else { 1.0 }, if active { ACCENT } else { t.card_border })
            .hover(if active { CARD_SELECTED_LIGHT } else { t.hover })
            .on_press(move |s: &mut State| s.live_type = kind)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(space::S2)
                    .child(ico(icon, 17.0, if active { ACCENT } else { t.text }))
                    .child(text(title).font(type_::LABEL).color(if active { ACCENT } else { t.text }).grow(1.0))
                    .child(
                        text(if active { "Đang chọn" } else { "" })
                            .font(type_::LABEL)
                            .color(ACCENT),
                    ),
            )
            .child(text(desc).font(type_::BODY).color(t.text_secondary).wrap())
    };

    let profile_grid = col()
        .w_full()
        .gap(space::S2)
        .child(text("Bạn đang ghi âm gì?").font(type_::LABEL).color(t.text_secondary))
        .child(
            row()
                .w_full()
                .gap(space::S2)
                .child(profile_card("lt-meet", RecordingType::Meeting, Icon::Summary, "Họp", "Tổng quan, quyết định và việc cần làm"))
                .child(profile_card("lt-int", RecordingType::Interview, Icon::Mic, "Phỏng vấn", "Thông tin chính, trích dẫn và câu hỏi tiếp")),
        )
        .child(
            row()
                .w_full()
                .gap(space::S2)
                .child(profile_card("lt-self", RecordingType::SelfNote, Icon::FileText, "Ghi chú cá nhân", "Ý chính và việc cần nhớ"))
                .child(profile_card("lt-lec", RecordingType::Lecture, Icon::Diagram, "Bài giảng", "Chủ đề, khái niệm và điểm cần ôn")),
        );

    let toggle_btn = if !s.live_active {
        action_ibtn(s, "live-start", Icon::Mic, if model_ready { "Bắt đầu ghi âm" } else { "Bắt đầu ghi âm (cần tải model)" }, true, s.is_btn_busy("live-stop") || !model_ready, t, |s, _| {
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let wav = s.backend.recordings_dir.join(format!("ghi-am-{ts}.wav"));
            let models = s.backend.models.clone();
            let model_id = s.backend.workspace.asr_model();
            let profile = s.backend.workspace.resource_profile();
            let handle = s.handle.clone();
            let rec = LiveRecorder::start(
                wav,
                move || {
                    models
                        .load_with_language(&model_id, profile, None, Some("vi"))
                        .map_err(|e| e.to_string())
                },
                move |preview| {
                    if let Some(ref h) = handle {
                        h.update(move |s, _| s.live_preview = preview);
                    }
                },
            );
            match rec {
                Ok(r) => {
                    *s.backend.live_recorder.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
                    s.live_active = true;
                    s.live_started_at = Some(std::time::Instant::now());
                    s.live_preview.clear();
                    s.live_memos.clear();
                    s.live_memo_edit = TextEdit::new("");
                    s.set_status("Đang ghi âm trực tiếp…", false);
                }
                Err(e) => {
                    s.btn_flash("live-start", "✕ Lỗi micro", true);
                    s.set_status(format!("Không bắt đầu ghi âm được: {e}"), true);
                }
            }
        })
    } else {
        action_btn(s, "live-stop", "Dừng & chép lời", true, false, t, |s, _| {
            if s.is_btn_busy("live-stop") {
                return;
            }
            let recorder = s.backend.live_recorder.lock().unwrap_or_else(|e| e.into_inner()).take();
            s.live_active = false;
            s.live_started_at = None;
            let captured_memos = std::mem::take(&mut s.live_memos);
            if let Some(rec) = recorder {
                let backend = s.backend.clone();
                let kind = s.live_type;
                let handle = s.handle.clone();
                s.btn_busy("live-stop", "Đang hoàn tất bản ghi…");
                s.start_working("Đang hoàn tất bản ghi âm…", 10);
                std::thread::spawn(move || {
                    let res = rec.stop().and_then(|cap| {
                        let model = backend.workspace.asr_model();
                        let style = backend.workspace.transcription_style();
                        backend.runner.enqueue_recording_with_preview(
                            cap.path,
                            None,
                            kind,
                            Some("vi".into()),
                            None,
                            style,
                            model,
                            cap.duration_ms,
                            cap.preview_chunks,
                        )
                    });
                    if let Some(h) = handle {
                        h.update(move |s, _| {
                            s.stop_working();
                            s.btn_clear("live-stop");
                            s.jobs = s.backend.runner.jobs();
                            match res {
                                Ok(id) => {
                                    if !captured_memos.is_empty() {
                                        let mut lines = Vec::new();
                                        for (ts, note) in &captured_memos {
                                            let secs = parse_timestamp_seconds(ts);
                                            s.add_bookmark(id, ts.clone(), secs, note.clone(), note.clone());
                                            lines.push(format!("[{ts}] {note}"));
                                        }
                                        let _ = s.backend.workspace.context_store().save_notes(id, &lines.join("\n"));
                                    }
                                    s.set_status(format!("Đã lưu bản ghi #{id}."), false);
                                    s.select_job(id);
                                }
                                Err(e) => s.set_status(format!("Lỗi lưu ghi âm: {e}"), true),
                            }
                        });
                    }
                });
            }
        })
    };

    let mut pane = col()
        .key("live-pane")
        .grow(1.0)
        .h_full()
        .px(space::S6)
        .pb(space::S6)
        .pt(36.0)
        .gap(space::S3)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(space::S2)
                .child(text("Ghi âm trực tiếp").font(type_::TITLE).color(t.text).grow(1.0))
                .child(
                    text(if s.live_active { "● Đang ghi âm" } else { "00:00" })
                        .font(type_::LABEL)
                        .color(if s.live_active { ERR_RED } else { t.text_secondary }),
                ),
        );
    if !s.live_active {
        pane = pane.child(profile_grid);
    } else {
        let elapsed_lbl = s
            .live_started_at
            .map(|st| format_clock(st.elapsed().as_secs_f64()))
            .unwrap_or_else(|| "00:00".into());
        let mut memo_box = col()
            .w_full()
            .padding(space::S2)
            .gap(space::S1)
            .radius(radius::MD)
            .fill(t.card)
            .border(1.0, ACCENT.alpha(0.5))
            .child(
                row()
                    .w_full()
                    .gap(space::S2)
                    .items_center()
                    .child(text(format!("🎙 Kênh Micro đang thu ({elapsed_lbl}) · Đánh dấu mốc nhanh:")).font(type_::LABEL).color(ACCENT))
                    .child(
                        el().grow(1.0).h(28.0).px(space::S2).radius(radius::SM).fill(t.bg).border(1.0, t.card_border).center_y()
                            .child(text_input(&s.live_memo_edit, type_::BODY).key("live-memo-in").w_full().label("Ghi chú mốc").placeholder("Ghi nhanh ý quan trọng tại mốc này…", t.text_secondary).color(t.text).on_edit(|s: &mut State| &mut s.live_memo_edit)),
                    )
                    .child(btn("live-add-memo", "★ Đánh dấu mốc", true, t, |s, _| {
                        let ts = s
                            .live_started_at
                            .map(|st| format_clock(st.elapsed().as_secs_f64()))
                            .unwrap_or_else(|| "00:00".into());
                        let note = {
                            let raw = s.live_memo_edit.text.trim();
                            if raw.is_empty() { "Mốc quan trọng".to_owned() } else { raw.to_owned() }
                        };
                        s.live_memos.push((ts, note));
                        s.live_memo_edit = TextEdit::new("");
                    })),
            );
        for (mi, (ts, note)) in s.live_memos.iter().enumerate() {
            memo_box = memo_box.child(
                text(format!("★ [{ts}] {note}"))
                    .key(format!("lm-{mi}"))
                    .font(type_::LABEL)
                    .color(t.text_secondary),
            );
        }
        pane = pane.child(memo_box);
    }
    pane.child(
        col()
            .w_full()
            .padding(space::S3)
            .gap(space::S2)
            .radius(radius::MD)
            .fill(t.card)
            .border(1.0, t.card_border)
            .child(text("Bản chép tạm thời").font(type_::LABEL).color(t.text_secondary))
            .child(
                text(if s.live_preview.is_empty() {
                    if s.live_active {
                        "Đang chờ đoạn chép lời đầu tiên…".to_owned()
                    } else {
                        "Nhấn ghi âm để bắt đầu chép lời theo thời gian thực.".to_owned()
                    }
                } else {
                    s.live_preview.clone()
                })
                .font(type_::BODY)
                .color(if s.live_preview.is_empty() { t.text_secondary } else { t.text })
                .wrap(),
            )
            .scroll(ScrollSpec { stick_bottom: true })
            .grow(1.0)
            .min_h(0.0),
    )
    .child(row().w_full().center().child(toggle_btn))
}

fn voice_memos_pane(s: &State, t: tok::Theme) -> El {
    let mut list = col().w_full().gap(space::S1);
    if let Some(ref err) = s.memos_error {
        list = list.child(
            col()
                .w_full()
                .padding(space::S3)
                .gap(space::S2)
                .radius(radius::MD)
                .fill(ERR_RED.alpha(0.08))
                .border(1.0, ERR_RED.alpha(0.4))
                .child(text(format!("Không đọc được thư mục Ghi âm: {err}")).font(type_::BODY).color(ERR_RED).wrap())
                .child(
                    row()
                        .gap(space::S2)
                        .child(btn("memo-fda", "Mở Cài đặt Full Disk Access", true, t, |s, tx| {
                            let _ = tx.open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles");
                            s.set_status("Hãy bật quyền Full Disk Access cho A-Sir rồi bấm Khởi động lại.", false);
                        }))
                        .child(btn("memo-relaunch", "Khởi động lại A-Sir", false, t, |_, _| {
                            crate::backend::relaunch_app();
                        }))
                        .child(btn("memo-retry", "Thử đọc lại", false, t, |s, _| {
                            s.load_voice_memos();
                        })),
                ),
        );
    }
    for (idx, memo) in s.memos.iter().enumerate() {
        let path = memo.path.clone();
        let title = memo.title.clone();
        let checked = s.memo_selection.contains(&idx);
        list = list.child(
            row()
                .key(format!("memo-{idx}"))
                .w_full()
                .padding(space::S2)
                .items_center()
                .gap(space::S2)
                .radius(radius::MD)
                .fill(if checked { ACCENT.alpha(0.08) } else { t.card })
                .border(1.0, if checked { ACCENT } else { t.card_border })
                .child(
                    row()
                        .key(format!("memo-chk-{idx}"))
                        .role("checkbox")
                        .label("Chọn bản ghi")
                        .cursor(Cursor::Pointer)
                        .size(20.0, 20.0)
                        .center()
                        .radius(radius::SM)
                        .fill(if checked { ACCENT } else { t.bg })
                        .border(1.5, if checked { ACCENT } else { BORDER_STRONG })
                        .on_press(move |s: &mut State| {
                            if s.memo_selection.contains(&idx) {
                                s.memo_selection.remove(&idx);
                            } else {
                                s.memo_selection.insert(idx);
                            }
                        })
                        .child(text(if checked { "✓" } else { "" }).font(type_::LABEL).color(WHITE)),
                )
                .child(
                    text(format!("{} ({:.0}s)", memo.title, memo.duration_s.unwrap_or(0.0)))
                        .font(type_::BODY)
                        .color(t.text)
                        .grow(1.0)
                        .truncate()
                        .min_w(0.0),
                )
                .child(action_btn(s, format!("memo-add-{idx}"), "Chép lời", true, false, t, move |s, _| {
                    let style = s.backend.workspace.transcription_style();
                    match s.backend.runner.enqueue_titled_with_style(path.clone(), Some(title.clone()), style) {
                        Ok(id) => {
                            s.jobs = s.backend.runner.jobs();
                            s.btn_flash(format!("memo-add-{idx}"), "✓ Đã thêm", false);
                            s.set_status(format!("Đã thêm bản ghi #{id} vào hàng đợi."), false);
                        }
                        Err(e) => {
                            s.btn_flash(format!("memo-add-{idx}"), "✕ Lỗi", true);
                            s.set_status(e.to_string(), true);
                        }
                    }
                })),
        );
    }

    let sel_count = s.memo_selection.len();
    let mut hdr = row()
        .items_center()
        .gap(space::S2)
        .child(text("Ứng dụng Ghi âm (macOS)").font(type_::TITLE).color(t.text).grow(1.0));
    if sel_count > 0 {
        hdr = hdr.child(action_btn(s, "memos-add-sel", format!("Chép {sel_count} bản ghi đã chọn"), true, false, t, |s, _| {
            let style = s.backend.workspace.transcription_style();
            let chosen: Vec<_> = s
                .memo_selection
                .iter()
                .filter_map(|&i| s.memos.get(i).cloned())
                .collect();
            let mut ok = 0usize;
            for m in chosen {
                if s.backend
                    .runner
                    .enqueue_titled_with_style(m.path, Some(m.title), style)
                    .is_ok()
                {
                    ok += 1;
                }
            }
            s.memo_selection.clear();
            s.jobs = s.backend.runner.jobs();
            s.btn_flash("memos-add-sel", format!("✓ Đã thêm {ok}"), false);
            s.set_status(format!("Đã đưa {ok} bản ghi Voice Memos vào hàng đợi."), false);
        }));
    }
    hdr = hdr.child(action_btn(s, "memos-refresh", "Làm mới", false, false, t, |s, _| {
        s.memo_selection.clear();
        s.load_voice_memos();
        s.btn_flash("memos-refresh", "✓ Đã cập nhật", false);
    }));

    col()
        .key("memos-pane")
        .grow(1.0)
        .h_full()
        .padding(space::S6)
        .gap(space::S3)
        .child(hdr)
        .child(list.scroll(ScrollSpec { stick_bottom: false }).grow(1.0).min_h(0.0))
}

fn settings_pane(s: &State, t: tok::Theme) -> El {
    let tabs = row()
        .w_full()
        .flex_wrap()
        .gap(space::S1)
        .child(tab_pill("st-speech", "Chép lời", s.settings_tab == SettingsTab::Speech, t, |s| s.settings_tab = SettingsTab::Speech))
        .child(tab_pill("st-ai", "Tài khoản AI", s.settings_tab == SettingsTab::Ai, t, |s| s.settings_tab = SettingsTab::Ai))
        .child(tab_pill("st-min", "Biên bản", s.settings_tab == SettingsTab::Minutes, t, |s| s.settings_tab = SettingsTab::Minutes))
        .child(tab_pill("st-gl", "Từ vựng riêng", s.settings_tab == SettingsTab::Glossary, t, |s| s.settings_tab = SettingsTab::Glossary))
        .child(tab_pill("st-mcp", "MCP & Goodnotes", s.settings_tab == SettingsTab::Mcp, t, |s| {
            s.settings_tab = SettingsTab::Mcp;
            s.mcp_status = s.backend.mcp_status();
        }))
        .child(tab_pill("st-stor", "Dung lượng", s.settings_tab == SettingsTab::Storage, t, |s| {
            s.settings_tab = SettingsTab::Storage;
            s.refresh_settings();
        }));

    let body = match s.settings_tab {
        SettingsTab::Speech => settings_speech(s, t),
        SettingsTab::Ai => settings_ai(s, t),
        SettingsTab::Minutes => settings_minutes(s, t),
        SettingsTab::Glossary => settings_glossary(s, t),
        SettingsTab::Mcp => settings_mcp(s, t),
        SettingsTab::Storage => settings_storage(s, t),
    };

    let mut header = row()
        .w_full()
        .items_center()
        .gap(space::S2)
        .child(text("Cấu hình").font(type_::TITLE).color(t.text).grow(1.0))
        .child(
            text(format!("v{}", env!("CARGO_PKG_VERSION")))
                .font(type_::LABEL)
                .color(t.text_secondary),
        )
        .child(action_btn(s, "app-check-upd", "Kiểm tra cập nhật", false, false, t, |s, _| {
            if s.is_btn_busy("app-check-upd") {
                return;
            }
            let handle = s.handle.clone();
            s.btn_busy("app-check-upd", "Đang kiểm tra…");
            std::thread::spawn(move || {
                let res = asr_core::workspace::check_github_update(
                    env!("CARGO_PKG_VERSION"),
                    "kiettang974/a-sir",
                );
                if let Some(h) = handle {
                    h.update(move |s, _| match res {
                        Ok(info) => {
                            let has = info.has_update;
                            let latest = info.latest_version.clone();
                            s.update_info = Some(info);
                            if has {
                                s.btn_flash("app-check-upd", format!("Có bản mới {latest}"), false);
                                s.set_status(format!("Có phiên bản mới {latest}! Bấm 'Tải bản mới' để mở."), false);
                            } else {
                                s.btn_flash("app-check-upd", "✓ Bản mới nhất", false);
                                s.set_status("Bạn đang dùng phiên bản mới nhất.", false);
                            }
                        }
                        Err(e) => {
                            s.btn_flash("app-check-upd", "✕ Lỗi kiểm tra", true);
                            s.set_status(format!("Kiểm tra cập nhật lỗi: {e}"), true);
                        }
                    });
                }
            });
        }));
    if let Some(ref info) = s.update_info
        && info.has_update
    {
        let url = info.release_url.clone();
        if let Some(dl_url) = info.download_url.clone() {
            header = header.child(action_btn(s, "app-install-upd", format!("Tải & cài {}", info.latest_version), true, false, t, move |s, _| {
                if s.is_btn_busy("app-install-upd") {
                    return;
                }
                let dl = dl_url.clone();
                let dir = s.backend.data_dir.join("updates");
                let handle = s.handle.clone();
                s.btn_busy("app-install-upd", "Đang tải bản mới…");
                s.start_working("Đang tải gói cập nhật…", 30);
                std::thread::spawn(move || {
                    let _ = std::fs::create_dir_all(&dir);
                    let res = asr_core::workspace::download_update(&dl, &dir);
                    #[cfg(target_os = "macos")]
                    let installed = match &res {
                        Ok(path) => crate::backend::install_macos_update_dmg(path).is_ok(),
                        Err(_) => false,
                    };
                    #[cfg(not(target_os = "macos"))]
                    let installed = false;
                    if let Some(h) = handle {
                        h.update(move |s, tx| {
                            s.stop_working();
                            match res {
                                Ok(path) => {
                                    if installed {
                                        s.btn_flash("app-install-upd", "✓ Đang khởi động lại…", false);
                                        s.set_status("Đã cài đè bản mới vào /Applications. Đang khởi động lại…", false);
                                        crate::backend::relaunch_app();
                                    } else {
                                        let _ = tx.open_path(&path);
                                        s.btn_flash("app-install-upd", "✓ Đã mở bộ cài", false);
                                        s.set_status(format!("Đã tải và mở bộ cài: {}", path.display()), false);
                                    }
                                }
                                Err(e) => {
                                    s.btn_flash("app-install-upd", "✕ Tải lỗi", true);
                                    s.set_status(format!("Tải cập nhật lỗi: {e}"), true);
                                }
                            }
                        });
                    }
                });
            }));
        }
        header = header.child(btn("app-open-upd", "Trang phát hành", false, t, move |s, tx| {
            let _ = tx.open_url(&url);
            s.set_status("Đã mở trang phát hành phiên bản mới.", false);
        }));
    }

    col()
        .key("settings-pane")
        .grow(1.0)
        .h_full()
        .px(space::S6)
        .pb(space::S6)
        .pt(36.0)
        .gap(space::S3)
        .child(header)
        .child(tabs)
        .child(el().w_full().h(1.0).fill(t.card_border))
        .child(body.scroll(ScrollSpec { stick_bottom: false }).grow(1.0).min_h(0.0))
}

fn settings_speech(s: &State, t: tok::Theme) -> El {
    let active_model = s.backend.workspace.asr_model();
    let profile = s.backend.workspace.resource_profile();
    let style = s.backend.workspace.transcription_style();

    let rec_hint = if s.ram_gb >= 16 {
        "Large V3 Turbo / PhoWhisper Medium (mượt)"
    } else if s.ram_gb >= 8 {
        "Medium / Small (cân bằng)"
    } else {
        "Small / Base (tiết kiệm RAM)"
    };
    let mut list = col().w_full().gap(space::S2);
    list = list.child(
        row()
            .w_full()
            .padding(space::S2)
            .items_center()
            .gap(space::S2)
            .radius(radius::MD)
            .fill(ACCENT.alpha(0.08))
            .border(1.0, ACCENT.alpha(0.3))
            .child(
                text(format!("Phần cứng máy: {} GB RAM · Gợi ý model: {rec_hint}", s.ram_gb))
                    .font(type_::LABEL)
                    .color(ACCENT)
                    .grow(1.0),
            )
            .child(btn("sp-hf-hub", "Mở HuggingFace Hub", false, t, |s, tx| {
                let _ = tx.open_url("https://huggingface.co/models?search=whisper+ggml");
                s.set_status("Đã mở kho model Whisper GGML trên HuggingFace.", false);
            })),
    );
    list = list.child(
        row()
            .gap(space::S1)
            .child(text("Hiệu năng:").font(type_::LABEL).color(t.text_secondary))
            .child(tab_pill("prof-eco", "Tiết kiệm", profile == ResourceProfile::Eco, t, |s| {
                let _ = s.backend.workspace.set_resource_profile(ResourceProfile::Eco);
                s.backend.runner.reload_engine();
            }))
            .child(tab_pill("prof-bal", "Cân bằng", profile == ResourceProfile::Balanced, t, |s| {
                let _ = s.backend.workspace.set_resource_profile(ResourceProfile::Balanced);
                s.backend.runner.reload_engine();
            }))
            .child(tab_pill("prof-max", "Tối đa", profile == ResourceProfile::Max, t, |s| {
                let _ = s.backend.workspace.set_resource_profile(ResourceProfile::Max);
                s.backend.runner.reload_engine();
            })),
    );
    list = list.child(
        row()
            .gap(space::S1)
            .items_center()
            .child(text("Kiểu chép:").font(type_::LABEL).color(t.text_secondary))
            .child(tab_pill("sty-std", "Chuẩn", style == TranscriptionStyle::Standard, t, |s| {
                let _ = s.backend.workspace.set_transcription_style(TranscriptionStyle::Standard);
            }))
            .child(tab_pill("sty-tech", "Kỹ thuật", style == TranscriptionStyle::Technical, t, |s| {
                let _ = s.backend.workspace.set_transcription_style(TranscriptionStyle::Technical);
            }))
            .child(el().grow(1.0))
            .child(action_ibtn(s, "sp-open-dir", Icon::Folder, "Mở thư mục model", false, false, t, |s, tx| {
                let dir = s.backend.models.dir().to_path_buf();
                let _ = std::fs::create_dir_all(&dir);
                let _ = tx.open_path(&dir);
                s.btn_flash("sp-open-dir", "✓ Đã mở", false);
            }))
            .child(btn("sp-custom-toggle", if s.custom_model_open { "Ẩn thêm thủ công" } else { "+ Thêm model GGML" }, s.custom_model_open, t, |s, _| {
                s.custom_model_open = !s.custom_model_open;
            })),
    );

    for spec in s.backend.models.list() {
        let mid = spec.id.clone();
        let ready = spec.ready;
        let is_active = active_model == spec.id;
        let dl_label = match &s.model_download_pct {
            Some((dm, pct)) if dm == &spec.id => format!("Đang tải {pct}%"),
            _ => "Tải model".into(),
        };
        let mut r = row()
            .key(format!("model-{mid}"))
            .w_full()
            .padding(space::S2)
            .items_center()
            .gap(space::S2)
            .radius(radius::MD)
            .fill(t.card)
            .border(1.0, if is_active { ACCENT } else { t.card_border })
            .child(
                text(format!("{} ({})", spec.name, if ready { "Đã tải" } else { "Chưa tải" }))
                    .font(type_::BODY)
                    .color(t.text)
                    .grow(1.0),
            );
        if ready {
            let mid_sel = mid.clone();
            let k_sel = format!("msel-{mid}");
            let k_sel_cb = k_sel.clone();
            r = r.child(action_btn(s, k_sel, if is_active { "✓ Đang dùng" } else { "Chọn" }, is_active, is_active, t, move |s, _| {
                if let Err(e) = s.backend.workspace.set_asr_model(&mid_sel) {
                    s.btn_flash(k_sel_cb.clone(), "✕ Lỗi", true);
                    s.set_status(e, true);
                } else {
                    s.backend.runner.set_default_model(mid_sel.clone());
                    s.btn_flash(k_sel_cb.clone(), "✓ Đã chọn", false);
                    s.set_status(format!("Đã chọn model {mid_sel}."), false);
                }
            }));
            if !is_active {
                let mid_del = mid.clone();
                let act_copy = active_model.clone();
                let k_del = format!("mdel-{mid}");
                let k_del_cb = k_del.clone();
                r = r.child(action_btn(s, k_del, "Xoá", false, false, t, move |s, _| {
                    match s.backend.models.delete(&mid_del, &act_copy) {
                        Ok(()) => {
                            s.btn_flash(k_del_cb.clone(), "✓ Đã xoá", false);
                            s.set_status(format!("Đã xoá model {mid_del}."), false);
                        }
                        Err(e) => {
                            s.btn_flash(k_del_cb.clone(), "✕ Lỗi", true);
                            s.set_status(e, true);
                        }
                    }
                }));
            }
        } else {
            let mid_dl = mid.clone();
            let is_downloading_this = s
                .model_download_pct
                .as_ref()
                .is_some_and(|(m, _)| m == &mid);
            let k_dl = format!("mdl-{mid}");
            let k_dl_cb = k_dl.clone();
            r = r.child(action_btn(s, k_dl, dl_label, false, is_downloading_this || s.model_download_pct.is_some(), t, move |s, _| {
                if s.model_download_pct.is_some() {
                    return;
                }
                let store = s.backend.models.clone();
                let handle = s.handle.clone();
                let target = mid_dl.clone();
                let key_done = k_dl_cb.clone();
                s.model_download_pct = Some((target.clone(), 0));
                s.btn_busy(key_done.clone(), "Đang tải… 0%");
                std::thread::spawn(move || {
                    let h_prog = handle.clone();
                    let t_prog = target.clone();
                    let k_prog = key_done.clone();
                    let res = store.download(&target, &move |pct| {
                        if let Some(ref h) = h_prog {
                            let tp = t_prog.clone();
                            let kp = k_prog.clone();
                            h.update(move |s, _| {
                                s.model_download_pct = Some((tp, pct));
                                s.btn_busy(kp, format!("Đang tải… {pct}%"));
                            });
                        }
                    });
                    if let Some(h) = handle {
                        h.update(move |s, _| {
                            s.model_download_pct = None;
                            match res {
                                Ok(()) => {
                                    s.btn_flash(key_done, "✓ Đã tải xong", false);
                                    s.set_status("Đã tải model xong.", false);
                                }
                                Err(e) => {
                                    s.btn_flash(key_done, "✕ Tải lỗi", true);
                                    s.set_status(format!("Tải model lỗi: {e}"), true);
                                }
                            }
                        });
                    }
                });
            }));
        }
        list = list.child(r);
    }

    if s.custom_model_open {
        list = list.child(
            col()
                .key("sp-custom-card")
                .w_full()
                .padding(space::S3)
                .gap(space::S2)
                .radius(radius::MD)
                .fill(t.card)
                .border(1.5, ACCENT)
                .child(text("Thêm model Whisper GGML thủ công").font(type_::LABEL).color(ACCENT))
                .child(
                    row()
                        .w_full()
                        .gap(space::S2)
                        .child(
                            el().w(150.0).h(30.0).px(space::S2).radius(radius::SM).fill(t.bg).border(1.0, t.card_border).center_y()
                                .child(text_input(&s.custom_model_id_edit, type_::BODY).key("cm-id").w_full().label("ID model").placeholder("ID (vd: custom-vi)", t.text_secondary).color(t.text).on_edit(|s: &mut State| &mut s.custom_model_id_edit)),
                        )
                        .child(
                            el().w(180.0).h(30.0).px(space::S2).radius(radius::SM).fill(t.bg).border(1.0, t.card_border).center_y()
                                .child(text_input(&s.custom_model_name_edit, type_::BODY).key("cm-name").w_full().label("Tên hiển thị").placeholder("Tên hiển thị…", t.text_secondary).color(t.text).on_edit(|s: &mut State| &mut s.custom_model_name_edit)),
                        )
                        .child(
                            el().grow(1.0).h(30.0).px(space::S2).radius(radius::SM).fill(t.bg).border(1.0, t.card_border).center_y()
                                .child(text_input(&s.custom_model_url_edit, type_::BODY).key("cm-url").w_full().label("URL .bin").placeholder("https://huggingface.co/.../ggml-*.bin", t.text_secondary).color(t.text).on_edit(|s: &mut State| &mut s.custom_model_url_edit)),
                        )
                        .child(action_btn(s, "cm-save", "Thêm", true, s.custom_model_url_edit.text.trim().is_empty(), t, |s, _| {
                            let url = s.custom_model_url_edit.text.trim().to_owned();
                            let file = url.rsplit('/').next().unwrap_or("model.bin").to_owned();
                            let id = {
                                let raw = s.custom_model_id_edit.text.trim();
                                if raw.is_empty() { file.trim_end_matches(".bin").to_owned() } else { raw.to_owned() }
                            };
                            let name = {
                                let raw = s.custom_model_name_edit.text.trim();
                                if raw.is_empty() { id.clone() } else { raw.to_owned() }
                            };
                            let custom = asr_core::models::CustomModel {
                                id,
                                name,
                                description: "Custom GGML model".into(),
                                repo: String::new(),
                                file,
                                url,
                                sha256: String::new(),
                                bytes: 0,
                            };
                            match s.backend.models.add_custom_model(custom) {
                                Ok(()) => {
                                    s.custom_model_id_edit = TextEdit::new("");
                                    s.custom_model_name_edit = TextEdit::new("");
                                    s.custom_model_url_edit = TextEdit::new("");
                                    s.custom_model_open = false;
                                    s.set_status("Đã thêm custom model vào danh sách.", false);
                                }
                                Err(e) => {
                                    s.btn_flash("cm-save", "✕ Lỗi", true);
                                    s.set_status(format!("Thêm model lỗi: {e}"), true);
                                }
                            }
                        })),
                ),
        );
    }

    let mut hf_card = col()
        .key("sp-hf-card")
        .w_full()
        .padding(space::S3)
        .gap(space::S2)
        .radius(radius::MD)
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(text("Khám phá model Whisper GGML trên HuggingFace").font(type_::LABEL).color(t.text))
        .child(
            row()
                .w_full()
                .gap(space::S2)
                .child(
                    el().grow(1.0).h(30.0).px(space::S2).radius(radius::SM).fill(t.bg).border(1.0, t.card_border).center_y()
                        .child(text_input(&s.hf_query_edit, type_::BODY).key("hf-q").w_full().label("Từ khoá HuggingFace").placeholder("vd: whisper vietnamese, phowhisper…", t.text_secondary).color(t.text).on_edit(|s: &mut State| &mut s.hf_query_edit)),
                )
                .child(action_btn(s, "hf-search", "Tìm trên HuggingFace", true, false, t, |s, _| {
                    if s.is_btn_busy("hf-search") {
                        return;
                    }
                    let q = s.hf_query_edit.text.trim().to_owned();
                    let store = s.backend.models.clone();
                    let handle = s.handle.clone();
                    s.btn_busy("hf-search", "Đang tìm…");
                    std::thread::spawn(move || {
                        let res = store.discover_hf(&q);
                        if let Some(h) = handle {
                            h.update(move |s, _| match res {
                                Ok(found) => {
                                    let n = found.len();
                                    s.hf_results = found;
                                    s.btn_flash("hf-search", format!("✓ {n} kết quả"), false);
                                }
                                Err(e) => {
                                    s.btn_flash("hf-search", "✕ Lỗi tìm", true);
                                    s.set_status(format!("Tìm HuggingFace lỗi: {e}"), true);
                                }
                            });
                        }
                    });
                })),
        );
    for (idx, dm) in s.hf_results.iter().take(8).enumerate() {
        let dm_clone = dm.clone();
        let k_add = format!("hf-add-{idx}");
        let k_add_cb = k_add.clone();
        hf_card = hf_card.child(
            row()
                .key(format!("hf-res-{idx}"))
                .w_full()
                .padding(space::S2)
                .items_center()
                .gap(space::S2)
                .radius(radius::SM)
                .fill(t.bg)
                .border(1.0, t.card_border)
                .child(
                    text(format!("{} · {} ({:.0} MB)", dm.name, dm.repo, dm.bytes as f64 / 1_048_576.0))
                        .font(type_::BODY)
                        .color(t.text)
                        .grow(1.0)
                        .truncate()
                        .min_w(0.0),
                )
                .child(action_btn(
                    s,
                    k_add,
                    if dm.already_added { "Đã thêm" } else { "+ Thêm" },
                    !dm.already_added,
                    dm.already_added,
                    t,
                    move |s, _| {
                        let custom = asr_core::models::CustomModel {
                            id: dm_clone.id.clone(),
                            name: dm_clone.name.clone(),
                            description: format!("HuggingFace: {}", dm_clone.repo),
                            repo: dm_clone.repo.clone(),
                            file: dm_clone.file.clone(),
                            url: dm_clone.url.clone(),
                            sha256: dm_clone.sha256.clone(),
                            bytes: dm_clone.bytes,
                        };
                        match s.backend.models.add_custom_model(custom) {
                            Ok(()) => {
                                s.btn_flash(k_add_cb.clone(), "✓ Đã thêm", false);
                                s.set_status(format!("Đã thêm model {}. Bấm 'Tải model' ở danh sách trên để tải về.", dm_clone.name), false);
                            }
                            Err(e) => {
                                s.btn_flash(k_add_cb.clone(), "✕ Lỗi", true);
                                s.set_status(e, true);
                            }
                        }
                    },
                )),
        );
    }
    let (spk_seg, spk_emb) = s.backend.models.speaker_model_paths();
    let spk_ready = spk_seg.exists() && spk_emb.exists();
    list = list.child(
        row()
            .key("sp-spk-row")
            .w_full()
            .padding(space::S2)
            .items_center()
            .gap(space::S2)
            .radius(radius::MD)
            .fill(t.card)
            .border(1.0, t.card_border)
            .child(
                text(format!(
                    "Model tách người nói (Speaker Diarization): {}",
                    if spk_ready { "✓ Đã tải" } else { "Chưa tải" }
                ))
                .font(type_::BODY)
                .color(t.text)
                .grow(1.0),
            )
            .child(action_btn(
                s,
                "sp-dl-spk",
                if spk_ready { "✓ Sẵn sàng" } else { "Tải model tách người nói" },
                !spk_ready,
                spk_ready,
                t,
                |s, _| {
                    if s.is_btn_busy("sp-dl-spk") {
                        return;
                    }
                    let store = s.backend.models.clone();
                    let handle = s.handle.clone();
                    s.btn_busy("sp-dl-spk", "Đang tải… 0%");
                    std::thread::spawn(move || {
                        let h_prog = handle.clone();
                        let res = store.download_speaker_models(&move |pct| {
                            if let Some(ref h) = h_prog {
                                h.update(move |s, _| {
                                    s.btn_busy("sp-dl-spk", format!("Đang tải… {pct}%"));
                                });
                            }
                        });
                        if let Some(h) = handle {
                            h.update(move |s, _| match res {
                                Ok(()) => {
                                    s.btn_flash("sp-dl-spk", "✓ Đã tải xong", false);
                                    s.set_status("Đã tải model tách người nói xong.", false);
                                }
                                Err(e) => {
                                    s.btn_flash("sp-dl-spk", "✕ Tải lỗi", true);
                                    s.set_status(format!("Tải model tách người nói lỗi: {e}"), true);
                                }
                            });
                        }
                    });
                },
            )),
    );
    list = list.child(hf_card);
    list
}

fn settings_ai(s: &State, t: tok::Theme) -> El {
    let prov_row = row()
        .gap(space::S1)
        .child(tab_pill("ai-claude", "Claude", s.key_provider == Provider::Claude, t, |s| s.key_provider = Provider::Claude))
        .child(tab_pill("ai-gpt", "ChatGPT", s.key_provider == Provider::ChatGpt, t, |s| s.key_provider = Provider::ChatGpt))
        .child(tab_pill("ai-gem", "Gemini", s.key_provider == Provider::Gemini, t, |s| s.key_provider = Provider::Gemini));

    let hint = s
        .key_hints
        .get(&s.key_provider)
        .cloned()
        .unwrap_or_else(|| "Chưa lưu API key".into());

    let key_input = el()
        .key("api-key-wrap")
        .w_full()
        .h(32.0)
        .px(space::S2)
        .radius(radius::MD)
        .fill(t.card)
        .border(1.0, t.card_border)
        .center_y()
        
        .child(
            text_input(&s.api_key_edit, type_::BODY)
                .key("api-key-input")
                .w_full()
                .label("API Key")
                .placeholder("Dán API key vào đây…", t.text_secondary)
                .color(t.text)
                .on_edit(|s: &mut State| &mut s.api_key_edit),
        );

    let has_saved_key = s.key_hints.contains_key(&s.key_provider);
    let actions = row()
        .gap(space::S2)
        .child(action_btn(s, "ai-save-key", "Lưu API key & đặt mặc định", true, false, t, |s, _| {
            let p = s.key_provider;
            let k = s.api_key_edit.text.trim().to_owned();
            if !k.is_empty()
                && let Err(e) = s.backend.workspace.set_key(p, &k)
            {
                s.btn_flash("ai-save-key", "✕ Lưu lỗi", true);
                s.set_status(e.to_string(), true);
                return;
            }
            let mut st = s.backend.workspace.ai_settings();
            st.default_provider = p;
            let _ = s.backend.workspace.save_ai_settings(&st);
            s.api_key_edit = TextEdit::new("");
            s.refresh_settings();
            s.btn_flash("ai-save-key", "✓ Đã lưu", false);
            s.set_status("Đã lưu cấu hình AI.", false);
        }))
        .child(action_btn(s, "ai-test", "Kiểm tra kết nối", false, !has_saved_key, t, |s, _| {
            if s.is_btn_busy("ai-test") {
                return;
            }
            let backend = s.backend.clone();
            let p = s.key_provider;
            let handle = s.handle.clone();
            s.btn_busy("ai-test", "Đang kiểm tra…");
            s.working_msg = Some("Đang kiểm tra API key…".into());
            std::thread::spawn(move || {
                let res = backend
                    .workspace
                    .client(p, None)
                    .and_then(|c| c.ping())
                    .map_err(|e| e.to_string());
                if let Some(h) = handle {
                    h.update(move |s, _| {
                        s.working_msg = None;
                        match res {
                            Ok(()) => {
                                s.btn_flash("ai-test", "✓ Kết nối OK", false);
                                s.set_status("Kết nối AI thành công!", false);
                            }
                            Err(e) => {
                                s.btn_flash("ai-test", "✕ Kết nối lỗi", true);
                                s.set_status(format!("Kết nối AI thất bại: {e}"), true);
                            }
                        }
                    });
                }
            });
        }))
        .child(action_btn(s, "ai-list-models", "Tải danh sách model", false, !has_saved_key, t, |s, _| {
            if s.is_btn_busy("ai-list-models") {
                return;
            }
            let backend = s.backend.clone();
            let p = s.key_provider;
            let handle = s.handle.clone();
            s.btn_busy("ai-list-models", "Đang tải model…");
            std::thread::spawn(move || {
                let res = backend
                    .workspace
                    .client(p, None)
                    .and_then(|c| c.list_models())
                    .map_err(|e| e.to_string());
                if let Some(h) = handle {
                    h.update(move |s, _| match res {
                        Ok(list) => {
                            let n = list.len();
                            s.ai_models_list.insert(p, list);
                            s.btn_flash("ai-list-models", format!("✓ {n} model"), false);
                        }
                        Err(e) => {
                            s.btn_flash("ai-list-models", "✕ Lỗi tải", true);
                            s.set_status(format!("Không tải được danh sách model: {e}"), true);
                        }
                    });
                }
            });
        }))
        .child(action_btn(s, "ai-validate-model", "Kiểm tra model", false, !has_saved_key, t, |s, _| {
            if s.is_btn_busy("ai-validate-model") {
                return;
            }
            let backend = s.backend.clone();
            let p = s.key_provider;
            let saved = s.backend.workspace.ai_settings().model(p).to_owned();
            let handle = s.handle.clone();
            s.btn_busy("ai-validate-model", "Đang kiểm tra…");
            std::thread::spawn(move || {
                let res = backend
                    .workspace
                    .client(p, Some(""))
                    .and_then(|c| c.validate_saved_model(&saved))
                    .map_err(|e| e.to_string());
                if let Some(h) = handle {
                    h.update(move |s, _| match res {
                        Ok(v) if v.ok => {
                            s.btn_flash("ai-validate-model", "✓ Model hợp lệ", false);
                            s.set_status(format!("Model '{saved}' hợp lệ và sẵn sàng dùng."), false);
                        }
                        Ok(v) => {
                            if let Some(sug) = v.suggestion {
                                let mut st = s.backend.workspace.ai_settings();
                                st.models.insert(p, sug.clone());
                                let _ = s.backend.workspace.save_ai_settings(&st);
                                s.refresh_settings();
                                s.btn_flash("ai-validate-model", "✓ Đã đổi gợi ý", false);
                                s.set_status(format!("Model cũ không khả dụng; đã tự động chuyển sang '{sug}'."), false);
                            } else {
                                s.btn_flash("ai-validate-model", "✕ Không khả dụng", true);
                                s.set_status(format!("Model '{saved}' không khả dụng với API key hiện tại."), true);
                            }
                        }
                        Err(e) => {
                            s.btn_flash("ai-validate-model", "✕ Lỗi kiểm tra", true);
                            s.set_status(format!("Kiểm tra model lỗi: {e}"), true);
                        }
                    });
                }
            });
        }))
        .child(action_btn(s, "ai-probe-models", "Dò model khả dụng", false, !has_saved_key, t, |s, _| {
            if s.is_btn_busy("ai-probe-models") {
                return;
            }
            let backend = s.backend.clone();
            let p = s.key_provider;
            let handle = s.handle.clone();
            s.btn_busy("ai-probe-models", "Đang dò…");
            std::thread::spawn(move || {
                let res = backend
                    .workspace
                    .client(p, None)
                    .and_then(|c| c.probe_accessible_models(None))
                    .map_err(|e| e.to_string());
                if let Some(h) = handle {
                    h.update(move |s, _| match res {
                        Ok(probe) => {
                            let n = probe.accessible.len();
                            s.ai_models_list.insert(p, probe.accessible);
                            s.btn_flash("ai-probe-models", format!("✓ {n} model dùng được"), false);
                            s.set_status(format!("Đã dò thấy {n} model dùng được với API key này."), false);
                        }
                        Err(e) => {
                            s.btn_flash("ai-probe-models", "✕ Dò lỗi", true);
                            s.set_status(format!("Dò model khả dụng lỗi: {e}"), true);
                        }
                    });
                }
            });
        }))
        .child(action_btn(s, "ai-del-key", "Xoá key", false, !has_saved_key, t, |s, _| {
            let _ = s.backend.workspace.delete_key(s.key_provider);
            s.refresh_settings();
            s.btn_flash("ai-del-key", "✓ Đã xoá", false);
            s.set_status("Đã xoá API key.", false);
        }));

    let current_model = s
        .ai_settings
        .models
        .get(&s.key_provider)
        .cloned()
        .unwrap_or_else(|| "Mặc định".into());
    let mut model_section = col()
        .w_full()
        .gap(space::S1)
        .child(
            row()
                .gap(space::S2)
                .items_center()
                .child(text(format!("Model đang chọn: {current_model}")).font(type_::LABEL).color(t.text).grow(1.0))
                .child(tab_pill(
                    "ai-autofallback",
                    if s.ai_settings.auto_fallback { "✓ Tự động dự phòng (Auto-fallback)" } else { "○ Không tự động dự phòng" },
                    s.ai_settings.auto_fallback,
                    t,
                    |s| {
                        let mut st = s.backend.workspace.ai_settings();
                        st.auto_fallback = !st.auto_fallback;
                        let _ = s.backend.workspace.save_ai_settings(&st);
                        s.refresh_settings();
                    },
                )),
        );
    if let Some(models) = s.ai_models_list.get(&s.key_provider)
        && !models.is_empty()
    {
        for chunk in models.iter().take(12).collect::<Vec<_>>().chunks(3) {
            let mut r = row().w_full().gap(space::S1);
            for m in chunk {
                let active = current_model == **m;
                let m_id = (*m).clone();
                let p = s.key_provider;
                r = r.child(btn(format!("aim-{m_id}"), m_id.clone(), active, t, move |s, _| {
                    let mut st = s.backend.workspace.ai_settings();
                    st.models.insert(p, m_id.clone());
                    let _ = s.backend.workspace.save_ai_settings(&st);
                    s.refresh_settings();
                    s.set_status(format!("Đã chọn model {m_id}."), false);
                }));
            }
            model_section = model_section.child(r);
        }
    }

    let (st_before, st_after) = match s.ai_settings.summary_style {
        SummaryStyle::WorkEmail => (
            "\"Hôm nay bàn vụ đổi API, chắc thứ 6 xong, nhờ Hùng check lại.\"",
            "\"Thống nhất chuyển đổi API trước Thứ 6; anh Hùng phụ trách rà soát kỹ thuật.\"",
        ),
        SummaryStyle::AdministrativeNotice => (
            "\"Từ tuần sau mọi người nhớ chấm công trước 9h nhé.\"",
            "\"Thông báo áp dụng quy định chấm công trước 09:00 kể từ tuần kế tiếp.\"",
        ),
        SummaryStyle::CasualShare => (
            "\"Team đã test xong luồng mới, chạy khá ổn và nhanh hơn bản cũ.\"",
            "\"Team vừa chốt xong luồng mới — chạy mượt và nhanh hơn bản cũ rõ rệt.\"",
        ),
        SummaryStyle::ProductIntro => (
            "\"Tính năng này giúp người dùng vẽ sơ đồ luôn từ file ghi âm.\"",
            "\"Tự động chuyển bản ghi cuộc họp thành sơ đồ trực quan chỉ với một cú bấm.\"",
        ),
        SummaryStyle::HowToGuide => (
            "\"Muốn xuất PDF thì vào biên bản rồi chọn Goodnotes nhé.\"",
            "\"Bước 1: Mở tab Biên bản → Bước 2: Chọn Xuất → Goodnotes PDF.\"",
        ),
        SummaryStyle::CommunityNewsletter => (
            "\"Bản cập nhật mới có thêm 24 loại sơ đồ và hỗ trợ ghi chú từng bước.\"",
            "\"Điểm mới tuần này: 24 mẫu sơ đồ trực quan kèm ghi chú tương tác ngay trên từng nút!\"",
        ),
    };
    let style_row = col()
        .w_full()
        .gap(space::S2)
        .child(
            row()
                .gap(space::S1)
                .items_center()
                .child(text("Văn phong tóm tắt:").font(type_::LABEL).color(t.text_secondary))
                .child(tab_pill("ss-email", "Email công việc", s.ai_settings.summary_style == SummaryStyle::WorkEmail, t, |s| {
                    let mut st = s.backend.workspace.ai_settings();
                    st.summary_style = SummaryStyle::WorkEmail;
                    let _ = s.backend.workspace.save_ai_settings(&st);
                    s.refresh_settings();
                }))
                .child(tab_pill("ss-admin", "Thông báo", s.ai_settings.summary_style == SummaryStyle::AdministrativeNotice, t, |s| {
                    let mut st = s.backend.workspace.ai_settings();
                    st.summary_style = SummaryStyle::AdministrativeNotice;
                    let _ = s.backend.workspace.save_ai_settings(&st);
                    s.refresh_settings();
                }))
                .child(tab_pill("ss-casual", "Chia sẻ ngắn", s.ai_settings.summary_style == SummaryStyle::CasualShare, t, |s| {
                    let mut st = s.backend.workspace.ai_settings();
                    st.summary_style = SummaryStyle::CasualShare;
                    let _ = s.backend.workspace.save_ai_settings(&st);
                    s.refresh_settings();
                }))
                .child(tab_pill("ss-prod", "Giới thiệu SP", s.ai_settings.summary_style == SummaryStyle::ProductIntro, t, |s| {
                    let mut st = s.backend.workspace.ai_settings();
                    st.summary_style = SummaryStyle::ProductIntro;
                    let _ = s.backend.workspace.save_ai_settings(&st);
                    s.refresh_settings();
                }))
                .child(tab_pill("ss-guide", "Hướng dẫn", s.ai_settings.summary_style == SummaryStyle::HowToGuide, t, |s| {
                    let mut st = s.backend.workspace.ai_settings();
                    st.summary_style = SummaryStyle::HowToGuide;
                    let _ = s.backend.workspace.save_ai_settings(&st);
                    s.refresh_settings();
                }))
                .child(tab_pill("ss-comm", "Bản tin", s.ai_settings.summary_style == SummaryStyle::CommunityNewsletter, t, |s| {
                    let mut st = s.backend.workspace.ai_settings();
                    st.summary_style = SummaryStyle::CommunityNewsletter;
                    let _ = s.backend.workspace.save_ai_settings(&st);
                    s.refresh_settings();
                })),
        )
        .child(
            row()
                .w_full()
                .gap(space::S2)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .padding(space::S2)
                        .gap(2.0)
                        .radius(radius::SM)
                        .fill(t.card)
                        .border(1.0, t.card_border)
                        .child(text("Trước (lời nói gốc)").font(type_::LABEL).color(t.text_secondary))
                        .child(text(st_before).font(type_::BODY).color(t.text_secondary).wrap()),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .padding(space::S2)
                        .gap(2.0)
                        .radius(radius::SM)
                        .fill(OK_GREEN.alpha(0.08))
                        .border(1.0, OK_GREEN.alpha(0.35))
                        .child(text("Sau (áp dụng văn phong)").font(type_::LABEL).color(OK_GREEN))
                        .child(text(st_after).font(type_::BODY).color(t.text).wrap()),
                ),
        );

    let routing_mode = s.local_llm.effective_mode();
    let mode_card = |m: crate::features::AiRoutingMode, key: &'static str, title: &'static str, desc: &'static str| {
        let active = routing_mode == m;
        col()
            .key(key)
            .role("button")
            .label(title)
            .focusable(true)
            .cursor(Cursor::Pointer)
            .grow(1.0)
            .min_w(0.0)
            .padding(space::S2)
            .gap(4.0)
            .radius(radius::MD)
            .fill(if active {
                if s.dark_mode { CARD_SELECTED_DARK } else { CARD_SELECTED_LIGHT }
            } else {
                t.card
            })
            .border(if active { 1.5 } else { 1.0 }, if active { ACCENT } else { t.card_border })
            .hover(t.hover)
            .on_press(move |s: &mut State| {
                s.local_llm.set_mode(m);
                crate::features::save_local_llm(&s.backend.data_dir, &s.local_llm);
            })
            .child(text(title).font(type_::LABEL).color(if active { ACCENT } else { t.text }))
            .child(text(desc).font(type_::LABEL).color(t.text_secondary).wrap())
    };

    let routing_selector = col()
        .key("ai-routing-mode")
        .w_full()
        .gap(space::S2)
        .child(text("Chế độ chạy AI").font(type_::LABEL).color(t.text))
        .child(
            row()
                .w_full()
                .gap(space::S2)
                .child(mode_card(
                    crate::features::AiRoutingMode::Cloud,
                    "ai-mode-cloud",
                    "☁ Cloud AI",
                    "Chỉ dùng Claude / ChatGPT / Gemini qua API key.",
                ))
                .child(mode_card(
                    crate::features::AiRoutingMode::Local,
                    "ai-mode-local",
                    "🔒 Local AI",
                    "Chỉ dùng Ollama / LM Studio tại máy (100% offline).",
                ))
                .child(mode_card(
                    crate::features::AiRoutingMode::Hybrid,
                    "ai-mode-hybrid",
                    "⚡ Hybrid (Kết hợp)",
                    "Tự động dự phòng (fallback) theo thứ tự ưu tiên bên dưới.",
                )),
        );

    let cloud_card = col()
        .key("ai-cloud-card")
        .w_full()
        .padding(space::S3)
        .gap(space::S2)
        .radius(radius::MD)
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(text("Cấu hình Cloud AI (API key & Model)").font(type_::LABEL).color(t.text))
        .child(prov_row)
        .child(text(format!("Trạng thái key: {hint}")).font(type_::BODY).color(t.text_secondary))
        .child(key_input)
        .child(actions)
        .child(model_section);

    let local_llm_card = col()
        .key("ai-local-card")
        .w_full()
        .padding(space::S3)
        .gap(space::S2)
        .radius(radius::MD)
        .fill(t.card)
        .border(1.0, if routing_mode == crate::features::AiRoutingMode::Local { OK_GREEN } else { t.card_border })
        .child(
            row()
                .w_full()
                .items_center()
                .gap(space::S2)
                .child(text("Cấu hình Local AI (Ollama / LM Studio — OpenAI-compatible)").font(type_::LABEL).color(t.text).grow(1.0)),
        )
        .child(
            row()
                .w_full()
                .gap(space::S2)
                .child(
                    el().grow(1.2).h(30.0).px(space::S2).radius(radius::SM).fill(t.bg).border(1.0, t.card_border).center_y()
                        .child(text_input(&s.local_llm_url_edit, type_::BODY).key("llm-url").w_full().label("Base URL").placeholder("http://localhost:11434/v1", t.text_secondary).color(t.text).on_edit(|s: &mut State| &mut s.local_llm_url_edit)),
                )
                .child(
                    el().w(180.0).h(30.0).px(space::S2).radius(radius::SM).fill(t.bg).border(1.0, t.card_border).center_y()
                        .child(text_input(&s.local_llm_model_edit, type_::BODY).key("llm-model").w_full().label("Tên model").placeholder("qwen2.5:7b", t.text_secondary).color(t.text).on_edit(|s: &mut State| &mut s.local_llm_model_edit)),
                )
                .child(
                    el().w(130.0).h(30.0).px(space::S2).radius(radius::SM).fill(t.bg).border(1.0, t.card_border).center_y()
                        .child(text_input(&s.local_llm_key_edit, type_::BODY).key("llm-key").w_full().label("API key (tuỳ chọn)").placeholder("ollama", t.text_secondary).color(t.text).on_edit(|s: &mut State| &mut s.local_llm_key_edit)),
                ),
        )
        .child(
            row()
                .gap(space::S2)
                .child(action_btn(s, "llm-local-save", "Lưu cấu hình Local", true, false, t, |s, _| {
                    s.local_llm.base_url = s.local_llm_url_edit.text.trim().to_owned();
                    s.local_llm.model = s.local_llm_model_edit.text.trim().to_owned();
                    s.local_llm.api_key = s.local_llm_key_edit.text.trim().to_owned();
                    crate::features::save_local_llm(&s.backend.data_dir, &s.local_llm);
                    s.btn_flash("llm-local-save", "✓ Đã lưu", false);
                }))
                .child(action_btn(s, "llm-local-test", "Kiểm tra Local LLM", false, false, t, |s, _| {
                    if s.is_btn_busy("llm-local-test") {
                        return;
                    }
                    let url = s.local_llm_url_edit.text.trim().to_owned();
                    let model = s.local_llm_model_edit.text.trim().to_owned();
                    let key = s.local_llm_key_edit.text.trim().to_owned();
                    let handle = s.handle.clone();
                    s.btn_busy("llm-local-test", "Đang kiểm tra…");
                    std::thread::spawn(move || {
                        let client = asr_core::ai::HttpClient::openai_compatible(&url, &model, &key);
                        let res = client.ping().map_err(|e| e.to_string());
                        if let Some(h) = handle {
                            h.update(move |s, _| match res {
                                Ok(()) => {
                                    s.btn_flash("llm-local-test", "✓ Local OK", false);
                                }
                                Err(e) => {
                                    s.btn_flash("llm-local-test", "✕ Kết nối lỗi", true);
                                    s.set_status(format!("Kết nối Local LLM thất bại: {e}"), true);
                                }
                            });
                        }
                    });
                })),
        );

    let mut page = col().w_full().gap(space::S3).child(routing_selector);

    if routing_mode == crate::features::AiRoutingMode::Hybrid {
        let order = s.local_llm.normalized_priority();
        let total = order.len();
        let mut prio_card = col()
            .key("ai-hybrid-priority")
            .w_full()
            .padding(space::S3)
            .gap(space::S2)
            .radius(radius::MD)
            .fill(t.card)
            .border(1.5, ACCENT)
            .child(text("Thứ tự ưu tiên & dự phòng (Fallback)").font(type_::LABEL).color(ACCENT))
            .child(
                text("Khi gọi AI (Biên bản, Làm sạch, Sơ đồ, Hỏi AI), hệ thống sẽ thử lần lượt từ #1 → #4 và tự chuyển sang nguồn kế tiếp nếu lỗi hoặc hết hạn mức.")
                    .font(type_::LABEL)
                    .color(t.text_secondary)
                    .wrap(),
            );
        for (idx, item_id) in order.iter().enumerate() {
            let (ready, detail) = if item_id == "local" {
                (
                    s.local_llm.is_local_configured(),
                    if s.local_llm.is_local_configured() {
                        format!("Sẵn sàng ({})", s.local_llm.model)
                    } else {
                        "Chưa cấu hình URL/model".to_owned()
                    },
                )
            } else if let Some(prov) = crate::features::priority_id_to_provider(item_id) {
                let has = s.key_hints.contains_key(&prov);
                (
                    has,
                    if has {
                        format!("Đã có key · {}", s.ai_settings.model(prov))
                    } else {
                        "Chưa có API key".to_owned()
                    },
                )
            } else {
                (false, String::new())
            };
            let mut r = row()
                .key(format!("prio-row-{item_id}"))
                .w_full()
                .px(space::S2)
                .py(6.0)
                .gap(space::S2)
                .items_center()
                .radius(radius::SM)
                .fill(t.bg)
                .border(1.0, t.card_border)
                .child(
                    el().w(22.0)
                        .h(22.0)
                        .radius(999.0)
                        .center()
                        .fill(if idx == 0 { ACCENT } else { t.card })
                        .border(1.0, if idx == 0 { ACCENT } else { t.card_border })
                        .child(
                            text(format!("{}", idx + 1))
                                .font(type_::LABEL)
                                .color(if idx == 0 {
                                    Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }
                                } else {
                                    t.text_secondary
                                }),
                        ),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(text(crate::features::priority_item_label(item_id)).font(type_::LABEL).color(t.text))
                        .child(
                            text(detail)
                                .font(type_::LABEL)
                                .color(if ready { OK_GREEN } else { t.text_secondary }),
                        ),
                );
            if idx > 0 {
                r = r.child(btn(format!("prio-up-{item_id}"), "↑", false, t, move |s, _| {
                    s.local_llm.move_priority(idx, -1);
                    crate::features::save_local_llm(&s.backend.data_dir, &s.local_llm);
                }));
            }
            if idx + 1 < total {
                r = r.child(btn(format!("prio-dn-{item_id}"), "↓", false, t, move |s, _| {
                    s.local_llm.move_priority(idx, 1);
                    crate::features::save_local_llm(&s.backend.data_dir, &s.local_llm);
                }));
            }
            prio_card = prio_card.child(r);
        }
        page = page.child(prio_card);
    }

    match routing_mode {
        crate::features::AiRoutingMode::Cloud => {
            page = page.child(cloud_card).child(style_row);
        }
        crate::features::AiRoutingMode::Local => {
            page = page.child(local_llm_card).child(style_row);
        }
        crate::features::AiRoutingMode::Hybrid => {
            page = page.child(local_llm_card).child(cloud_card).child(style_row);
        }
    }
    page
}

fn settings_minutes(s: &State, t: tok::Theme) -> El {
    let enabled = s.backend.workspace.templates_enabled();
    let xlsx = s
        .backend
        .workspace
        .template_name(TemplateFormat::Excel)
        .unwrap_or_else(|| "Mặc định".into());
    let docx = s
        .backend
        .workspace
        .template_name(TemplateFormat::Docx)
        .unwrap_or_else(|| "Mặc định".into());
    let mut columns = s.backend.workspace.active_template_columns();
    if columns.is_empty() {
        columns = vec![
            "STT".into(),
            "Chủ đề".into(),
            "Nội dung thống nhất".into(),
            "Ghi chú".into(),
        ];
    }

    // Live template preview table (matches Tauri template preview)
    let mut header_row = row()
        .w_full()
        .padding(space::S2)
        .gap(space::S2)
        .fill(if s.dark_mode { t.bg } else { PAPER_LIGHT })
        .border(1.0, t.card_border);
    let mut sample_row_1 = row()
        .w_full()
        .padding(space::S2)
        .gap(space::S2)
        .fill(t.card)
        .border(1.0, t.card_border);
    let mut sample_row_2 = row()
        .w_full()
        .padding(space::S2)
        .gap(space::S2)
        .fill(if s.dark_mode { t.card } else { Color { r: 0.973, g: 0.980, b: 0.988, a: 1.0 } })
        .border(1.0, t.card_border);

    let sample_vals_1 = ["1", "Kiến trúc Semantic Layer", "Thống nhất luồng Sources → DW → Semantic Layer → Analytics", "Slide 1"];
    let sample_vals_2 = ["2", "Kế hoạch triển khai Q2", "Hoàn thiện tài liệu đặc tả & chốt đầu mối phụ trách", "Hạn: Thứ 6"];

    for (i, col_name) in columns.iter().enumerate() {
        let w_grow = if i == 0 { 0.35 } else if i == 2 { 1.6 } else { 1.0 };
        header_row = header_row.child(
            text(col_name.clone())
                .font(type_::LABEL)
                .color(t.text)
                .grow(w_grow)
                .min_w(0.0)
                .truncate(),
        );
        sample_row_1 = sample_row_1.child(
            text(sample_vals_1.get(i).copied().unwrap_or("Nội dung mẫu…").to_owned())
                .font(type_::BODY)
                .color(t.text_secondary)
                .grow(w_grow)
                .min_w(0.0)
                .wrap(),
        );
        sample_row_2 = sample_row_2.child(
            text(sample_vals_2.get(i).copied().unwrap_or("Nội dung mẫu…").to_owned())
                .font(type_::BODY)
                .color(t.text_secondary)
                .grow(w_grow)
                .min_w(0.0)
                .wrap(),
        );
    }

    let preview_card = col()
        .w_full()
        .padding(space::S3)
        .gap(space::S2)
        .radius(radius::MD)
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(
            row()
                .w_full()
                .items_center()
                .child(text("Xem trước cấu trúc bảng biên bản").font(type_::LABEL).color(ACCENT).grow(1.0))
                .child(text(format!("{} cột đang áp dụng", columns.len())).font(type_::LABEL).color(t.text_secondary)),
        )
        .child(
            col()
                .w_full()
                .radius(radius::SM)
                .border(1.0, t.card_border)
                .child(header_row)
                .child(sample_row_1)
                .child(sample_row_2),
        );

    // Summary Profiles section
    let mut profiles_card = col()
        .w_full()
        .padding(space::S3)
        .gap(space::S2)
        .radius(radius::MD)
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(space::S2)
                .child(text("Hồ sơ biên bản (Summary Profiles)").font(type_::LABEL).color(t.text).grow(1.0))
                .child(tab_pill(
                    "sprof-en",
                    if s.summary_profiles.enabled { "✓ Đang bật" } else { "○ Đang tắt" },
                    s.summary_profiles.enabled,
                    t,
                    |s| {
                        if let Ok(cfg) = s.backend.workspace.set_profiles_enabled(!s.summary_profiles.enabled) {
                            s.summary_profiles = cfg;
                        }
                    },
                ))
                .child(action_ibtn(s, "sprof-sample", Icon::FileText, "Xuất file mẫu", false, false, t, |_, tx| {
                    const SAMPLE_PROFILE_MD: &str = "\
# Hồ sơ biên bản họp dự án & sản phẩm

## Mục tiêu
Tóm tắt cuộc họp ngắn gọn, chính xác, bám sát nội dung thực tế trong bản ghi để nhóm có thể triển khai ngay sau buổi họp.

## Giọng văn & Quy tắc trình bày
- Viết tiếng Việt tự nhiên, súc tích, ưu tiên gạch đầu dòng.
- Giữ nguyên thuật ngữ chuyên môn tiếng Anh (ví dụ: API, Sprint, Semantic Layer, Deploy, QA, KPI...).
- Không tự suy diễn hoặc thêm thông tin không xuất hiện trong bản ghi.
- Nếu một quyết định hoặc đầu việc chưa rõ người phụ trách / thời hạn, ghi rõ ở mục **Cần xác nhận**.

## Các nội dung bắt buộc trích xuất
1. **Tóm tắt chung (2–3 câu):** Mục đích buổi họp và kết luận quan trọng nhất.
2. **Nội dung trao đổi chính:** Các chủ đề, phân tích, phương án đã bàn luận (nhóm theo từng chủ đề rõ ràng).
3. **Bảng hạng mục thống nhất:**
   - **Hạng mục:** Tên vấn đề / tính năng / đầu mục.
   - **Nội dung thống nhất:** Phương án đã chốt hoặc hướng xử lý.
   - **Ghi chú:** Mốc thời gian tham chiếu, tên slide hoặc lưu ý đi kèm.
4. **Việc cần làm (Action Items):** Ghi rõ nội dung công việc, người phụ trách (@tên) và thời hạn nếu được nhắc tới.
5. **Cần xác nhận / Rủi ro:** Các điểm còn mở, phụ thuộc bên thứ ba hoặc cần chốt ở buổi họp tiếp theo.
";
                    let opts = FileDialogOptions {
                        title: "Lưu file mẫu hồ sơ biên bản (.md)".into(),
                        file_name: Some("mau-ho-so-bien-ban.md".into()),
                        filters: vec![("Markdown".into(), vec!["md".into()])],
                        ..Default::default()
                    };
                    tx.save_file(opts, |s: &mut State, res, tx| {
                        if let Ok(Some(path)) = res {
                            match std::fs::write(&path, SAMPLE_PROFILE_MD) {
                                Ok(()) => {
                                    s.btn_flash("sprof-sample", "✓ Đã xuất mẫu", false);
                                    s.set_status("Đã xuất file mẫu hồ sơ biên bản (.md).", false);
                                    let _ = tx.reveal_path(&path);
                                }
                                Err(e) => {
                                    s.btn_flash("sprof-sample", "✕ Lỗi xuất", true);
                                    s.set_status(format!("Không xuất được file mẫu: {e}"), true);
                                }
                            }
                        }
                    });
                }))
                .child(action_ibtn(s, "sprof-imp", Icon::Plus, "Nhập hồ sơ (.md/.txt)", false, false, t, |_, tx| {
                    let opts = FileDialogOptions {
                        title: "Nhập hồ sơ biên bản (.md, .txt)".into(),
                        filters: vec![("Markdown / Văn bản".into(), vec!["md".into(), "markdown".into(), "txt".into()])],
                        ..Default::default()
                    };
                    tx.open_files(opts, |s: &mut State, res, _| {
                        if let Ok(Some(files)) = res
                            && let Some(first) = files.first()
                        {
                            match s.backend.workspace.import_summary_profile(first) {
                                Ok(cfg) => {
                                    s.summary_profiles = cfg;
                                    s.btn_flash("sprof-imp", "✓ Đã nhập", false);
                                    s.set_status("Đã nhập hồ sơ biên bản mới.", false);
                                }
                                Err(e) => {
                                    s.btn_flash("sprof-imp", "✕ Lỗi nhập", true);
                                    s.set_status(e, true);
                                }
                            }
                        }
                    });
                })),
        );
    if s.summary_profiles.custom.is_empty() {
        profiles_card = profiles_card.child(
            text("Chưa có hồ sơ riêng. Bấm 'Xuất file mẫu' để tải mẫu .md về chỉnh sửa, rồi bấm 'Nhập hồ sơ (.md/.txt)'.")
                .font(type_::BODY)
                .color(t.text_secondary)
                .wrap(),
        );
    } else {
        for p in &s.summary_profiles.custom {
            let pid = p.id.clone();
            let pid_del = p.id.clone();
            let is_sel = s.summary_profiles.active_id == p.id;
            profiles_card = profiles_card.child(
                row()
                    .key(format!("sp-item-{}", p.id))
                    .w_full()
                    .padding(space::S2)
                    .items_center()
                    .gap(space::S2)
                    .radius(radius::SM)
                    .fill(t.bg)
                    .border(1.0, if is_sel { ACCENT } else { t.card_border })
                    .child(text(p.name.clone()).font(type_::BODY).color(t.text).grow(1.0).truncate())
                    .child(btn(format!("sp-sel-{}", p.id), if is_sel { "✓ Đang chọn" } else { "Chọn" }, is_sel, t, move |s, _| {
                        if let Ok(cfg) = s.backend.workspace.select_summary_profile(&pid) {
                            s.summary_profiles = cfg;
                            s.set_status("Đã đổi hồ sơ biên bản mặc định.", false);
                        }
                    }))
                    .child(btn(format!("sp-del-{}", p.id), "Xoá", false, t, move |s, _| {
                        if let Ok(cfg) = s.backend.workspace.delete_summary_profile(&pid_del) {
                            s.summary_profiles = cfg;
                            s.set_status("Đã xoá hồ sơ biên bản.", false);
                        }
                    })),
            );
        }
    }

    col()
        .w_full()
        .gap(space::S3)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(space::S2)
                .child(tab_pill(
                    "tpl-toggle",
                    if enabled { "✓ Đang dùng mẫu riêng Excel/Word" } else { "○ Đang dùng mẫu mặc định" },
                    enabled,
                    t,
                    |s| {
                        let next = !s.backend.workspace.templates_enabled();
                        let _ = s.backend.workspace.set_templates_enabled(next);
                    },
                ))
                .child(action_ibtn(s, "tpl-import", Icon::Plus, "Nhập file mẫu (.xlsx/.docx)", false, false, t, |_, tx| {
                    let opts = FileDialogOptions {
                        title: "Chọn file mẫu biên bản".into(),
                        filters: vec![("Mẫu".into(), vec!["xlsx".into(), "docx".into()])],
                        ..Default::default()
                    };
                    tx.open_files(opts, |s: &mut State, res, _| {
                        if let Ok(Some(files)) = res
                            && let Some(first) = files.first()
                        {
                            match s.backend.workspace.import_template(first) {
                                Ok((_, name)) => {
                                    s.btn_flash("tpl-import", "✓ Đã nhập mẫu", false);
                                    s.set_status(format!("Đã nhập mẫu: {name}"), false);
                                }
                                Err(e) => {
                                    s.btn_flash("tpl-import", "✕ Nhập lỗi", true);
                                    s.set_status(e, true);
                                }
                            }
                        }
                    });
                }))
                .child(action_btn(s, "tpl-reset", "Khôi phục mặc định", false, false, t, |s, _| {
                    let _ = s.backend.workspace.reset_template(TemplateFormat::Excel);
                    let _ = s.backend.workspace.reset_template(TemplateFormat::Docx);
                    s.btn_flash("tpl-reset", "✓ Đã khôi phục", false);
                    s.set_status("Đã khôi phục mẫu biên bản mặc định.", false);
                })),
        )
        .child(
            row()
                .w_full()
                .gap(space::S2)
                .child(
                    col()
                        .grow(1.0)
                        .padding(space::S3)
                        .gap(space::S1)
                        .radius(radius::MD)
                        .fill(t.card)
                        .border(1.0, t.card_border)
                        .child(text("Mẫu Excel (.xlsx)").font(type_::LABEL).color(t.text_secondary))
                        .child(text(xlsx).font(type_::BODY).color(t.text)),
                )
                .child(
                    col()
                        .grow(1.0)
                        .padding(space::S3)
                        .gap(space::S1)
                        .radius(radius::MD)
                        .fill(t.card)
                        .border(1.0, t.card_border)
                        .child(text("Mẫu Word (.docx)").font(type_::LABEL).color(t.text_secondary))
                        .child(text(docx).font(type_::BODY).color(t.text)),
                ),
        )
        .child(preview_card)
        .child(profiles_card)
}

fn settings_glossary(s: &State, t: tok::Theme) -> El {
    let add_row = col()
        .w_full()
        .gap(space::S1)
        .child(
            row()
                .w_full()
                .flex_wrap()
                .gap(space::S2)
                .child(
                    el().w(180.0).h(30.0).px(space::S2).radius(radius::MD).fill(t.card).border(1.0, t.card_border).center_y()
                        .child(text_input(&s.glossary_correct_edit, type_::BODY).key("gl-correct").w_full().label("Từ đúng").placeholder("Từ đúng (vd: LCN)…", t.text_secondary).color(t.text).on_edit(|s: &mut State| &mut s.glossary_correct_edit)),
                )
                .child(
                    el().w(200.0).h(30.0).px(space::S2).radius(radius::MD).fill(t.card).border(1.0, t.card_border).center_y()
                        .child(text_input(&s.glossary_heard_edit, type_::BODY).key("gl-heard").w_full().label("Hay nghe nhầm").placeholder("Hay nghe nhầm (vd: el xi en)…", t.text_secondary).color(t.text).on_edit(|s: &mut State| &mut s.glossary_heard_edit)),
                )
                .child(
                    el().grow(1.0).min_w(180.0).h(30.0).px(space::S2).radius(radius::MD).fill(t.card).border(1.0, t.card_border).center_y()
                        .child(text_input(&s.glossary_note_edit, type_::BODY).key("gl-note").w_full().label("Mô tả cho AI").placeholder("Mô tả / giải thích để AI hiểu đúng ngữ cảnh…", t.text_secondary).color(t.text).on_edit(|s: &mut State| &mut s.glossary_note_edit)),
                ),
        )
        .child(
            row()
                .w_full()
                .flex_wrap()
                .gap(space::S2)
                .child(action_btn(s, "gl-add", "+ Thêm thuật ngữ", true, s.glossary_correct_edit.text.trim().is_empty(), t, |s, _| {
                    let c = s.glossary_correct_edit.text.trim().to_owned();
                    if c.is_empty() {
                        return;
                    }
                    let heard = s.glossary_heard_edit.text.trim().to_owned();
                    let note = s.glossary_note_edit.text.trim().to_owned();
                    s.glossary.push(Term { correct: c, heard_as: heard, note });
                    let _ = s.backend.workspace.save_glossary(&s.glossary);
                    s.glossary_correct_edit = TextEdit::new("");
                    s.glossary_heard_edit = TextEdit::new("");
                    s.glossary_note_edit = TextEdit::new("");
                    s.btn_flash("gl-add", "✓ Đã thêm", false);
                    s.set_status("Đã lưu thuật ngữ mới kèm mô tả cho AI.", false);
                }))
                .child(action_btn(s, "gl-import", "Nhập CSV", false, false, t, |_, tx| {
                    let opts = FileDialogOptions {
                        title: "Nhập từ điển (.csv)".into(),
                        filters: vec![("CSV".into(), vec!["csv".into()])],
                        ..Default::default()
                    };
                    tx.open_files(opts, |s: &mut State, res, _| {
                        if let Ok(Some(files)) = res
                            && let Some(first) = files.first()
                        {
                            match s.backend.workspace.import_glossary(&s.glossary, first) {
                                Ok(merged) => {
                                    s.glossary = merged;
                                    s.btn_flash("gl-import", "✓ Đã nhập", false);
                                    s.set_status("Đã nhập từ điển từ CSV.", false);
                                }
                                Err(e) => {
                                    s.btn_flash("gl-import", "✕ Lỗi nhập", true);
                                    s.set_status(e, true);
                                }
                            }
                        }
                    });
                }))
                .child(action_btn(s, "gl-export", "Xuất CSV", false, s.glossary.is_empty(), t, |_, tx| {
                    let opts = FileDialogOptions {
                        title: "Xuất từ điển (.csv)".into(),
                        file_name: Some("glossary.csv".into()),
                        filters: vec![("CSV".into(), vec!["csv".into()])],
                        ..Default::default()
                    };
                    tx.save_file(opts, |s: &mut State, res, tx| {
                        if let Ok(Some(path)) = res {
                            match s.backend.workspace.export_glossary(&s.glossary, &path) {
                                Ok(()) => {
                                    s.btn_flash("gl-export", "✓ Đã xuất", false);
                                    s.set_status("Đã xuất từ điển ra CSV.", false);
                                    let _ = tx.reveal_path(&path);
                                }
                                Err(e) => {
                                    s.btn_flash("gl-export", "✕ Lỗi xuất", true);
                                    s.set_status(e, true);
                                }
                            }
                        }
                    });
                })),
        );

    let mut list = col().w_full().gap(space::S1).child(add_row);
    for (i, term) in s.glossary.iter().enumerate() {
        let mut info = col().grow(1.0).min_w(0.0).gap(2.0).child(
            text(if term.heard_as.is_empty() {
                term.correct.clone()
            } else {
                format!("{} ← {}", term.correct, term.heard_as)
            })
            .font(type_::LABEL)
            .color(t.text)
            .wrap(),
        );
        if !term.note.trim().is_empty() {
            info = info.child(
                text(term.note.clone())
                    .font(type_::BODY)
                    .color(t.text_secondary)
                    .wrap(),
            );
        }
        list = list.child(
            row()
                .key(format!("gl-item-{i}"))
                .w_full()
                .padding(space::S2)
                .items_center()
                .gap(space::S2)
                .radius(radius::SM)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(info)
                .child(btn(format!("gl-rm-{i}"), "Xoá", false, t, move |s, _| {
                    if i < s.glossary.len() {
                        s.glossary.remove(i);
                        let _ = s.backend.workspace.save_glossary(&s.glossary);
                    }
                })),
        );
    }
    list
}

fn settings_mcp(s: &State, t: tok::Theme) -> El {
    let any_off = s.mcp_status.clients.iter().any(|c| !c.asr_studio);
    let mut card = col()
        .w_full()
        .padding(space::S3)
        .gap(space::S2)
        .radius(radius::MD)
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(
            row()
                .items_center()
                .gap(space::S2)
                .child(text("Ứng dụng AI trên máy này").font(type_::LABEL).color(t.text).grow(1.0))
                .child(if any_off {
                    action_btn(s, "mcp-all", "Kết nối tất cả", true, false, t, |s, _| {
                        match s.backend.install_mcp_client("all") {
                            Ok(v) => {
                                s.mcp_status = v;
                                s.btn_flash("mcp-all", "✓ Đã kết nối", false);
                                s.set_status("Đã kết nối tất cả ứng dụng AI.", false);
                            }
                            Err(e) => {
                                s.btn_flash("mcp-all", "✕ Lỗi", true);
                                s.set_status(e, true);
                            }
                        }
                    })
                } else {
                    text("✓ Tất cả đã sẵn sàng").font(type_::LABEL).color(OK_GREEN)
                }),
        );

    for c in &s.mcp_status.clients {
        let cid = c.id.clone();
        let cname = c.name.clone();
        let k_inst = format!("mcp-inst-{cid}");
        let k_inst_cb = k_inst.clone();
        card = card.child(
            row()
                .key(format!("mcp-c-{cid}"))
                .w_full()
                .padding(space::S2)
                .items_center()
                .radius(radius::SM)
                .fill(t.bg)
                .border(1.0, t.card_border)
                .child(text(cname.clone()).font(type_::BODY).color(t.text).grow(1.0))
                .child(if c.asr_studio {
                    text("✓ Đã kết nối").font(type_::LABEL).color(OK_GREEN)
                } else {
                    action_btn(s, k_inst, "Kết nối ngay", true, false, t, move |s, _| {
                        match s.backend.install_mcp_client(&cid) {
                            Ok(v) => {
                                s.mcp_status = v;
                                s.btn_flash(k_inst_cb.clone(), "✓ Đã kết nối", false);
                                s.set_status(format!("Đã kết nối {cname}."), false);
                            }
                            Err(e) => {
                                s.btn_flash(k_inst_cb.clone(), "✕ Lỗi", true);
                                s.set_status(e, true);
                            }
                        }
                    })
                }),
        );
    }

    let gn_url = s.mcp_status.goodnotes_url.clone();
    let cfg_json = s.mcp_status.config_json.clone();
    let cfg_copy = cfg_json.clone();
    col()
        .w_full()
        .gap(space::S3)
        .child(card)
        .child(
            row()
                .w_full()
                .padding(space::S3)
                .items_center()
                .gap(space::S2)
                .radius(radius::MD)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(text(format!("Goodnotes MCP: {gn_url}")).font(type_::BODY).color(t.text).grow(1.0).truncate())
                .child(action_btn(s, "mcp-copy-gn", "Chép URL Goodnotes", false, false, t, move |s, tx| {
                    tx.copy(gn_url.clone());
                    s.btn_flash("mcp-copy-gn", "✓ Đã sao chép", false);
                    s.set_status("Đã sao chép URL Goodnotes MCP.", false);
                })),
        )
        .child(
            col()
                .w_full()
                .padding(space::S3)
                .gap(space::S2)
                .radius(radius::MD)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .gap(space::S2)
                        .child(text("Cấu hình JSON thủ công (MCP)").font(type_::LABEL).color(t.text).grow(1.0))
                        .child(action_btn(s, "mcp-open-data", "Mở thư mục dữ liệu", false, false, t, |s, tx| {
                            let dir = s.backend.output_dir.clone();
                            let _ = tx.open_path(&dir);
                            s.btn_flash("mcp-open-data", "✓ Đã mở", false);
                        }))
                        .child(action_btn(s, "mcp-copy-json", "Chép JSON", false, false, t, move |s, tx| {
                            tx.copy(cfg_copy.clone());
                            s.btn_flash("mcp-copy-json", "✓ Đã chép JSON", false);
                            s.set_status("Đã sao chép cấu hình MCP JSON.", false);
                        })),
                )
                .child(
                    col()
                        .w_full()
                        .padding(space::S2)
                        .radius(radius::SM)
                        .fill(t.bg)
                        .border(1.0, t.card_border)
                        .child(text(cfg_json).font(type_::LABEL).color(t.text_secondary).wrap()),
                ),
        )
}

fn settings_storage(s: &State, t: tok::Theme) -> El {
    let mut col_box = col().w_full().gap(space::S2).child(
        row()
            .w_full()
            .padding(space::S2)
            .items_center()
            .gap(space::S2)
            .radius(radius::MD)
            .fill(t.card)
            .border(1.0, t.card_border)
            .child(
                text(format!("Thư mục xuất: {}", s.backend.output_dir.display()))
                    .font(type_::BODY)
                    .color(t.text)
                    .grow(1.0)
                    .truncate(),
            )
            .child(action_ibtn(s, "st-open-out", Icon::Folder, "Mở thư mục xuất", true, false, t, |s, tx| {
                let dir = s.backend.output_dir.clone();
                let _ = std::fs::create_dir_all(&dir);
                let _ = tx.open_path(&dir);
                s.btn_flash("st-open-out", "✓ Đã mở", false);
            })),
    );
    if let Some(ref st) = s.storage_stats {
        let bucket = |key: &'static str, label: &'static str, files: usize, bytes: u64, target: CleanupTarget| {
            let k_clr = format!("clr-{key}");
            let k_clr_cb = k_clr.clone();
            row()
                .key(key)
                .w_full()
                .padding(space::S2)
                .items_center()
                .radius(radius::SM)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(
                    text(format!("{label}: {files} file ({:.1} MB)", bytes as f64 / 1_048_576.0))
                        .font(type_::BODY)
                        .color(t.text)
                        .grow(1.0),
                )
                .child(action_btn(s, k_clr, "Dọn", false, files == 0, t, move |s, _| {
                    let active: Vec<u64> = s.jobs.iter().filter(|j| j.state.is_active()).map(|j| j.id).collect();
                    let _ = s.backend.workspace.clear_storage(&s.backend.output_dir, target, &active);
                    s.refresh_settings();
                    s.btn_flash(k_clr_cb.clone(), "✓ Đã dọn", false);
                    s.set_status("Đã dọn dung lượng.", false);
                }))
        };
        col_box = col_box
            .child(bucket("st-cache", "Bộ nhớ đệm (cache)", st.cache.files, st.cache.bytes, CleanupTarget::Cache))
            .child(bucket("st-clean", "Bản làm sạch", st.cleaned.files, st.cleaned.bytes, CleanupTarget::Cleaned))
            .child(bucket("st-diag", "Sơ đồ", st.diagrams.files, st.diagrams.bytes, CleanupTarget::Diagrams))
            .child(bucket("st-tr", "Bản chép lời", st.transcripts.files, st.transcripts.bytes, CleanupTarget::Transcripts));
    }
    col_box = col_box.child(
        row()
            .key("st-backup-card")
            .w_full()
            .padding(space::S3)
            .items_center()
            .gap(space::S2)
            .radius(radius::MD)
            .fill(t.card)
            .border(1.0, t.card_border)
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(2.0)
                    .child(text("Sao lưu & Khôi phục toàn bộ dữ liệu (Manifest JSON)").font(type_::LABEL).color(t.text))
                    .child(text("Gom bản chép, biên bản, sơ đồ, ngữ cảnh, dấu trang và từ điển để chuyển máy an toàn.").font(type_::BODY).color(t.text_secondary).wrap()),
            )
            .child(action_btn(s, "st-bk-exp", "Xuất gói sao lưu…", true, false, t, |_, tx| {
                let opts = FileDialogOptions {
                    title: "Xuất gói sao lưu A-Sir".into(),
                    file_name: Some("a-sir-backup.json".into()),
                    filters: vec![("JSON".into(), vec!["json".into()])],
                    ..Default::default()
                };
                tx.save_file(opts, |s: &mut State, res, tx| {
                    if let Ok(Some(path)) = res {
                        match crate::features::export_workspace_backup(&s.backend, &s.jobs, &s.bookmarks, &path) {
                            Ok(n) => {
                                s.btn_flash("st-bk-exp", format!("✓ Đã xuất {n} bản ghi"), false);
                                s.set_status(format!("Đã xuất gói sao lưu gồm {n} bản ghi."), false);
                                let _ = tx.reveal_path(&path);
                            }
                            Err(e) => {
                                s.btn_flash("st-bk-exp", "✕ Xuất lỗi", true);
                                s.set_status(e, true);
                            }
                        }
                    }
                });
            }))
            .child(action_btn(s, "st-bk-imp", "Khôi phục từ gói…", false, false, t, |_, tx| {
                let opts = FileDialogOptions {
                    title: "Chọn gói sao lưu A-Sir (.json)".into(),
                    filters: vec![("JSON".into(), vec!["json".into()])],
                    ..Default::default()
                };
                tx.open_files(opts, |s: &mut State, res, _| {
                    if let Ok(Some(files)) = res
                        && let Some(first) = files.first()
                    {
                        match crate::features::import_workspace_backup(&s.backend, &mut s.bookmarks, first) {
                            Ok((imp, skip)) => {
                                s.jobs = s.backend.runner.jobs();
                                s.groups = s.backend.runner.groups();
                                s.refresh_settings();
                                s.refresh_tasks_and_insights();
                                s.btn_flash("st-bk-imp", format!("✓ Nhập {imp}"), false);
                                s.set_status(format!("Đã khôi phục {imp} bản ghi (bỏ qua {skip} bản trùng tên)."), false);
                            }
                            Err(e) => {
                                s.btn_flash("st-bk-imp", "✕ Lỗi nhập", true);
                                s.set_status(e, true);
                            }
                        }
                    }
                });
            })),
    );
    col_box
}

/// Runs queued `[[ACTION:...]]` commands from Hỏi AI one at a time, waiting for each long AI job
/// (làm sạch → biên bản → sơ đồ) to finish before starting the next. Returns true while work remains.
pub fn pump_chat_actions(s: &mut State) -> bool {
    if s.chat_action_queue.is_empty() {
        return false;
    }
    if s.is_btn_busy("ai-clean-run") || s.is_btn_busy("note-gen") || s.is_btn_busy("diag-gen") {
        return true;
    }
    let (id, action) = s.chat_action_queue.remove(0);
    use crate::features::ChatAppAction as A;
    match action {
        A::CleanTranscript => {
            s.record_tab = RecordTab::AiClean;
            trigger_ai_clean(s, id);
        }
        A::GenerateNote { mode } => {
            if let Some(m) = mode {
                s.note_output_mode = m;
            }
            s.record_tab = RecordTab::Note;
            trigger_note_generate(s, id, mode);
        }
        A::GenerateDiagram { strategy } => {
            if let Some(st) = strategy
                && diagram_ui::DIAGRAM_STRATEGIES.iter().any(|d| d.id == st)
            {
                s.diagram_strategy = st;
            }
            s.record_tab = RecordTab::Diagram;
            trigger_diagram_generate(s, id, false);
        }
        A::SyncGlossary => {
            if let Some(cur) = s.note_json.clone() {
                let terms = s.backend.workspace.glossary();
                let res = asr_core::summary::sync_note_value_glossary(cur, &terms);
                let html = note_value_to_email_html(&res.draft);
                if let Ok(tr) = s.backend.runner.transcript(id) {
                    let _ = tr.save_note(&res.draft, &html);
                }
                s.note_json = Some(res.draft);
            }
        }
        A::AddBookmark { timestamp, note } => {
            let secs = parse_timestamp_seconds(&timestamp);
            let excerpt = s
                .transcript_lines
                .iter()
                .filter(|l| parse_timestamp_seconds(&l.start) <= secs + 0.5)
                .last()
                .or_else(|| s.transcript_lines.first())
                .map(|l| l.text.chars().take(120).collect::<String>())
                .unwrap_or_default();
            s.add_bookmark(id, timestamp, secs, note, excerpt);
        }
        A::PlayAudio { seconds, .. } => {
            s.play_audio_at(id, seconds);
        }
        A::SwitchTab(tab) => {
            s.record_tab = match tab.as_str() {
                "transcript" | "banchep" => RecordTab::Transcript,
                "context" | "ngucanh" => RecordTab::Context,
                "clean" | "ai_clean" | "lamsach" => RecordTab::AiClean,
                "note" | "bienban" => RecordTab::Note,
                "diagram" | "sodo" => RecordTab::Diagram,
                _ => s.record_tab,
            };
        }
        A::RenameRecording(name) => {
            if s.backend.runner.rename_job(id, &name).is_ok() {
                s.jobs = s.backend.runner.jobs();
            }
        }
    }
    !s.chat_action_queue.is_empty() || s.is_btn_busy("ai-clean-run") || s.is_btn_busy("note-gen") || s.is_btn_busy("diag-gen")
}

fn chat_tab(s: &State, id: u64, t: tok::Theme) -> El {
    let msgs = s.chat_messages.get(&id).cloned().unwrap_or_default();
    let has_audio = s.audio_path.is_some();
    let privacy_lbl = match s.local_llm.effective_mode() {
        crate::features::AiRoutingMode::Local => {
            format!("🔒 Local AI ({}) — dữ liệu xử lý hoàn toàn tại máy", s.local_llm.model)
        }
        crate::features::AiRoutingMode::Cloud => {
            format!("☁ Cloud AI ({}) — chỉ gửi bản ghi này khi bạn bấm Gửi", s.backend.active_provider().label())
        }
        crate::features::AiRoutingMode::Hybrid => {
            let chain = s.local_llm.normalized_priority().join(" → ");
            format!("⚡ Hybrid ({chain}) — tự động dự phòng theo thứ tự ưu tiên")
        }
    };

    let send_question = move |s: &mut State, q_override: Option<String>| {
        if s.is_btn_busy("chat-send") {
            return;
        }
        let q = q_override.unwrap_or_else(|| s.chat_input_edit.text.trim().to_owned());
        if q.is_empty() {
            return;
        }
        s.chat_input_edit = TextEdit::new("");
        let history = s.chat_messages.entry(id).or_default();
        history.push(crate::features::ChatMessage {
            is_user: true,
            sender: "Bạn".into(),
            content: q.clone(),
        });
        let history_snap = history.clone();
        let backend = s.backend.clone();
        let local_cfg = s.local_llm.clone();
        let bms = s.bookmarks.get(&id).cloned().unwrap_or_default();
        let handle = s.handle.clone();
        s.btn_busy("chat-send", "Đang trả lời…");
        s.start_working("Đang hỏi AI về bản ghi…", 12);
        std::thread::spawn(move || {
            let res = (|| -> Result<(String, String), String> {
                let tr = backend.runner.transcript(id)?;
                let text = tr
                    .read_ai_cleaned()
                    .ok()
                    .flatten()
                    .filter(|x| !x.trim().is_empty())
                    .unwrap_or_else(|| tr.text().unwrap_or_default());
                let ctx = backend.workspace.context_store().load(id);
                let att_summary = if ctx.attachments.is_empty() {
                    String::new()
                } else {
                    let names: Vec<String> = ctx
                        .attachments
                        .iter()
                        .map(|a| format!("{} ({} KB)", a.name, a.bytes / 1024))
                        .collect();
                    format!("Tệp đính kèm: {}", names.join(", "))
                };
                let note_md = tr
                    .note()
                    .ok()
                    .flatten()
                    .map(|val| note_value_to_markdown("", &val))
                    .unwrap_or_default();
                let diag_summary = tr
                    .diagram()
                    .ok()
                    .flatten()
                    .map(|val| crate::features::summarize_diagram_for_chat(&val))
                    .unwrap_or_default();
                crate::features::ask_recording_chat_with_backend(
                    &backend,
                    &local_cfg,
                    &text,
                    &ctx.notes,
                    &att_summary,
                    &note_md,
                    &diag_summary,
                    &bms,
                    &history_snap,
                    &q,
                )
            })();
            if let Some(h) = handle {
                h.update(move |s, _| {
                    s.stop_working();
                    match res {
                        Ok((sender, answer)) => {
                            let (clean_text, actions) = crate::features::parse_chat_actions(&answer);
                            let shown = if clean_text.is_empty() && !actions.is_empty() {
                                "Đã nhận lệnh.".to_owned()
                            } else {
                                clean_text
                            };
                            let list = s.chat_messages.entry(id).or_default();
                            list.push(crate::features::ChatMessage {
                                is_user: false,
                                sender,
                                content: shown,
                            });
                            if !actions.is_empty() {
                                let steps: Vec<String> = actions
                                    .iter()
                                    .enumerate()
                                    .map(|(i, a)| format!("{}. {}", i + 1, a.summary_label()))
                                    .collect();
                                list.push(crate::features::ChatMessage {
                                    is_user: false,
                                    sender: "⚡ A-Sir thực thi".into(),
                                    content: steps.join("\n"),
                                });
                                for a in actions {
                                    s.chat_action_queue.push((id, a));
                                }
                                pump_chat_actions(s);
                            }
                            s.btn_flash("chat-send", "✓ Đã trả lời", false);
                        }
                        Err(e) => {
                            s.chat_messages.entry(id).or_default().push(crate::features::ChatMessage {
                                is_user: false,
                                sender: "Hệ thống (Lỗi AI)".into(),
                                content: e.clone(),
                            });
                            s.btn_flash("chat-send", "✕ Lỗi AI", true);
                            s.set_status(format!("Hỏi AI lỗi: {e}"), true);
                        }
                    }
                });
            }
        });
    };

    let quick_chips = row()
        .w_full()
        .flex_wrap()
        .gap(space::S1)
        .child(btn("cq-1", "Các quyết định đã chốt?", false, t, move |s, _| {
            send_question(s, Some("Tóm tắt các quyết định đã chốt trong bản ghi kèm mốc thời gian [MM:SS].".into()));
        }))
        .child(btn("cq-2", "Liệt kê việc cần làm", false, t, move |s, _| {
            send_question(s, Some("Liệt kê toàn bộ việc cần làm, người phụ trách và hạn chót kèm mốc [MM:SS].".into()));
        }))
        .child(btn("cq-3", "Điểm còn mơ hồ?", false, t, move |s, _| {
            send_question(s, Some("Những điểm nào còn chưa rõ hoặc cần xác nhận lại? Trích mốc [MM:SS].".into()));
        }))
        .child(btn("cq-4", "Viết email tóm tắt", false, t, move |s, _| {
            send_question(s, Some("Viết một email tóm tắt ngắn gọn, chuyên nghiệp dựa trên bản ghi này.".into()));
        }))
        .child(btn("cq-5", "⚡ Làm sạch bản chép", false, t, move |s, _| {
            send_question(s, Some("Hãy làm sạch bản chép của bản ghi này bằng AI.".into()));
        }))
        .child(btn("cq-6", "⚡ Tạo biên bản", false, t, move |s, _| {
            send_question(s, Some("Hãy tạo biên bản cho bản ghi này.".into()));
        }))
        .child(btn("cq-7", "⚡ Vẽ sơ đồ", false, t, move |s, _| {
            send_question(s, Some("Hãy vẽ sơ đồ cho bản ghi này.".into()));
        }))
        .child(btn("cq-8", "⚡ Làm sạch → Biên bản → Sơ đồ", false, t, move |s, _| {
            send_question(s, Some("Hãy làm sạch bản chép, sau đó tạo biên bản, rồi vẽ sơ đồ cho bản ghi này.".into()));
        }));

    let mut feed = col().w_full().selection_group(true).padding(space::S2).gap(space::S2);
    if msgs.is_empty() {
        feed = feed.child(
            text("Đặt câu hỏi về bản ghi này — AI sẽ trả lời có căn cứ kèm mốc thời gian [MM:SS] và báo rõ nếu bản ghi không nhắc tới.")
                .font(type_::BODY)
                .color(t.text_secondary)
                .wrap(),
        );
    } else {
        for (mi, m) in msgs.iter().enumerate() {
            let msg_copy = m.content.clone();
            let header_row = row()
                .w_full()
                .items_center()
                .gap(space::S1)
                .child(
                    text(m.sender.clone())
                        .font(type_::LABEL)
                        .color(if m.is_user { ACCENT } else { OK_GREEN })
                        .grow(1.0),
                )
                .child(icon_only_btn(format!("cmsg-cp-{mi}"), Icon::Copy, "Chép nội dung này", false, t, move |s, tx| {
                    tx.copy(msg_copy.clone());
                    s.set_status("Đã sao chép nội dung hội thoại.", false);
                }));
            let mut bubble = col()
                .key(format!("cmsg-{mi}"))
                .w_full()
                .padding(space::S2)
                .gap(space::S2)
                .radius(radius::MD)
                .fill(if m.is_user { ACCENT.alpha(0.10) } else { t.card })
                .border(1.0, if m.is_user { ACCENT.alpha(0.4) } else { t.card_border })
                .child(header_row);

            if m.is_user {
                bubble = bubble.child(text(m.content.clone()).font(type_::BODY).color(t.text).wrap().selectable(true));
            } else {
                for (bi, blk) in crate::chat_preview::parse_chat_blocks(&m.content).into_iter().enumerate() {
                    match blk {
                        crate::chat_preview::ChatBlock::Text(prose) => {
                            bubble = bubble.child(text(prose).font(type_::BODY).color(t.text).wrap().selectable(true));
                        }
                        crate::chat_preview::ChatBlock::Mermaid(code) => {
                            let code_cp = code.clone();
                            let mut card = col()
                                .key(format!("cmsg-{mi}-mmd-{bi}"))
                                .w_full()
                                .padding(space::S2)
                                .gap(space::S2)
                                .radius(radius::MD)
                                .fill(t.bg)
                                .border(1.0, t.card_border);

                            if let Some(prev) = crate::chat_preview::render_mermaid_preview(&code, s.dark_mode) {
                                let svg_open = prev.svg.clone();
                                let aspect = (prev.svg_h / prev.svg_w.max(1.0)).clamp(0.35, 1.35);
                                let preview_h = (640.0 * aspect).clamp(220.0, 440.0);
                                let top_bar = row()
                                    .w_full()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(space::S1)
                                    .child(ico(Icon::Diagram, 14.0, ACCENT))
                                    .child(
                                        text("Xem trước sơ đồ (Mermaid)")
                                            .font(type_::LABEL)
                                            .color(ACCENT)
                                            .grow(1.0),
                                    )
                                    .child(btn(format!("cmsg-{mi}-open-{bi}"), "Mở xem lớn", false, t, move |s, tx| {
                                        let tmp = std::env::temp_dir().join(format!("asir-chat-diagram-{mi}-{bi}.svg"));
                                        if std::fs::write(&tmp, svg_open.as_bytes()).is_ok() {
                                            let _ = tx.open_path(&tmp);
                                        } else {
                                            s.set_status("Không mở được ảnh xem trước sơ đồ.", true);
                                        }
                                    }))
                                    .child(btn(format!("cmsg-{mi}-tab-{bi}"), "Mở tab Sơ đồ", false, t, |s, _| {
                                        s.record_tab = RecordTab::Diagram;
                                    }))
                                    .child(icon_only_btn(format!("cmsg-{mi}-cp-{bi}"), Icon::Copy, "Chép mã Mermaid", false, t, move |_, tx| {
                                        tx.copy(code_cp.clone());
                                    }));
                                card = card
                                    .child(top_bar)
                                    .child(
                                        el().w_full()
                                            .h(preview_h)
                                            .radius(radius::SM)
                                            .pixels_fit(&prev.pixels, SurfaceFit::Fit),
                                    );
                            } else {
                                card = card
                                    .child(
                                        row()
                                            .w_full()
                                            .items_center()
                                            .child(text("Mermaid").font(type_::LABEL).color(t.text_secondary).grow(1.0))
                                            .child(icon_only_btn(format!("cmsg-{mi}-cp-{bi}"), Icon::Copy, "Chép mã", false, t, move |_, tx| {
                                                tx.copy(code_cp.clone());
                                            })),
                                    )
                                    .child(text(code).font(type_::BODY).color(t.text).wrap().selectable(true));
                            }
                            bubble = bubble.child(card);
                        }
                        crate::chat_preview::ChatBlock::Svg(svg_src) => {
                            let svg_cp = svg_src.clone();
                            let svg_open = svg_src.clone();
                            if let Some(prev) = crate::chat_preview::render_svg_preview(&svg_src, s.dark_mode) {
                                let aspect = (prev.svg_h / prev.svg_w.max(1.0)).clamp(0.35, 1.35);
                                let preview_h = (640.0 * aspect).clamp(220.0, 440.0);
                                bubble = bubble.child(
                                    col()
                                        .key(format!("cmsg-{mi}-svg-{bi}"))
                                        .w_full()
                                        .padding(space::S2)
                                        .gap(space::S2)
                                        .radius(radius::MD)
                                        .fill(t.bg)
                                        .border(1.0, t.card_border)
                                        .child(
                                            row()
                                                .w_full()
                                                .items_center()
                                                .gap(space::S1)
                                                .child(text("Xem trước SVG").font(type_::LABEL).color(ACCENT).grow(1.0))
                                                .child(btn(format!("cmsg-{mi}-svgo-{bi}"), "Mở xem lớn", false, t, move |_, tx| {
                                                    let tmp = std::env::temp_dir().join(format!("asir-chat-svg-{mi}-{bi}.svg"));
                                                    if std::fs::write(&tmp, svg_open.as_bytes()).is_ok() {
                                                        let _ = tx.open_path(&tmp);
                                                    }
                                                }))
                                                .child(icon_only_btn(format!("cmsg-{mi}-svgc-{bi}"), Icon::Copy, "Chép SVG", false, t, move |_, tx| {
                                                    tx.copy(svg_cp.clone());
                                                })),
                                        )
                                        .child(el().w_full().h(preview_h).radius(radius::SM).pixels_fit(&prev.pixels, SurfaceFit::Fit)),
                                );
                            }
                        }
                        crate::chat_preview::ChatBlock::Code { lang, code } => {
                            let code_cp = code.clone();
                            let hdr = if lang.is_empty() { "Mã nguồn".to_owned() } else { lang };
                            bubble = bubble.child(
                                col()
                                    .key(format!("cmsg-{mi}-code-{bi}"))
                                    .w_full()
                                    .padding(space::S2)
                                    .gap(space::S1)
                                    .radius(radius::SM)
                                    .fill(t.bg)
                                    .border(1.0, t.card_border)
                                    .child(
                                        row()
                                            .w_full()
                                            .items_center()
                                            .child(text(hdr).font(type_::LABEL).color(t.text_secondary).grow(1.0))
                                            .child(icon_only_btn(format!("cmsg-{mi}-codecp-{bi}"), Icon::Copy, "Chép mã", false, t, move |_, tx| {
                                                tx.copy(code_cp.clone());
                                            })),
                                    )
                                    .child(text(code).font(type_::BODY).color(t.text).wrap().selectable(true)),
                            );
                        }
                    }
                }
            }
            if !m.is_user
                && has_audio
                && let Some((ts_lbl, ts_sec)) = extract_first_timestamp(&m.content)
            {
                bubble = bubble.child(
                    row().child(btn(format!("cmsg-ts-{mi}"), format!("▶ Nghe từ {ts_lbl}"), false, t, move |s, _| {
                        s.play_audio_at(id, ts_sec);
                    })),
                );
            }
            feed = feed.child(bubble);
        }
    }
    if s.is_btn_busy("chat-send") {
        let elapsed = s.working_started.map(|st| st.elapsed().as_secs()).unwrap_or(0);
        feed = feed.child(
            col()
                .key("cmsg-pending")
                .w_full()
                .padding(space::S2)
                .gap(2.0)
                .radius(radius::MD)
                .fill(t.card)
                .border(1.0, ACCENT.alpha(0.4))
                .child(text("AI đang trả lời…").font(type_::LABEL).color(ACCENT))
                .child(
                    text(format!("Đang đọc bản ghi và tổng hợp câu trả lời ({elapsed}s)…"))
                        .font(type_::BODY)
                        .color(t.text_secondary),
                ),
        );
    }

    let input_row = row()
        .w_full()
        .gap(space::S2)
        .items_center()
        .child(
            col()
                .grow(1.0)
                .min_h(34.0)
                .px(space::S2)
                .py(space::S1)
                .radius(radius::MD)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(
                    text_input(&s.chat_input_edit, type_::BODY)
                        .key("chat-input")
                        .w_full()
                        .label("Câu hỏi về bản ghi")
                        .placeholder("Hỏi về quyết định, khái niệm, bài tập hoặc yêu cầu soạn email… (Enter để gửi)", t.text_secondary)
                        .color(t.text)
                        .wrap()
                        .on_edit(|s: &mut State| &mut s.chat_input_edit)
                        .on_submit(move |s: &mut State, _| {
                            send_question(s, None);
                        }),
                ),
        )
        .child(action_btn(s, "chat-send", "Gửi câu hỏi", true, s.chat_input_edit.text.trim().is_empty(), t, move |s, _| {
            send_question(s, None);
        }));

    col()
        .w_full()
        .h_full()
        .gap(space::S2)
        .child(text(privacy_lbl).font(type_::LABEL).color(t.text_secondary))
        .child(quick_chips)
        .child(feed.scroll(ScrollSpec { stick_bottom: true }).grow(1.0).min_h(0.0))
        .child(input_row)
}

fn search_pane(s: &State, t: tok::Theme) -> El {
    let search_bar = row()
        .w_full()
        .gap(space::S2)
        .items_center()
        .child(
            row()
                .grow(1.0)
                .h(34.0)
                .px(space::S2)
                .gap(space::S2)
                .items_center()
                .radius(radius::MD)
                .fill(t.card)
                .border(1.5, ACCENT)
                .child(ico(Icon::Search, 15.0, ACCENT))
                .child(
                    text_input(&s.fts_query_edit, type_::BODY)
                        .key("fts-query-in")
                        .grow(1.0)
                        .min_w(0.0)
                        .label("Tìm toàn văn")
                        .placeholder("Nhập từ khoá tiếng Việt có dấu hoặc không dấu (vd: ket noi, deadline)…", t.text_secondary)
                        .color(t.text)
                        .on_edit(|s: &mut State| &mut s.fts_query_edit),
                ),
        )
        .child(action_btn(s, "fts-go", "Tìm kiếm", true, s.fts_query_edit.text.trim().is_empty(), t, |s, _| {
            s.run_fts_search();
            let n = s.fts_hits.len();
            s.btn_flash("fts-go", format!("✓ {n} kết quả"), false);
        }));

    let mut results = col().w_full().gap(space::S2);
    if s.fts_hits.is_empty() {
        results = results.child(
            text("Tìm trên toàn bộ bản chép, biên bản, việc cần làm và dấu trang cá nhân. Hỗ trợ tìm tiếng Việt không dấu.")
                .font(type_::BODY)
                .color(t.text_secondary),
        );
    } else {
        for (i, hit) in s.fts_hits.iter().enumerate() {
            let jid = hit.job_id;
            let secs = hit.seconds;
            let has_ts = hit.timestamp.is_some();
            let kind = hit.source_kind;
            results = results.child(
                row()
                    .key(format!("fts-hit-{i}"))
                    .w_full()
                    .padding(space::S2)
                    .gap(space::S2)
                    .items_center()
                    .radius(radius::MD)
                    .fill(t.card)
                    .border(1.0, t.card_border)
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut State| {
                        s.select_job(jid);
                        s.record_tab = if kind == "Biên bản" || kind == "Việc cần làm" {
                            RecordTab::Note
                        } else {
                            RecordTab::Transcript
                        };
                        if has_ts {
                            s.play_audio_at(jid, secs);
                        }
                    })
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(
                                row()
                                    .gap(space::S2)
                                    .items_center()
                                    .child(text(hit.job_title.clone()).font(type_::LABEL).color(ACCENT).truncate())
                                    .child(text(format!("· {}", hit.source_kind)).font(type_::LABEL).color(t.text_secondary))
                                    .child(
                                        text(hit.timestamp.as_deref().map(|ts| format!("· ▶ {ts}")).unwrap_or_default())
                                            .font(type_::LABEL)
                                            .color(OK_GREEN),
                                    ),
                            )
                            .child(text(hit.snippet.clone()).font(type_::BODY).color(t.text).wrap()),
                    ),
            );
        }
    }

    col()
        .key("search-pane")
        .grow(1.0)
        .h_full()
        .px(space::S6)
        .pb(space::S6)
        .pt(36.0)
        .gap(space::S3)
        .child(text("Tìm toàn văn trên máy").font(type_::TITLE).color(t.text))
        .child(search_bar)
        .child(results.scroll(ScrollSpec { stick_bottom: false }).grow(1.0).min_h(0.0))
}

fn tasks_insights_pane(s: &State, t: tok::Theme) -> El {
    let ins = &s.activity_insights;
    let pct = if ins.total_tasks > 0 {
        (ins.done_tasks * 100) / ins.total_tasks
    } else {
        0
    };
    let stat_card = |label: &'static str, val: String, accent: Color| {
        col()
            .grow(1.0)
            .min_w(0.0)
            .padding(space::S3)
            .gap(4.0)
            .radius(radius::MD)
            .fill(t.card)
            .border(1.0, t.card_border)
            .child(text(label).font(type_::LABEL).color(t.text_secondary))
            .child(text(val).font(type_::TITLE).color(accent))
    };

    let stats_row = row()
        .w_full()
        .gap(space::S2)
        .child(stat_card("Tổng bản ghi", format!("{} ({} xong)", ins.total_jobs, ins.done_jobs), ACCENT))
        .child(stat_card("Tổng thời lượng", format!("{} phút", ins.total_minutes), t.text))
        .child(stat_card("Việc cần làm", format!("{}/{} ({pct}%)", ins.done_tasks, ins.total_tasks), OK_GREEN))
        .child(stat_card("Dấu trang cá nhân", format!("{}", ins.total_bookmarks), Color { r: 0.851, g: 0.467, b: 0.024, a: 1.0 }));

    let mut filter_row = row()
        .w_full()
        .gap(space::S1)
        .items_center()
        .child(tab_pill("tf-all", "Tất cả dự án", s.tasks_filter_group.is_none(), t, |s| s.tasks_filter_group = None));
    for g in &s.groups {
        let g_cl = g.clone();
        let active = s.tasks_filter_group.as_deref() == Some(g.as_str());
        filter_row = filter_row.child(btn(format!("tf-g-{g}"), g.clone(), active, t, move |s, _| {
            s.tasks_filter_group = Some(g_cl.clone());
        }));
    }
    filter_row = filter_row
        .child(el().grow(1.0))
        .child(tab_pill(
            "tf-done",
            if s.tasks_show_done { "✓ Hiện việc đã xong" } else { "○ Ẩn việc đã xong" },
            s.tasks_show_done,
            t,
            |s| s.tasks_show_done = !s.tasks_show_done,
        ))
        .child(action_btn(s, "tf-refresh", "Làm mới", false, false, t, |s, _| {
            s.refresh_tasks_and_insights();
            s.btn_flash("tf-refresh", "✓ Đã cập nhật", false);
        }));

    let mut list = col().w_full().gap(space::S1);
    let visible: Vec<&crate::features::ProjectTask> = s
        .project_tasks
        .iter()
        .filter(|pt| {
            (s.tasks_show_done || !pt.done)
                && (s.tasks_filter_group.is_none() || pt.group == s.tasks_filter_group)
        })
        .collect();
    if visible.is_empty() {
        list = list.child(
            text("Chưa có đầu việc nào khớp bộ lọc. Tạo Biên bản AI để tự động trích xuất Action Items.")
                .font(type_::BODY)
                .color(t.text_secondary),
        );
    } else {
        for (i, pt) in visible.iter().enumerate() {
            let jid = pt.job_id;
            let aidx = pt.action_idx;
            let mut meta = pt.job_title.clone();
            if let Some(ref g) = pt.group {
                meta.push_str(&format!(" · [{g}]"));
            }
            if !pt.owner.is_empty() {
                meta.push_str(&format!(" · @{}", pt.owner));
            }
            if !pt.due.is_empty() {
                meta.push_str(&format!(" · Hạn: {}", pt.due));
            }
            list = list.child(
                row()
                    .key(format!("ptask-{i}-{jid}-{aidx}"))
                    .w_full()
                    .padding(space::S2)
                    .gap(space::S2)
                    .items_center()
                    .radius(radius::MD)
                    .fill(t.card)
                    .border(1.0, t.card_border)
                    .child(
                        row()
                            .key(format!("ptchk-{i}-{jid}-{aidx}"))
                            .role("checkbox")
                            .label("Đánh dấu hoàn thành")
                            .cursor(Cursor::Pointer)
                            .size(20.0, 20.0)
                            .center()
                            .radius(radius::SM)
                            .fill(if pt.done { OK_GREEN } else { t.bg })
                            .border(1.5, if pt.done { OK_GREEN } else { BORDER_STRONG })
                            .on_press(move |s: &mut State| s.toggle_project_task(jid, aidx))
                            .child(text(if pt.done { "✓" } else { "" }).font(type_::LABEL).color(WHITE)),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(text(pt.task.clone()).font(type_::BODY).color(if pt.done { t.text_secondary } else { t.text }).wrap())
                            .child(text(meta).font(type_::LABEL).color(t.text_secondary).truncate()),
                    )
                    .child(btn(format!("ptopen-{i}-{jid}"), "Mở bản ghi", false, t, move |s, _| {
                        s.select_job(jid);
                        s.record_tab = RecordTab::Note;
                    })),
            );
        }
    }

    col()
        .key("tasks-pane")
        .grow(1.0)
        .h_full()
        .px(space::S6)
        .pb(space::S6)
        .pt(36.0)
        .gap(space::S3)
        .child(text("Việc cần làm theo dự án & Thống kê hoạt động").font(type_::TITLE).color(t.text))
        .child(stats_row)
        .child(filter_row)
        .child(list.scroll(ScrollSpec { stick_bottom: false }).grow(1.0).min_h(0.0))
}
