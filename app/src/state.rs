//! Full application state for A-Sir on Rune.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use asr_core::ai::{AiSettings, Provider};
use asr_core::context::MeetingContext;
use asr_core::glossary::Term;
use asr_core::transcript::Line as TranscriptLine;
use asr_core::voice_memos::Recording;
use asr_core::workspace::StorageStats;
use asr_core::{Job, RecordingType};
use rune::{AppHandle, Pixels, Player, TextEdit, Waker};
use serde::{Deserialize, Serialize};

use crate::backend::{Backend, McpStatusView};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GroupStyle {
    pub color: String,
    pub icon: String,
}

impl Default for GroupStyle {
    fn default() -> Self {
        Self {
            color: "blue".into(),
            icon: "folder".into(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum QueueKind {
    #[default]
    Audio,
    Text,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum MainView {
    #[default]
    Records,
    LiveRecording,
    VoiceMemos,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum RecordTab {
    #[default]
    Transcript,
    AiClean,
    Note,
    Diagram,
    Context,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    Speech,
    Ai,
    Minutes,
    Glossary,
    Mcp,
    Storage,
}

#[derive(Clone)]
pub struct GoodnotesForm {
    pub open: bool,
    pub template: String,
    pub page_size: String,
    pub orientation: String,
    pub include_diagram: bool,
    pub diagram_template: String,
    pub include_context_images: bool,
    pub sync_to_icloud: bool,
    pub blank_template: bool,
}

impl Default for GoodnotesForm {
    fn default() -> Self {
        Self {
            open: false,
            template: "cornell".into(),
            page_size: "ipad_11".into(),
            orientation: "portrait".into(),
            include_diagram: true,
            diagram_template: "dot_grid".into(),
            include_context_images: true,
            sync_to_icloud: true,
            blank_template: false,
        }
    }
}

pub struct State {
    pub backend: Backend,
    pub handle: Option<AppHandle<State>>,

    // Navigation
    pub view: MainView,
    pub record_tab: RecordTab,
    pub settings_tab: SettingsTab,

    // Queue & groups
    pub jobs: Vec<Job>,
    pub groups: Vec<String>,
    pub paused: bool,
    pub busy: bool,
    pub selected_group: Option<String>,
    pub collapsed_groups: BTreeSet<String>,
    pub queue_kind: QueueKind,
    pub search_open: bool,
    pub search_edit: TextEdit,
    pub selected_job: Option<u64>,
    pub merge_selection: Vec<u64>,
    pub menu_job_id: Option<u64>,
    pub menu_group: Option<String>,
    pub rename_open: bool,
    pub rename_edit: TextEdit,
    pub new_group_open: bool,
    pub new_group_edit: TextEdit,
    pub new_group_color: String,
    pub new_group_icon: String,
    pub group_styles: BTreeMap<String, GroupStyle>,

    // Loaded data for selected job
    pub transcript_text: String,
    pub transcript_lines: Vec<TranscriptLine>,
    pub ai_clean_text: String,
    pub ai_clean_meta: Option<serde_json::Value>,
    pub ai_clean_view_full: bool,
    pub note_json: Option<serde_json::Value>,
    pub diagram_json: Option<serde_json::Value>,
    pub diagram_pixels: Option<Pixels>,
    pub diagram_zoom: f32,
    pub context: MeetingContext,
    pub context_notes_edit: TextEdit,

    // In-app native audio player (click timestamp to play & seek)
    pub waker: Option<Waker>,
    pub audio_player: Option<Player>,
    pub audio_job_id: Option<u64>,
    pub audio_path: Option<PathBuf>,
    pub audio_rate: f32,

    // Inline note editor
    pub note_editing: bool,
    pub note_summary_edit: TextEdit,
    pub note_discussion_edit: TextEdit,
    pub note_rows_edit: Vec<(TextEdit, TextEdit, TextEdit)>,

    // Theme & visual previews
    pub dark_mode: bool,
    pub goodnotes_previews: Vec<(&'static str, &'static str, &'static str, Pixels)>,

    // Live recording & Voice Memos
    pub live_active: bool,
    pub live_type: RecordingType,
    pub live_preview: String,
    pub memos: Vec<Recording>,
    pub memos_error: Option<String>,

    // Settings state
    pub ai_settings: AiSettings,
    pub key_hints: BTreeMap<Provider, String>,
    pub key_provider: Provider,
    pub api_key_edit: TextEdit,
    pub glossary: Vec<Term>,
    pub glossary_correct_edit: TextEdit,
    pub glossary_heard_edit: TextEdit,
    pub mcp_status: McpStatusView,
    pub storage_stats: Option<StorageStats>,
    pub model_download_pct: Option<(String, u8)>,

    // Goodnotes PDF panel, export dropdowns & feedback
    pub goodnotes: GoodnotesForm,
    pub note_export_open: bool,
    pub diagram_export_open: bool,
    pub hover_hint: Option<&'static str>,
    pub working_msg: Option<String>,
    pub status_msg: Option<String>,
    pub status_error: bool,
}

impl State {
    pub fn new(backend: Backend) -> Self {
        let jobs = backend.runner.jobs();
        let groups = backend.runner.groups();
        let paused = backend.runner.is_paused();
        let busy = backend.runner.is_busy();
        let ai_settings = backend.workspace.ai_settings();
        let key_hints = backend.workspace.key_hints().unwrap_or_default();
        let glossary = backend.workspace.glossary();
        let mcp_status = backend.mcp_status();
        let group_styles = load_group_styles(&backend.data_dir);
        let has_audio_jobs = jobs
            .iter()
            .any(|j| j.model.as_deref() != Some("text-import"));
        let queue_kind = if has_audio_jobs || jobs.is_empty() {
            QueueKind::Audio
        } else {
            QueueKind::Text
        };
        let first_done = jobs
            .iter()
            .find(|j| matches!(j.state, asr_core::JobState::Done { .. }))
            .map(|j| j.id);

        let mut s = Self {
            backend,
            handle: None,
            view: MainView::Records,
            record_tab: RecordTab::Transcript,
            settings_tab: SettingsTab::Speech,
            jobs,
            groups,
            paused,
            busy,
            selected_group: None,
            collapsed_groups: BTreeSet::new(),
            queue_kind,
            search_open: false,
            search_edit: TextEdit::new(""),
            selected_job: None,
            merge_selection: Vec::new(),
            menu_job_id: None,
            menu_group: None,
            rename_open: false,
            rename_edit: TextEdit::new(""),
            new_group_open: false,
            new_group_edit: TextEdit::new(""),
            new_group_color: "blue".into(),
            new_group_icon: "folder".into(),
            group_styles,
            transcript_text: String::new(),
            transcript_lines: Vec::new(),
            ai_clean_text: String::new(),
            ai_clean_meta: None,
            ai_clean_view_full: false,
            note_json: None,
            diagram_json: None,
            diagram_pixels: None,
            diagram_zoom: 1.0,
            context: MeetingContext::default(),
            context_notes_edit: TextEdit::new(""),
            waker: None,
            audio_player: None,
            audio_job_id: None,
            audio_path: None,
            audio_rate: 1.0,
            note_editing: false,
            note_summary_edit: TextEdit::new(""),
            note_discussion_edit: TextEdit::new(""),
            note_rows_edit: Vec::new(),
            dark_mode: false,
            goodnotes_previews: build_goodnotes_previews(),
            live_active: false,
            live_type: RecordingType::Meeting,
            live_preview: String::new(),
            memos: Vec::new(),
            memos_error: None,
            key_provider: ai_settings.default_provider,
            ai_settings,
            key_hints,
            api_key_edit: TextEdit::new(""),
            glossary,
            glossary_correct_edit: TextEdit::new(""),
            glossary_heard_edit: TextEdit::new(""),
            mcp_status,
            storage_stats: None,
            model_download_pct: None,
            goodnotes: GoodnotesForm::default(),
            note_export_open: false,
            diagram_export_open: false,
            hover_hint: None,
            working_msg: None,
            status_msg: None,
            status_error: false,
        };
        if let Some(id) = first_done {
            s.select_job(id);
        }
        s
    }

    pub fn set_group_style(&mut self, group: &str, color: Option<String>, icon: Option<String>) {
        let entry = self
            .group_styles
            .entry(group.to_owned())
            .or_default();
        if let Some(c) = color {
            entry.color = c;
        }
        if let Some(i) = icon {
            entry.icon = i;
        }
        save_group_styles(&self.backend.data_dir, &self.group_styles);
    }

    pub fn set_status(&mut self, msg: impl Into<String>, error: bool) {
        self.status_msg = Some(msg.into());
        self.status_error = error;
    }

    pub fn sync_jobs(&mut self, jobs: Vec<Job>) {
        self.jobs = jobs;
        self.merge_selection
            .retain(|id| self.jobs.iter().any(|j| j.id == *id));
        if let Some(sel) = self.selected_job
            && !self.jobs.iter().any(|j| j.id == sel)
        {
            self.selected_job = None;
            self.transcript_text.clear();
            self.transcript_lines.clear();
            self.ai_clean_text.clear();
            self.note_json = None;
            self.diagram_json = None;
            self.diagram_pixels = None;
        }
    }

    pub fn select_job(&mut self, id: u64) {
        self.selected_job = Some(id);
        self.view = MainView::Records;
        self.reload_selected();
    }

    pub fn reload_selected(&mut self) {
        let Some(id) = self.selected_job else {
            return;
        };
        self.context = self.backend.workspace.context_store().load(id);
        self.context_notes_edit = TextEdit::new(self.context.notes.clone());

        self.note_editing = false;
        if self.audio_job_id != Some(id) {
            if let Some(ref p) = self.audio_player {
                p.pause();
            }
            self.audio_player = None;
            self.audio_job_id = None;
            self.audio_path = None;
        }
        match self.backend.runner.transcript(id) {
            Ok(tr) => {
                self.transcript_text = tr.text().unwrap_or_default();
                self.transcript_lines = asr_core::transcript::lines(&self.transcript_text);
                let src = tr.source().to_path_buf();
                if src.exists()
                    && src
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|ext| !matches!(ext.to_ascii_lowercase().as_str(), "txt" | "md"))
                {
                    self.audio_path = Some(src);
                }
                self.ai_clean_text = tr.read_ai_cleaned().ok().flatten().unwrap_or_default();
                self.ai_clean_meta = tr.load_ai_clean_meta();
                self.note_json = tr.note().ok().flatten();
                self.diagram_json = tr.diagram().ok().flatten();
            }
            Err(_) => {
                self.transcript_text.clear();
                self.transcript_lines.clear();
                self.ai_clean_text.clear();
                self.ai_clean_meta = None;
                self.note_json = None;
                self.diagram_json = None;
            }
        }
        if self.record_tab == RecordTab::Diagram {
            self.rebuild_diagram_pixels();
        } else {
            self.diagram_pixels = None;
        }
    }

    pub fn ensure_audio_player(&mut self, id: u64) -> bool {
        if self.audio_job_id == Some(id) && self.audio_player.is_some() {
            return true;
        }
        let Some(path) = self.audio_path.clone() else {
            self.set_status("Bản ghi này không có file âm thanh nguồn (hoặc là file văn bản nhập trực tiếp).", true);
            return false;
        };
        if !path.exists() {
            self.set_status(format!("Không tìm thấy file âm thanh: {}", path.display()), true);
            return false;
        }
        let player = Player::audio(path);
        if let Some(ref w) = self.waker {
            player.set_waker(w.clone());
        }
        player.set_rate(self.audio_rate);
        player.preload();
        self.audio_player = Some(player);
        self.audio_job_id = Some(id);
        true
    }

    pub fn play_audio_at(&mut self, id: u64, seconds: f64) {
        if !self.ensure_audio_player(id) {
            return;
        }
        if let Some(ref player) = self.audio_player {
            player.seek(seconds.max(0.0));
            player.play();
        }
    }

    pub fn toggle_audio_play(&mut self, id: u64) {
        if !self.ensure_audio_player(id) {
            return;
        }
        if let Some(ref player) = self.audio_player {
            if player.is_playing() {
                player.pause();
            } else {
                player.play();
            }
        }
    }

    pub fn cycle_audio_rate(&mut self) {
        self.audio_rate = match self.audio_rate {
            r if (r - 1.0).abs() < 0.05 => 1.25,
            r if (r - 1.25).abs() < 0.05 => 1.5,
            r if (r - 1.5).abs() < 0.05 => 2.0,
            _ => 1.0,
        };
        if let Some(ref player) = self.audio_player {
            player.set_rate(self.audio_rate);
        }
    }

    pub fn rebuild_diagram_pixels(&mut self) {
        self.diagram_pixels = None;
        let Some(ref val) = self.diagram_json else {
            return;
        };
        let Ok(diag) = serde_json::from_value::<asr_core::diagram::ProcessDiagram>(val.clone())
        else {
            return;
        };
        let Ok(rendered) = asr_core::diagram_render::render_diagram(&diag) else {
            return;
        };
        if let Some((w, h, rgba)) = rasterize_svg_with_system_fonts(&rendered.svg, 1400) {
            self.diagram_pixels = Some(Pixels::from_rgba(w, h, rgba));
        }
    }

    pub fn begin_note_edit(&mut self) {
        let Some(ref val) = self.note_json else {
            return;
        };
        let summary = val
            .get("summary")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        let discussion = val
            .get("discussion")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        let rows = crate::backend::note_value_to_meeting_rows(val)
            .into_iter()
            .map(|r| {
                (
                    TextEdit::new(r.title),
                    TextEdit::new(r.agreed),
                    TextEdit::new(r.note),
                )
            })
            .collect();
        self.note_summary_edit = TextEdit::new(summary);
        self.note_discussion_edit = TextEdit::new(discussion);
        self.note_rows_edit = rows;
        self.note_editing = true;
    }

    pub fn save_note_edit(&mut self) {
        let Some(id) = self.selected_job else {
            return;
        };
        let mut val = self
            .note_json
            .clone()
            .unwrap_or_else(|| serde_json::json!({}));
        if let Some(obj) = val.as_object_mut() {
            obj.insert(
                "summary".into(),
                serde_json::Value::String(self.note_summary_edit.text.trim().to_owned()),
            );
            let disc: Vec<serde_json::Value> = self
                .note_discussion_edit
                .text
                .lines()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty())
                .map(|l| serde_json::Value::String(l.to_owned()))
                .collect();
            obj.insert("discussion".into(), serde_json::Value::Array(disc));
            let items: Vec<serde_json::Value> = self
                .note_rows_edit
                .iter()
                .filter(|(t, c, n)| {
                    !t.text.trim().is_empty()
                        || !c.text.trim().is_empty()
                        || !n.text.trim().is_empty()
                })
                .map(|(t, c, n)| {
                    serde_json::json!({
                        "title": t.text.trim(),
                        "agreed": c.text.trim(),
                        "note": n.text.trim(),
                    })
                })
                .collect();
            obj.insert("items".into(), serde_json::Value::Array(items));
        }
        let html = crate::backend::note_value_to_email_html(&val);
        match self
            .backend
            .runner
            .transcript(id)
            .and_then(|tr| tr.save_note(&val, &html))
        {
            Ok(_) => {
                self.note_json = Some(val);
                self.note_editing = false;
                self.set_status("Đã lưu thay đổi biên bản.", false);
            }
            Err(e) => self.set_status(format!("Lưu biên bản lỗi: {e}"), true),
        }
    }

    pub fn refresh_settings(&mut self) {
        self.ai_settings = self.backend.workspace.ai_settings();
        self.key_hints = self.backend.workspace.key_hints().unwrap_or_default();
        self.glossary = self.backend.workspace.glossary();
        self.mcp_status = self.backend.mcp_status();
        let active_ids: Vec<u64> = self
            .jobs
            .iter()
            .filter(|j| j.state.is_active())
            .map(|j| j.id)
            .collect();
        self.storage_stats = Some(
            self.backend
                .workspace
                .storage_stats(&self.backend.output_dir, &active_ids),
        );
    }

    pub fn load_voice_memos(&mut self) {
        self.memos.clear();
        self.memos_error = None;
        let folder = asr_core::voice_memos::folder(&crate::backend::home_dir());
        match asr_core::voice_memos::list(&folder) {
            Ok(list) => self.memos = list,
            Err(e) => self.memos_error = Some(format!("{e:?}")),
        }
    }
}

fn load_group_styles(data_dir: &std::path::Path) -> BTreeMap<String, GroupStyle> {
    let path = data_dir.join("group-styles.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_group_styles(data_dir: &std::path::Path, styles: &BTreeMap<String, GroupStyle>) {
    let path = data_dir.join("group-styles.json");
    if let Ok(json) = serde_json::to_string_pretty(styles) {
        let _ = std::fs::write(path, json);
    }
}

const PATRICK_HAND_TTF: &[u8] = include_bytes!("../assets/PatrickHand-Regular.ttf");

static SYSTEM_FONTS: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();

fn system_fontdb() -> Arc<resvg::usvg::fontdb::Database> {
    SYSTEM_FONTS
        .get_or_init(|| {
            let mut db = resvg::usvg::fontdb::Database::new();
            db.load_font_data(PATRICK_HAND_TTF.to_vec());
            db.load_system_fonts();
            Arc::new(db)
        })
        .clone()
}

fn rasterize_svg_with_system_fonts(svg: &str, max_dim: u32) -> Option<(u32, u32, Vec<u8>)> {
    let mut opt = resvg::usvg::Options::default();
    opt.font_family = "Patrick Hand".into();
    opt.fontdb = system_fontdb();
    let tree = resvg::usvg::Tree::from_str(svg, &opt).ok()?;
    let size = tree.size();
    let (sw, sh) = (size.width().max(1.0), size.height().max(1.0));
    let scale = (max_dim as f32 / sw.max(sh)).min(2.0);
    let w = (sw * scale).ceil().max(1.0) as u32;
    let h = (sh * scale).ceil().max(1.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    let tf = resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, tf, &mut pixmap.as_mut());
    // tiny_skia produces premultiplied RGBA; convert to straight RGBA for Rune Pixels::from_rgba
    let mut rgba = pixmap.take();
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            px[0] = ((px[0] as u32 * 255 + a / 2) / a).min(255) as u8;
            px[1] = ((px[1] as u32 * 255 + a / 2) / a).min(255) as u8;
            px[2] = ((px[2] as u32 * 255 + a / 2) / a).min(255) as u8;
        }
    }
    Some((w, h, rgba))
}

fn build_goodnotes_previews() -> Vec<(&'static str, &'static str, &'static str, Pixels)> {
    const SPECS: &[(&str, &str, &str, &str)] = &[
        (
            "cornell",
            "Cornell Notes",
            "Cột câu hỏi + ghi chú + tóm tắt",
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 156"><rect width="120" height="156" rx="6" fill="#fffdf7" stroke="#cbd5e1" stroke-width="2"/><rect x="8" y="8" width="104" height="18" rx="3" fill="#1d4ed8" opacity="0.14"/><line x1="40" y1="30" x2="40" y2="122" stroke="#dc2626" stroke-width="1.5" opacity="0.65"/><line x1="8" y1="122" x2="112" y2="122" stroke="#1d4ed8" stroke-width="1.5" opacity="0.6"/><line x1="46" y1="42" x2="108" y2="42" stroke="#cbd5e1"/><line x1="46" y1="56" x2="108" y2="56" stroke="#cbd5e1"/><line x1="46" y1="70" x2="108" y2="70" stroke="#cbd5e1"/><line x1="46" y1="84" x2="108" y2="84" stroke="#cbd5e1"/><line x1="46" y1="98" x2="108" y2="98" stroke="#cbd5e1"/><line x1="46" y1="112" x2="108" y2="112" stroke="#cbd5e1"/><rect x="12" y="38" width="22" height="5" rx="2" fill="#475569" opacity="0.45"/><rect x="12" y="66" width="20" height="5" rx="2" fill="#475569" opacity="0.45"/><rect x="12" y="130" width="96" height="16" rx="3" fill="#eff6ff"/></svg>"##,
        ),
        (
            "meeting",
            "Meeting Minutes",
            "Bảng chủ đề & hành động chuẩn",
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 156"><rect width="120" height="156" rx="6" fill="#ffffff" stroke="#cbd5e1" stroke-width="2"/><rect x="8" y="8" width="104" height="20" rx="3" fill="#1d4ed8"/><rect x="10" y="34" width="100" height="14" rx="2" fill="#e2e8f0"/><rect x="10" y="52" width="100" height="20" rx="2" fill="#f8fafc" stroke="#e2e8f0"/><rect x="10" y="76" width="100" height="20" rx="2" fill="#ffffff" stroke="#e2e8f0"/><rect x="10" y="100" width="100" height="20" rx="2" fill="#f8fafc" stroke="#e2e8f0"/><rect x="10" y="126" width="100" height="20" rx="3" fill="#dbeafe"/></svg>"##,
        ),
        (
            "product",
            "Product Spec",
            "Mục tiêu, tính năng & lộ trình",
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 156"><rect width="120" height="156" rx="6" fill="#ffffff" stroke="#cbd5e1" stroke-width="2"/><rect x="8" y="8" width="104" height="22" rx="4" fill="#0f172a"/><rect x="10" y="38" width="46" height="36" rx="4" fill="#eff6ff" stroke="#93c5fd"/><rect x="64" y="38" width="46" height="36" rx="4" fill="#f0fdf4" stroke="#86efac"/><rect x="10" y="82" width="100" height="28" rx="4" fill="#f8fafc" stroke="#cbd5e1"/><rect x="10" y="118" width="100" height="28" rx="4" fill="#fef3c7" stroke="#fcd34d"/></svg>"##,
        ),
        (
            "dot_grid",
            "Dot Grid",
            "Giấy chấm bi tự do cho Apple Pencil",
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 156"><rect width="120" height="156" rx="6" fill="#fdfbf7" stroke="#cbd5e1" stroke-width="2"/><g fill="#94a3b8"><circle cx="20" cy="24" r="1.6"/><circle cx="40" cy="24" r="1.6"/><circle cx="60" cy="24" r="1.6"/><circle cx="80" cy="24" r="1.6"/><circle cx="100" cy="24" r="1.6"/><circle cx="20" cy="48" r="1.6"/><circle cx="40" cy="48" r="1.6"/><circle cx="60" cy="48" r="1.6"/><circle cx="80" cy="48" r="1.6"/><circle cx="100" cy="48" r="1.6"/><circle cx="20" cy="72" r="1.6"/><circle cx="40" cy="72" r="1.6"/><circle cx="60" cy="72" r="1.6"/><circle cx="80" cy="72" r="1.6"/><circle cx="100" cy="72" r="1.6"/><circle cx="20" cy="96" r="1.6"/><circle cx="40" cy="96" r="1.6"/><circle cx="60" cy="96" r="1.6"/><circle cx="80" cy="96" r="1.6"/><circle cx="100" cy="96" r="1.6"/><circle cx="20" cy="120" r="1.6"/><circle cx="40" cy="120" r="1.6"/><circle cx="60" cy="120" r="1.6"/><circle cx="80" cy="120" r="1.6"/><circle cx="100" cy="120" r="1.6"/><circle cx="20" cy="140" r="1.6"/><circle cx="40" cy="140" r="1.6"/><circle cx="60" cy="140" r="1.6"/><circle cx="80" cy="140" r="1.6"/><circle cx="100" cy="140" r="1.6"/></g></svg>"##,
        ),
        (
            "graph",
            "Graph Paper",
            "Giấy ô ly kẻ bảng & vẽ kiến trúc",
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 156"><rect width="120" height="156" rx="6" fill="#ffffff" stroke="#cbd5e1" stroke-width="2"/><g stroke="#cbd5e1" stroke-width="0.9"><line x1="24" y1="8" x2="24" y2="148"/><line x1="48" y1="8" x2="48" y2="148"/><line x1="72" y1="8" x2="72" y2="148"/><line x1="96" y1="8" x2="96" y2="148"/><line x1="8" y1="30" x2="112" y2="30"/><line x1="8" y1="54" x2="112" y2="54"/><line x1="8" y1="78" x2="112" y2="78"/><line x1="8" y1="102" x2="112" y2="102"/><line x1="8" y1="126" x2="112" y2="126"/></g></svg>"##,
        ),
    ];

    SPECS
        .iter()
        .map(|(id, name, desc, svg)| {
            let px = rune::image::svg_rgba(svg.as_bytes(), 160)
                .map(|(w, h, rgba)| Pixels::from_rgba(w, h, rgba))
                .unwrap_or_else(|_| Pixels::new());
            (*id, *name, *desc, px)
        })
        .collect()
}
