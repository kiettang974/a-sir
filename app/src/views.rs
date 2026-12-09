//! Complete Rune GPU UI views for A-Sir (all screens, tabs, exports, and settings).

use asr_core::ai::{Provider, SummaryStyle};
use asr_core::deliverable::TemplateFormat;
use asr_core::glossary::Term;
use asr_core::goodnotes_pdf::GoodnotesPdfOptions;
use asr_core::live_capture::LiveRecorder;
use asr_core::models::CATALOG;
use asr_core::transcriber::{ResourceProfile, TranscriptionStyle};
use asr_core::workspace::CleanupTarget;
use asr_core::{JobState, RecordingType};
use rune::tok::{self, radius, space, type_};
use rune::{
    Align, ClipboardContent, Color, Cursor, Cx, El, FileDialogOptions, ScrollSpec, Side,
    SurfaceFit, TextEdit, Tx, col, el, row, text, text_input,
};

use crate::backend::{
    job_display_name, job_status_label, note_value_to_email_html, note_value_to_markdown,
    note_value_to_meeting_rows, strip_html_tags,
};
use crate::icons::{Icon, ico};
use crate::state::{MainView, QueueKind, RecordTab, SettingsTab, State};

const ACCENT: Color = Color { r: 0.114, g: 0.306, b: 0.847, a: 1.0 }; // #1d4ed8
const OK_GREEN: Color = Color { r: 0.082, g: 0.502, b: 0.239, a: 1.0 }; // #15803d
const ERR_RED: Color = Color { r: 0.765, g: 0.125, b: 0.125, a: 1.0 }; // #c32020
const WHITE: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
const PAPER_LIGHT: Color = Color { r: 0.910, g: 0.933, b: 0.961, a: 1.0 }; // #e8eef5
const CARD_SELECTED_LIGHT: Color = Color { r: 0.937, g: 0.961, b: 1.0, a: 1.0 }; // #eff5ff
const BORDER_STRONG: Color = Color { r: 0.580, g: 0.639, b: 0.722, a: 1.0 }; // #94a3b8
const DIAGRAM_PAPER_LIGHT: Color = Color { r: 0.992, g: 0.984, b: 0.969, a: 1.0 }; // #fdfbf7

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

fn btn(
    key: impl Into<String>,
    label: impl Into<String>,
    primary: bool,
    t: tok::Theme,
    f: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let lbl = label.into();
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
        .on_press_tx(f)
        .child(text(lbl).font(type_::LABEL).color(if primary { WHITE } else { t.text }).nowrap())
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
        .on_press_tx(f)
        .child(ico(icon, 14.0, fg))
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
    let fg = if active { ACCENT } else { t.text };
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
    let fg = if active { ACCENT } else { t.text };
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
        .on_press(f)
        .child(text(label).font(type_::LABEL).color(fg).nowrap())
}

pub fn root_view(s: &State, _cx: &mut Cx<State>) -> El {
    let t = asir_theme(s.dark_mode);
    let mut main_row = row().w_full().h_full().fill(t.bg).child(nav_rail(s, t));
    if s.view == MainView::Records {
        main_row = main_row.child(queue_sidebar(s, t));
    }
    let content = match s.view {
        MainView::Records => record_pane(s, t),
        MainView::LiveRecording => live_recording_pane(s, t),
        MainView::VoiceMemos => voice_memos_pane(s, t),
        MainView::Settings => settings_pane(s, t),
    };
    let mut shell = col().w_full().h_full().fill(t.bg).child(main_row.child(content).grow(1.0).min_h(0.0));
    if let Some(msg) = &s.working_msg {
        shell = shell.child(status_bar(msg, false, true, t));
    } else if let Some(hint) = s.hover_hint {
        shell = shell.child(status_bar(hint, false, false, t));
    } else if let Some(msg) = &s.status_msg {
        shell = shell.child(status_bar(msg, s.status_error, false, t));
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
    shell.on_drop_files(|s: &mut State, files, _| {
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

fn status_bar(msg: &str, error: bool, working: bool, t: tok::Theme) -> El {
    let color = if error { ERR_RED } else if working { ACCENT } else { OK_GREEN };
    row()
        .key("status-bar")
        .w_full()
        .h(28.0)
        .px(space::S3)
        .items_center()
        .fill(t.card)
        .border(1.0, t.card_border)
        .child(text(msg.to_owned()).font(type_::LABEL).color(color).truncate().grow(1.0).min_w(0.0))
}

fn nav_rail(s: &State, t: tok::Theme) -> El {
    let nav_btn = |key: &'static str, icon: Icon, label: &'static str, active: bool, f: Box<dyn Fn(&mut State, &mut Tx)>| {
        let fg = if active { ACCENT } else { t.text };
        row()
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
            .fill(if active { ACCENT.alpha(0.10) } else { Color::TRANSPARENT })
            .hover(t.hover)
            .on_press_tx(move |s, tx| f(s, tx))
            .child(ico(icon, 16.0, fg))
            .child(
                text(label)
                    .font(type_::LABEL)
                    .color(fg)
                    .truncate(),
            )
    };

    let divider = || el().w_full().h(1.0).fill(t.card_border);

    col()
        .key("nav-rail")
        .w(178.0)
        .h_full()
        .px(space::S3)
        .pb(space::S3)
        .pt(36.0)
        .gap(space::S1)
        .fill(if s.dark_mode { t.card } else { PAPER_LIGHT })
        .border(1.0, t.card_border)
        // Top utility group (exact Tauri .app-nav-utilities)
        .child(nav_btn("nav-add-file", Icon::Plus, "Thêm file ghi âm", false, Box::new(|s, tx| {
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
        .child(nav_btn("nav-add-text", Icon::FileText, "Nhập text", false, Box::new(|s, tx| {
            let group = s.selected_group.clone();
            let opts = FileDialogOptions {
                title: "Nhập file văn bản (.txt, .md)".into(),
                filters: vec![("Văn bản".into(), vec!["txt".into(), "md".into()])],
                ..Default::default()
            };
            tx.open_files(opts, move |s: &mut State, res, _| {
                if let Ok(Some(files)) = res {
                    let skipped = s.backend.enqueue_paths(files.clone(), group.clone());
                    s.jobs = s.backend.runner.jobs();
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
        .child(nav_btn("nav-records", Icon::FileText, "Bản ghi", s.view == MainView::Records, Box::new(|s, _| {
            s.view = MainView::Records;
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
                s.backend.runner.clear_removable();
                s.merge_selection.clear();
                let jobs = s.backend.runner.jobs();
                s.sync_jobs(jobs);
                s.set_status("Đã dọn các bản ghi có thể xoá.", false);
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
                .placeholder("Tìm bản ghi…", t.text_secondary)
                .color(t.text)
                .on_edit(|s: &mut State| &mut s.search_edit),
        );

    let audio_count = s.jobs.iter().filter(|j| !is_text_job(j)).count();
    let text_count = s.jobs.iter().filter(|j| is_text_job(j)).count();
    let matches_kind = |j: &asr_core::Job| match s.queue_kind {
        QueueKind::Audio => !is_text_job(j),
        QueueKind::Text => is_text_job(j),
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
                        text(name)
                            .font(type_::LABEL)
                            .color(t.text)
                            .truncate()
                            .grow(1.0)
                            .min_w(0.0),
                    ),
            );
        if is_running || is_failed || is_queued {
            card_body = card_body.child(
                text(status)
                    .font(type_::LABEL)
                    .color(status_color)
                    .truncate()
                    .w_full()
                    .min_w(0.0),
            );
        }

        row()
            .key(format!("job-card-{id}"))
            .w_full()
            .padding(space::S2)
            .gap(space::S2)
            .items_center()
            .cursor(Cursor::Pointer)
            .radius(radius::MD)
            .fill(if selected || in_merge {
                if s.dark_mode { ACCENT.alpha(0.16) } else { CARD_SELECTED_LIGHT }
            } else {
                t.card
            })
            .border(
                if selected || in_merge { 1.5 } else { 1.0 },
                if selected || in_merge { ACCENT } else { t.card_border },
            )
            .hover(if selected || in_merge {
                if s.dark_mode { ACCENT.alpha(0.20) } else { CARD_SELECTED_LIGHT }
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
                if s.dark_mode { ACCENT.alpha(0.12) } else { CARD_SELECTED_LIGHT }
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

    let mut side = col()
        .key("queue-sidebar")
        .w(300.0)
        .h_full()
        .px(space::S3)
        .pb(space::S3)
        .pt(36.0)
        .gap(space::S2)
        .fill(if s.dark_mode { t.card } else { PAPER_LIGHT })
        .border(1.0, t.card_border)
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

    let tabs = row()
        .key("record-tabs")
        .w_full()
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
        }));

    let body = match s.record_tab {
        RecordTab::Transcript => transcript_tab(s, id, t),
        RecordTab::AiClean => ai_clean_tab(s, id, t),
        RecordTab::Note => note_tab(s, id, &title, t),
        RecordTab::Diagram => diagram_tab(s, id, &title, t),
        RecordTab::Context => context_tab(s, id, t),
    };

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
            hrow = hrow
                .child(ibtn("hdr-copy", Icon::Copy, "Sao chép", true, t, |s, tx| {
                    tx.copy(s.transcript_text.clone());
                    s.set_status("Đã sao chép bản chép lời.", false);
                }))
                .child(ibtn("hdr-rerun", Icon::Sync, "Chép lời lại", false, t, move |s, _| {
                    match s.backend.runner.rerun(id) {
                        Ok(new_id) => {
                            s.jobs = s.backend.runner.jobs();
                            s.set_status(format!("Đã đưa bản ghi #{new_id} vào hàng đợi chép lại."), false);
                        }
                        Err(e) => s.set_status(e.to_string(), true),
                    }
                }))
                .child(ibtn("hdr-reveal", Icon::Folder, "Mở thư mục", false, t, move |s, tx| {
                    if let Some(job) = s.jobs.iter().find(|j| j.id == id)
                        && let JobState::Done { ref txt, .. } = job.state
                    {
                        let _ = tx.reveal_path(txt);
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

    let mut content = col().w_full().padding(space::S2).gap(space::S1);
    if s.transcript_lines.is_empty() {
        content = content.child(
            text(if s.transcript_text.is_empty() {
                "Chưa có nội dung bản chép.".to_owned()
            } else {
                s.transcript_text.clone()
            })
            .font(type_::BODY)
            .color(t.text)
            .wrap(),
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
                        text(display_time)
                            .font(type_::LABEL)
                            .color(if is_active { WHITE } else { ACCENT })
                            .nowrap(),
                    )
            } else {
                el().w(72.0)
            };

            content = content.child(
                row()
                    .key(format!("tl-row-{idx}"))
                    .w_full()
                    .padding(space::S2)
                    .gap(space::S3)
                    .radius(radius::SM)
                    .fill(if is_active {
                        if s.dark_mode { ACCENT.alpha(0.14) } else { CARD_SELECTED_LIGHT }
                    } else {
                        Color::TRANSPARENT
                    })
                    .border(
                        1.0,
                        if is_active { ACCENT.alpha(0.35) } else { Color::TRANSPARENT },
                    )
                    .child(time_btn)
                    .child(
                        text(line.text.clone())
                            .font(type_::BODY)
                            .color(t.text)
                            .grow(1.0)
                            .min_w(0.0)
                            .wrap(),
                    ),
            );
        }
    }

    let mut out = col()
        .w_full()
        .h_full()
        .gap(space::S2)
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

fn ai_clean_tab(s: &State, id: u64, t: tok::Theme) -> El {
    let edits: Vec<&serde_json::Value> = s
        .ai_clean_meta
        .as_ref()
        .and_then(|m| m.get("edits"))
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().collect())
        .unwrap_or_default();
    let edit_count = edits.len();

    let bar = row()
        .gap(space::S2)
        .items_center()
        .child(ibtn("ai-clean-run", Icon::Sync, "Làm sạch bằng AI", true, t, move |s, _| {
            let backend = s.backend.clone();
            let handle = s.handle.clone();
            s.working_msg = Some("Đang gửi AI làm sạch bản chép…".into());
            std::thread::spawn(move || {
                let res = (|| -> Result<(String, serde_json::Value), String> {
                    let tr = backend.runner.transcript(id)?;
                    let raw = tr.text()?;
                    let (ctx_notes, ctx_atts) = backend
                        .workspace
                        .context_store()
                        .load_ai_attachments(id)
                        .unwrap_or_default();
                    let provider = backend.active_provider();
                    let proposal = backend
                        .workspace
                        .propose_ai_clean(provider, &raw, &ctx_notes, &ctx_atts)
                        .map_err(|e| e.to_string())?;
                    let meta = serde_json::to_value(&proposal).unwrap_or_default();
                    tr.write_ai_cleaned(&proposal.cleaned_text)?;
                    tr.save_ai_clean_meta(&meta)?;
                    Ok((proposal.cleaned_text, meta))
                })();
                if let Some(h) = handle {
                    h.update(move |s, _| {
                        s.working_msg = None;
                        match res {
                            Ok((cleaned, meta)) => {
                                s.ai_clean_text = cleaned;
                                s.ai_clean_meta = Some(meta);
                                s.ai_clean_view_full = false;
                                s.set_status("Đã làm sạch bản chép bằng AI.", false);
                            }
                            Err(e) => s.set_status(format!("Làm sạch AI lỗi: {e}"), true),
                        }
                    });
                }
            });
        }))
        .child(ibtn("ai-clean-copy", Icon::Copy, "Chép bản sạch", false, t, |s, tx| {
            tx.copy(s.ai_clean_text.clone());
            s.set_status("Đã sao chép bản làm sạch AI.", false);
        }))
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
    if s.ai_clean_text.is_empty() && edits.is_empty() {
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

            let mut old_box = col()
                .w_full()
                .padding(space::S2)
                .radius(radius::SM)
                .fill(ERR_RED.alpha(if s.dark_mode { 0.16 } else { 0.08 }))
                .child(text(orig).font(type_::BODY).color(ERR_RED).wrap());
            if has_time {
                old_box = old_box
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut State| s.play_audio_at(id, secs));
            }

            let new_box = col()
                .w_full()
                .padding(space::S2)
                .radius(radius::SM)
                .fill(OK_GREEN.alpha(if s.dark_mode { 0.16 } else { 0.09 }))
                .child(text(sugg).font(type_::BODY).color(OK_GREEN).wrap());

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
            body = body.child(text(s.ai_clean_text.clone()).font(type_::BODY).color(t.text).wrap());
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
                        .child(text(line.text.clone()).font(type_::BODY).color(t.text).grow(1.0).min_w(0.0).wrap()),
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

fn note_tab(s: &State, id: u64, title: &str, t: tok::Theme) -> El {
    let title_owned = title.to_owned();
    let title_md = title.to_owned();
    let title_gn = title.to_owned();

    let bar = row()
        .gap(space::S1)
        .child(btn("note-gen", "Tạo biên bản AI", true, t, move |s, _| {
            let backend = s.backend.clone();
            let handle = s.handle.clone();
            s.working_msg = Some("Đang tạo biên bản bằng AI…".into());
            std::thread::spawn(move || {
                let res = (|| -> Result<serde_json::Value, String> {
                    let tr = backend.runner.transcript(id)?;
                    let source_text = tr
                        .read_ai_cleaned()
                        .ok()
                        .flatten()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| tr.text().unwrap_or_default());
                    let (ctx_notes, ctx_atts) = backend
                        .workspace
                        .context_store()
                        .load_ai_attachments(id)
                        .unwrap_or_default();
                    let provider = backend.active_provider();
                    let draft = backend
                        .workspace
                        .summarize_with_context(provider, &source_text, None, &ctx_notes, &ctx_atts)
                        .map_err(|e| e.to_string())?;
                    let val = serde_json::to_value(&draft).map_err(|e| e.to_string())?;
                    let html = note_value_to_email_html(&val);
                    tr.save_note(&val, &html)?;
                    Ok(val)
                })();
                if let Some(h) = handle {
                    h.update(move |s, _| {
                        s.working_msg = None;
                        match res {
                            Ok(val) => {
                                s.note_json = Some(val);
                                s.set_status("Đã tạo và lưu biên bản cuộc họp.", false);
                            }
                            Err(e) => s.set_status(format!("Tạo biên bản lỗi: {e}"), true),
                        }
                    });
                }
            });
        }))
        .child(ibtn(
            "note-edit-toggle",
            Icon::Edit,
            if s.note_editing { "Đang sửa" } else { "Chỉnh sửa" },
            s.note_editing,
            t,
            |s, _| {
                if s.note_editing {
                    s.note_editing = false;
                } else {
                    s.begin_note_edit();
                }
            },
        ))
        .child(ibtn(
            "note-export-dd",
            Icon::ChevronDown,
            "Xuất",
            s.note_export_open || s.goodnotes.open,
            t,
            |s, _| {
                s.note_export_open = !s.note_export_open;
            },
        ));

    let mut root = col().w_full().h_full().gap(space::S2).child(bar);

    if s.note_export_open {
        let menu = row()
            .key("note-export-menu")
            .w_full()
            .padding(space::S2)
            .gap(space::S2)
            .radius(radius::MD)
            .fill(t.card)
            .border(1.5, ACCENT)
            .child(ibtn("note-gn-toggle", Icon::FileText, "Goodnotes PDF…", s.goodnotes.open, t, |s, _| {
                s.goodnotes.open = !s.goodnotes.open;
                s.note_export_open = false;
            }))
            .child(ibtn("note-copy-html", Icon::Copy, "Chép Email (HTML)", false, t, |s, tx| {
                if let Some(ref note) = s.note_json {
                    let md = note_value_to_markdown("", note);
                    let html = note_value_to_email_html(note);
                    tx.copy_rich(ClipboardContent::new(md).with_html(html));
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
                                s.set_status("Đã xuất Excel (.xlsx).", false);
                                let _ = tx.reveal_path(&path);
                            }
                            Err(e) => s.set_status(format!("Xuất Excel lỗi: {e}"), true),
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
                                s.set_status("Đã xuất Word (.docx).", false);
                                let _ = tx.reveal_path(&path);
                            }
                            Err(e) => s.set_status(format!("Xuất Word lỗi: {e}"), true),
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
                                s.set_status("Đã xuất Markdown (.md).", false);
                                let _ = tx.reveal_path(&path);
                            }
                            Err(e) => s.set_status(format!("Xuất Markdown lỗi: {e}"), true),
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
                        if s.dark_mode { ACCENT.alpha(0.16) } else { CARD_SELECTED_LIGHT }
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
            .child(btn("gn-export-go", "Xuất PDF…", true, t, move |s, tx| {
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
                                            s.set_status(msg, false);
                                            let _ = tx.reveal_path(&r.pdf_path);
                                        }
                                        Err(e) => s.set_status(format!("Xuất PDF lỗi: {e}"), true),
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

    let note_body = if s.note_editing {
        let mut editor = col().w_full().padding(space::S2).gap(space::S3);
        editor = editor
            .child(
                row()
                    .w_full()
                    .gap(space::S2)
                    .child(btn("note-save-edit", "Lưu biên bản", true, t, |s, _| {
                        s.save_note_edit();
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
                    })),
            )
            .child(text("Tóm tắt chung").font(type_::LABEL).color(t.text_secondary))
            .child(
                el()
                    .w_full()
                    .h(84.0)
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
                el()
                    .w_full()
                    .h(110.0)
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
                        el()
                            .w_full()
                            .h(72.0)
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
        editor
    } else if let Some(ref note) = s.note_json {
        let mut sheet = col().w_full().padding(space::S2).gap(space::S3);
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
                    .child(text("Tóm tắt cuộc họp").font(type_::LABEL).color(ACCENT))
                    .child(text(summary.to_owned()).font(type_::BODY).color(t.text).wrap()),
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
                .child(text("Thảo luận chính").font(type_::LABEL).color(ACCENT));
            for (idx, item) in disc.iter().enumerate() {
                if let Some(line) = item.as_str() {
                    dcard = dcard.child(
                        text(format!("• {line}"))
                            .key(format!("ndisc-{idx}"))
                            .font(type_::BODY)
                            .color(t.text)
                            .wrap(),
                    );
                }
            }
            sheet = sheet.child(dcard);
        }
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
                        .child(text("STT").font(type_::LABEL).color(t.text_secondary).w(36.0))
                        .child(text("Chủ đề").font(type_::LABEL).color(t.text_secondary).w(200.0))
                        .child(text("Nội dung thống nhất").font(type_::LABEL).color(t.text_secondary).grow(1.0).min_w(0.0))
                        .child(text("Ghi chú").font(type_::LABEL).color(t.text_secondary).w(180.0)),
                );
            for (idx, r) in rows.iter().enumerate() {
                let row_bg = if idx % 2 == 1 && !s.dark_mode {
                    Color { r: 0.973, g: 0.980, b: 0.988, a: 1.0 }
                } else {
                    t.card
                };
                table = table.child(
                    row()
                        .key(format!("nrow-{idx}"))
                        .w_full()
                        .padding(space::S2)
                        .gap(space::S2)
                        .fill(row_bg)
                        .border(1.0, t.card_border)
                        .child(text(format!("{}", idx + 1)).font(type_::LABEL).color(t.text_secondary).w(36.0))
                        .child(text(r.title.clone()).font(type_::LABEL).color(t.text).w(200.0).wrap())
                        .child(text(r.agreed.clone()).font(type_::BODY).color(t.text).grow(1.0).min_w(0.0).wrap())
                        .child(text(r.note.clone()).font(type_::LABEL).color(t.text_secondary).w(180.0).wrap()),
                );
            }
            sheet = sheet.child(table);
        } else if summary.is_empty() {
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
    root.child(note_body.scroll(ScrollSpec { stick_bottom: false }).grow(1.0).min_h(0.0))
}

fn diagram_tab(s: &State, id: u64, title: &str, t: tok::Theme) -> El {
    let title_svg = title.to_owned();
    let bar = row()
        .gap(space::S1)
        .child(btn("diag-gen", "Tạo sơ đồ AI", true, t, move |s, _| {
            let backend = s.backend.clone();
            let handle = s.handle.clone();
            s.working_msg = Some("Đang tạo sơ đồ bằng AI…".into());
            std::thread::spawn(move || {
                let res = (|| -> Result<serde_json::Value, String> {
                    let tr = backend.runner.transcript(id)?;
                    let src = tr
                        .read_ai_cleaned()
                        .ok()
                        .flatten()
                        .filter(|x| !x.trim().is_empty())
                        .unwrap_or_else(|| tr.text().unwrap_or_default());
                    let diag = backend
                        .workspace
                        .generate_diagram(&src)
                        .map_err(|e| e.to_string())?;
                    let val = serde_json::to_value(&diag).map_err(|e| e.to_string())?;
                    tr.save_diagram(&val)?;
                    Ok(val)
                })();
                if let Some(h) = handle {
                    h.update(move |s, _| {
                        s.working_msg = None;
                        match res {
                            Ok(val) => {
                                s.diagram_json = Some(val);
                                s.rebuild_diagram_pixels();
                                s.set_status("Đã tạo và lưu sơ đồ.", false);
                            }
                            Err(e) => s.set_status(format!("Tạo sơ đồ lỗi: {e}"), true),
                        }
                    });
                }
            });
        }))
        .child(ibtn(
            "diag-export-dd",
            Icon::ChevronDown,
            "Xuất",
            s.diagram_export_open,
            t,
            |s, _| {
                s.diagram_export_open = !s.diagram_export_open;
            },
        ))
        .child(btn("diag-zoom-out", "−", false, t, |s, _| {
            s.diagram_zoom = (s.diagram_zoom - 0.15).max(0.6);
        }))
        .child(btn("diag-zoom-reset", format!("{:.0}%", s.diagram_zoom * 100.0), false, t, |s, _| {
            s.diagram_zoom = 1.0;
        }))
        .child(btn("diag-zoom-in", "+", false, t, |s, _| {
            s.diagram_zoom = (s.diagram_zoom + 0.15).min(2.0);
        }));

    let mut content = col().w_full().padding(space::S2).gap(space::S3);
    if s.diagram_export_open {
        content = content.child(
            row()
                .key("diag-export-menu")
                .w_full()
                .padding(space::S2)
                .gap(space::S2)
                .radius(radius::MD)
                .fill(t.card)
                .border(1.5, ACCENT)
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
                .child(ibtn("diag-preview", Icon::Folder, "Mở xem trước SVG", false, t, move |s, tx| {
                    s.diagram_export_open = false;
                    if let Some(ref val) = s.diagram_json
                        && let Ok(diag) = serde_json::from_value::<asr_core::diagram::ProcessDiagram>(val.clone())
                        && let Ok(rendered) = asr_core::diagram_render::render_diagram(&diag)
                    {
                        let tmp = std::env::temp_dir().join(format!("{}.svg", title_svg.replace('/', "-")));
                        if std::fs::write(&tmp, rendered.svg.as_bytes()).is_ok() {
                            let _ = tx.open_path(&tmp);
                        }
                    } else {
                        s.set_status("Chưa có sơ đồ hợp lệ để xem trước.", true);
                    }
                })),
        );
    }
    if let Some(ref d) = s.diagram_json {
        let dtitle = d.get("title").and_then(|v| v.as_str()).unwrap_or(title);
        let summary = d.get("summary").and_then(|v| v.as_str()).unwrap_or("");
        content = content
            .child(text(dtitle.to_owned()).font(type_::TITLE).color(t.text).wrap())
            .child(text(summary.to_owned()).font(type_::BODY).color(t.text_secondary).wrap());

        if let Some(ref px) = s.diagram_pixels {
            let canvas_h = (520.0 * s.diagram_zoom).clamp(320.0, 1100.0);
            content = content.child(
                col()
                    .key("diag-svg-canvas")
                    .w_full()
                    .h(canvas_h)
                    .padding(space::S3)
                    .center()
                    .radius(radius::MD)
                    .fill(if s.dark_mode { t.card } else { DIAGRAM_PAPER_LIGHT })
                    .border(1.0, t.card_border)
                    .child(el().w_full().h_full().pixels_fit(px, SurfaceFit::Fit)),
            );
        }
    } else {
        content = content.child(
            text("Chưa có sơ đồ. Bấm 'Tạo sơ đồ AI' để vẽ từ bản chép lời.")
                .font(type_::BODY)
                .color(t.text_secondary)
                .wrap(),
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
    let diag = match serde_json::from_value::<asr_core::diagram::ProcessDiagram>(val) {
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
        "drawio" => rendered.drawio_xml.into_bytes(),
        "excalidraw" => rendered.excalidraw_json.into_bytes(),
        _ => rendered.svg.into_bytes(),
    };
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
                    s.set_status(format!("Đã xuất tệp .{fmt}."), false);
                    let _ = tx.reveal_path(&path);
                }
                Err(e) => s.set_status(format!("Xuất .{fmt} lỗi: {e}"), true),
            }
        }
    });
}

fn context_tab(s: &State, id: u64, t: tok::Theme) -> El {
    let notes_field = el()
        .key("ctx-notes-wrap")
        .w_full()
        .h(120.0)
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
        .child(btn("ctx-save-notes", "Lưu ghi chú", true, t, move |s, _| {
            let txt = s.context_notes_edit.text.clone();
            match s.backend.workspace.context_store().save_notes(id, &txt) {
                Ok(ctx) => {
                    s.context = ctx;
                    s.set_status("Đã lưu ghi chú ngữ cảnh.", false);
                }
                Err(e) => s.set_status(e, true),
            }
        }))
        .child(btn("ctx-add-files", "+ Thêm tệp đính kèm", false, t, move |_, tx| {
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
                                s.set_status("Đã đính kèm tệp vào ngữ cảnh.", false);
                            } else {
                                s.set_status(added.errors.join(" | "), true);
                            }
                        }
                        Err(e) => s.set_status(format!("Lỗi đính kèm tệp: {e}"), true),
                    }
                }
            });
        }));

    let mut att_list = col().w_full().gap(space::S1);
    for att in &s.context.attachments {
        let aid = att.id.clone();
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
                if s.dark_mode { ACCENT.alpha(0.16) } else { CARD_SELECTED_LIGHT }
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
        ibtn("live-start", Icon::Mic, "Bắt đầu ghi âm", true, t, |s, _| {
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
                    s.live_preview.clear();
                    s.set_status("Đang ghi âm trực tiếp…", false);
                }
                Err(e) => s.set_status(format!("Không bắt đầu ghi âm được: {e}"), true),
            }
        })
    } else {
        btn("live-stop", "Dừng & chép lời", true, t, |s, _| {
            let recorder = s.backend.live_recorder.lock().unwrap_or_else(|e| e.into_inner()).take();
            s.live_active = false;
            if let Some(rec) = recorder {
                let backend = s.backend.clone();
                let kind = s.live_type;
                let handle = s.handle.clone();
                s.working_msg = Some("Đang hoàn tất bản ghi âm…".into());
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
                            s.working_msg = None;
                            s.jobs = s.backend.runner.jobs();
                            match res {
                                Ok(id) => {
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
        list = list.child(text(err.clone()).font(type_::BODY).color(ERR_RED));
    }
    for (idx, memo) in s.memos.iter().enumerate() {
        let path = memo.path.clone();
        let title = memo.title.clone();
        list = list.child(
            row()
                .key(format!("memo-{idx}"))
                .w_full()
                .padding(space::S2)
                .items_center()
                .gap(space::S2)
                .radius(radius::MD)
                .fill(t.card)
                .border(1.0, t.card_border)
                .child(
                    text(format!("{} ({:.0}s)", memo.title, memo.duration_s.unwrap_or(0.0)))
                        .font(type_::BODY)
                        .color(t.text)
                        .grow(1.0)
                        .truncate()
                        .min_w(0.0),
                )
                .child(btn(format!("memo-add-{idx}"), "Chép lời", true, t, move |s, _| {
                    let style = s.backend.workspace.transcription_style();
                    match s.backend.runner.enqueue_titled_with_style(path.clone(), Some(title.clone()), style) {
                        Ok(id) => {
                            s.jobs = s.backend.runner.jobs();
                            s.set_status(format!("Đã thêm bản ghi #{id} vào hàng đợi."), false);
                        }
                        Err(e) => s.set_status(e.to_string(), true),
                    }
                })),
        );
    }

    col()
        .key("memos-pane")
        .grow(1.0)
        .h_full()
        .padding(space::S6)
        .gap(space::S3)
        .child(
            row()
                .items_center()
                .gap(space::S2)
                .child(text("Ứng dụng Ghi âm (macOS)").font(type_::TITLE).color(t.text).grow(1.0))
                .child(btn("memos-refresh", "Làm mới", false, t, |s, _| s.load_voice_memos())),
        )
        .child(list.scroll(ScrollSpec { stick_bottom: false }).grow(1.0).min_h(0.0))
}

fn settings_pane(s: &State, t: tok::Theme) -> El {
    let tabs = row()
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

    col()
        .key("settings-pane")
        .grow(1.0)
        .h_full()
        .px(space::S6)
        .pb(space::S6)
        .pt(36.0)
        .gap(space::S3)
        .child(text("Cấu hình").font(type_::TITLE).color(t.text))
        .child(tabs)
        .child(el().w_full().h(1.0).fill(t.card_border))
        .child(body.scroll(ScrollSpec { stick_bottom: false }).grow(1.0).min_h(0.0))
}

fn settings_speech(s: &State, t: tok::Theme) -> El {
    let active_model = s.backend.workspace.asr_model();
    let profile = s.backend.workspace.resource_profile();
    let style = s.backend.workspace.transcription_style();

    let mut list = col().w_full().gap(space::S2);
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
            .child(text("Kiểu chép:").font(type_::LABEL).color(t.text_secondary))
            .child(tab_pill("sty-std", "Chuẩn", style == TranscriptionStyle::Standard, t, |s| {
                let _ = s.backend.workspace.set_transcription_style(TranscriptionStyle::Standard);
            }))
            .child(tab_pill("sty-tech", "Kỹ thuật", style == TranscriptionStyle::Technical, t, |s| {
                let _ = s.backend.workspace.set_transcription_style(TranscriptionStyle::Technical);
            })),
    );

    for spec in CATALOG {
        let mid = spec.id.to_owned();
        let ready = s.backend.models.is_ready(spec.id);
        let is_active = active_model == spec.id;
        let dl_label = match &s.model_download_pct {
            Some((dm, pct)) if dm == spec.id => format!("Đang tải {pct}%"),
            _ => "Tải model".into(),
        };
        let mut r = row()
            .key(format!("model-{}", spec.id))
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
            r = r.child(btn(format!("msel-{mid}"), if is_active { "Đang dùng" } else { "Chọn" }, is_active, t, move |s, _| {
                if let Err(e) = s.backend.workspace.set_asr_model(&mid_sel) {
                    s.set_status(e, true);
                } else {
                    s.backend.runner.set_default_model(mid_sel.clone());
                    s.set_status(format!("Đã chọn model {mid_sel}."), false);
                }
            }));
        } else {
            let mid_dl = mid.clone();
            r = r.child(btn(format!("mdl-{mid}"), dl_label, false, t, move |s, _| {
                let store = s.backend.models.clone();
                let handle = s.handle.clone();
                let target = mid_dl.clone();
                s.model_download_pct = Some((target.clone(), 0));
                std::thread::spawn(move || {
                    let h_prog = handle.clone();
                    let t_prog = target.clone();
                    let res = store.download(&target, &move |pct| {
                        if let Some(ref h) = h_prog {
                            let tp = t_prog.clone();
                            h.update(move |s, _| s.model_download_pct = Some((tp, pct)));
                        }
                    });
                    if let Some(h) = handle {
                        h.update(move |s, _| {
                            s.model_download_pct = None;
                            match res {
                                Ok(()) => s.set_status("Đã tải model xong.", false),
                                Err(e) => s.set_status(format!("Tải model lỗi: {e}"), true),
                            }
                        });
                    }
                });
            }));
        }
        list = list.child(r);
    }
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

    let actions = row()
        .gap(space::S2)
        .child(btn("ai-save-key", "Lưu API key & đặt mặc định", true, t, |s, _| {
            let p = s.key_provider;
            let k = s.api_key_edit.text.trim().to_owned();
            if !k.is_empty()
                && let Err(e) = s.backend.workspace.set_key(p, &k)
            {
                s.set_status(e.to_string(), true);
                return;
            }
            let mut st = s.backend.workspace.ai_settings();
            st.default_provider = p;
            let _ = s.backend.workspace.save_ai_settings(&st);
            s.api_key_edit = TextEdit::new("");
            s.refresh_settings();
            s.set_status("Đã lưu cấu hình AI.", false);
        }))
        .child(btn("ai-test", "Kiểm tra kết nối", false, t, |s, _| {
            let backend = s.backend.clone();
            let p = s.key_provider;
            let handle = s.handle.clone();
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
                            Ok(()) => s.set_status("Kết nối AI thành công!", false),
                            Err(e) => s.set_status(format!("Kết nối AI thất bại: {e}"), true),
                        }
                    });
                }
            });
        }))
        .child(btn("ai-del-key", "Xoá key", false, t, |s, _| {
            let _ = s.backend.workspace.delete_key(s.key_provider);
            s.refresh_settings();
            s.set_status("Đã xoá API key.", false);
        }));

    let style_row = row()
        .gap(space::S1)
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
        .child(tab_pill("ss-guide", "Hướng dẫn", s.ai_settings.summary_style == SummaryStyle::HowToGuide, t, |s| {
            let mut st = s.backend.workspace.ai_settings();
            st.summary_style = SummaryStyle::HowToGuide;
            let _ = s.backend.workspace.save_ai_settings(&st);
            s.refresh_settings();
        }));

    col()
        .w_full()
        .gap(space::S3)
        .child(prov_row)
        .child(text(format!("Trạng thái key: {hint}")).font(type_::BODY).color(t.text_secondary))
        .child(key_input)
        .child(actions)
        .child(style_row)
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
                .child(ibtn("tpl-import", Icon::Plus, "Nhập file mẫu (.xlsx/.docx)", false, t, |_, tx| {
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
                                Ok((_, name)) => s.set_status(format!("Đã nhập mẫu: {name}"), false),
                                Err(e) => s.set_status(e, true),
                            }
                        }
                    });
                }))
                .child(btn("tpl-reset", "Khôi phục mặc định", false, t, |s, _| {
                    let _ = s.backend.workspace.reset_template(TemplateFormat::Excel);
                    let _ = s.backend.workspace.reset_template(TemplateFormat::Docx);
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
}

fn settings_glossary(s: &State, t: tok::Theme) -> El {
    let add_row = row()
        .w_full()
        .gap(space::S2)
        .child(
            el().w(200.0).h(30.0).px(space::S2).radius(radius::MD).fill(t.card).border(1.0, t.card_border).center_y()
                .child(text_input(&s.glossary_correct_edit, type_::BODY).key("gl-correct").w_full().label("Từ đúng").placeholder("Từ đúng…", t.text_secondary).color(t.text).on_edit(|s: &mut State| &mut s.glossary_correct_edit)),
        )
        .child(
            el().grow(1.0).h(30.0).px(space::S2).radius(radius::MD).fill(t.card).border(1.0, t.card_border).center_y()
                .child(text_input(&s.glossary_heard_edit, type_::BODY).key("gl-heard").w_full().label("Hay nghe nhầm").placeholder("Hay nghe nhầm…", t.text_secondary).color(t.text).on_edit(|s: &mut State| &mut s.glossary_heard_edit)),
        )
        .child(btn("gl-add", "+ Thêm", true, t, |s, _| {
            let c = s.glossary_correct_edit.text.trim().to_owned();
            if c.is_empty() {
                return;
            }
            let heard = s.glossary_heard_edit.text.trim().to_owned();
            s.glossary.push(Term { correct: c, heard_as: heard, note: String::new() });
            let _ = s.backend.workspace.save_glossary(&s.glossary);
            s.glossary_correct_edit = TextEdit::new("");
            s.glossary_heard_edit = TextEdit::new("");
            s.set_status("Đã lưu thuật ngữ mới.", false);
        }));

    let mut list = col().w_full().gap(space::S1).child(add_row);
    for (i, term) in s.glossary.iter().enumerate() {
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
                .child(
                    text(format!("{} ← {}", term.correct, term.heard_as))
                        .font(type_::BODY)
                        .color(t.text)
                        .grow(1.0),
                )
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
                    btn("mcp-all", "Kết nối tất cả", true, t, |s, _| {
                        match s.backend.install_mcp_client("all") {
                            Ok(v) => {
                                s.mcp_status = v;
                                s.set_status("Đã kết nối tất cả ứng dụng AI.", false);
                            }
                            Err(e) => s.set_status(e, true),
                        }
                    })
                } else {
                    text("✓ Tất cả đã sẵn sàng").font(type_::LABEL).color(OK_GREEN)
                }),
        );

    for c in &s.mcp_status.clients {
        let cid = c.id.clone();
        let cname = c.name.clone();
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
                    btn(format!("mcp-inst-{cid}"), "Kết nối ngay", true, t, move |s, _| {
                        match s.backend.install_mcp_client(&cid) {
                            Ok(v) => {
                                s.mcp_status = v;
                                s.set_status(format!("Đã kết nối {cname}."), false);
                            }
                            Err(e) => s.set_status(e, true),
                        }
                    })
                }),
        );
    }

    let gn_url = s.mcp_status.goodnotes_url.clone();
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
                .child(btn("mcp-copy-gn", "Chép URL Goodnotes", false, t, move |s, tx| {
                    tx.copy(gn_url.clone());
                    s.set_status("Đã sao chép URL Goodnotes MCP.", false);
                })),
        )
}

fn settings_storage(s: &State, t: tok::Theme) -> El {
    let mut col_box = col().w_full().gap(space::S2);
    if let Some(ref st) = s.storage_stats {
        let bucket = |key: &'static str, label: &'static str, files: usize, bytes: u64, target: CleanupTarget| {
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
                .child(btn(format!("clr-{key}"), "Dọn", false, t, move |s, _| {
                    let active: Vec<u64> = s.jobs.iter().filter(|j| j.state.is_active()).map(|j| j.id).collect();
                    let _ = s.backend.workspace.clear_storage(&s.backend.output_dir, target, &active);
                    s.refresh_settings();
                    s.set_status("Đã dọn dung lượng.", false);
                }))
        };
        col_box = col_box
            .child(bucket("st-cache", "Bộ nhớ đệm (cache)", st.cache.files, st.cache.bytes, CleanupTarget::Cache))
            .child(bucket("st-clean", "Bản làm sạch", st.cleaned.files, st.cleaned.bytes, CleanupTarget::Cleaned))
            .child(bucket("st-diag", "Sơ đồ", st.diagrams.files, st.diagrams.bytes, CleanupTarget::Diagrams))
            .child(bucket("st-tr", "Bản chép lời", st.transcripts.files, st.transcripts.bytes, CleanupTarget::Transcripts));
    }
    col_box
}
