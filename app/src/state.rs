//! Full application state for A-Sir on Rune.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use asr_core::ai::{AiSettings, Provider};
use asr_core::context::MeetingContext;
use asr_core::diagram_examples::DiagramExample;
use asr_core::glossary::Term;
use asr_core::models::DiscoveredModel;
use asr_core::transcript::Line as TranscriptLine;
use asr_core::voice_memos::Recording;
use asr_core::workspace::{ProfilesConfig, StorageStats, UpdateInfo};
use asr_core::{Job, RecordingType};
use rune::{AppHandle, Pixels, Player, TextEdit, Waker};
use serde::{Deserialize, Serialize};

use crate::backend::{Backend, McpStatusView};
use crate::diagram_ui::DiagramHitbox;
use crate::features::{
    ActivityInsights, Bookmark, ChatMessage, LocalLlmConfig, NoteOutputMode, ProjectTask, SearchHit,
};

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
#[allow(dead_code)]
pub enum MainView {
    #[default]
    Records,
    LiveRecording,
    VoiceMemos,
    Search,
    Tasks,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum RecordTab {
    #[default]
    Transcript,
    AiClean,
    Note,
    Diagram,
    Chat,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BtnFeedback {
    Busy(String),
    Success(String),
    Error(String),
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
    pub clear_queue_confirm: bool,
    pub narrow_queue_open: bool,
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
    pub tr_editing_line: Option<usize>,
    pub tr_line_edit: TextEdit,
    #[allow(dead_code)]
    pub speaker_editing_line: Option<usize>,
    #[allow(dead_code)]
    pub speaker_name_edit: TextEdit,
    pub bookmarks: BTreeMap<u64, Vec<Bookmark>>,
    pub fts_query_edit: TextEdit,
    pub fts_hits: Vec<SearchHit>,
    pub ai_clean_text: String,
    pub ai_clean_meta: Option<serde_json::Value>,
    pub ai_clean_view_full: bool,
    pub ai_clean_editing_idx: Option<usize>,
    pub ai_clean_line_edit: TextEdit,
    pub ai_clean_provider: Option<Provider>,
    pub ai_clean_prov_open: bool,
    note_stamps: BTreeMap<u64, Option<std::time::SystemTime>>,
    last_document_poll: Option<std::time::Instant>,
    document_conflict: bool,
    pub diagram_conflict: bool,
    pub edit_items: serde_json::Value,
    edit_base: serde_json::Value,
    pub diagram_base: Option<serde_json::Value>,
    pub note_json: Option<serde_json::Value>,
    pub note_provider: Option<Provider>,
    pub note_prov_open: bool,
    pub note_profile_id: Option<String>,
    pub note_prof_open: bool,
    pub note_output_mode: NoteOutputMode,
    pub note_mode_open: bool,
    pub note_output_lang: String,
    pub note_lang_open: bool,
    pub note_use_context: bool,
    pub chat_messages: BTreeMap<u64, Vec<ChatMessage>>,
    pub chat_action_queue: Vec<(u64, crate::features::ChatAppAction)>,
    pub chat_input_edit: TextEdit,
    pub diagram_json: Option<serde_json::Value>,
    pub diagram_initial: Option<serde_json::Value>,
    pub diagram_variants: BTreeMap<String, serde_json::Value>,
    pub diagram_strategy: String,
    pub diagram_uncertainty_mode: String,
    pub diagram_source: String,
    pub diagram_stale: bool,
    pub diagram_pixels: Option<Pixels>,
    pub diagram_svg_size: (f32, f32),
    pub diagram_hitboxes: Vec<DiagramHitbox>,
    pub diagram_zoom: f32,
    pub diagram_strategy_open: bool,
    pub diagram_strategy_search: TextEdit,
    pub diagram_uncertainty_open: bool,
    pub diagram_fullscreen: bool,
    pub diagram_dark: bool,
    pub diagram_focus_node: Option<String>,
    pub diagram_editing_node: Option<(String, String)>,
    pub diagram_note_pos: Option<(f32, f32)>,
    pub diagram_note_edit: TextEdit,
    pub diagram_drag_note: Option<(String, String, f64, f64)>,
    pub diagram_drag_preview: Option<(f32, f32, String)>,
    pub diagram_pan_scroll: (f32, f32),
    pub diagram_panning: Option<(f32, f32)>,
    pub diagram_strategy_previews: BTreeMap<&'static str, Pixels>,
    pub diagram_uncertainty_previews: BTreeMap<&'static str, Pixels>,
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
    pub note_open_evidence: Option<usize>,
    pub note_summary_edit: TextEdit,
    pub note_discussion_edit: TextEdit,
    pub note_rows_edit: Vec<(TextEdit, TextEdit, TextEdit)>,
    pub note_actions_edit: Vec<TextEdit>,
    pub note_pending_edit: Vec<(TextEdit, TextEdit)>,

    // Theme & visual previews
    pub dark_mode: bool,
    pub goodnotes_previews: Vec<(&'static str, &'static str, &'static str, Pixels)>,
    pub ram_gb: u64,

    // Drag-drop, onboarding & guided tour
    pub file_drop_hover: bool,
    pub onboarding_open: bool,
    pub tour_open: bool,
    pub tour_step: usize,

    // Live recording & Voice Memos
    pub live_active: bool,
    pub live_type: RecordingType,
    pub live_preview: String,
    pub live_started_at: Option<std::time::Instant>,
    pub live_memo_edit: TextEdit,
    pub live_memos: Vec<(String, String)>,
    pub memos: Vec<Recording>,
    pub memo_selection: BTreeSet<usize>,
    pub memos_error: Option<String>,

    // Project Tasks & Insights
    pub project_tasks: Vec<ProjectTask>,
    pub activity_insights: ActivityInsights,
    pub tasks_filter_group: Option<String>,
    pub tasks_show_done: bool,

    // Local LLM (OpenAI-compatible)
    pub local_llm: LocalLlmConfig,
    pub local_llm_url_edit: TextEdit,
    pub local_llm_model_edit: TextEdit,
    pub local_llm_key_edit: TextEdit,

    // Settings state
    pub ai_settings: AiSettings,
    pub key_hints: BTreeMap<Provider, String>,
    pub key_provider: Provider,
    pub api_key_edit: TextEdit,
    pub ai_models_list: BTreeMap<Provider, Vec<String>>,
    pub glossary: Vec<Term>,
    pub glossary_correct_edit: TextEdit,
    pub glossary_heard_edit: TextEdit,
    pub glossary_note_edit: TextEdit,
    pub summary_profiles: ProfilesConfig,
    pub diagram_examples: Vec<DiagramExample>,
    #[allow(dead_code)]
    pub example_domain_editing: Option<String>,
    #[allow(dead_code)]
    pub example_domain_edit: TextEdit,
    pub hf_query_edit: TextEdit,
    pub hf_results: Vec<DiscoveredModel>,
    pub custom_model_open: bool,
    pub custom_model_id_edit: TextEdit,
    pub custom_model_name_edit: TextEdit,
    pub custom_model_url_edit: TextEdit,
    pub update_info: Option<UpdateInfo>,
    pub mcp_status: McpStatusView,
    pub storage_stats: Option<StorageStats>,
    pub model_download_pct: Option<(String, u8)>,

    // Goodnotes PDF panel, export dropdowns & feedback
    pub goodnotes: GoodnotesForm,
    pub note_export_open: bool,
    pub diagram_export_open: bool,
    pub hover_hint: Option<&'static str>,
    pub working_msg: Option<String>,
    pub working_started: Option<std::time::Instant>,
    pub working_est_secs: u64,
    pub status_msg: Option<String>,
    pub status_error: bool,
    pub btn_states: BTreeMap<String, (u64, BtnFeedback)>,
    pub btn_seq: u64,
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
        let summary_profiles = backend.workspace.summary_profiles();
        let diagram_examples = backend.workspace.diagram_examples();
        let mcp_status = backend.mcp_status();
        let group_styles = load_group_styles(&backend.data_dir);
        let (diagram_zoom, diagram_dark) = load_diagram_view(&backend.data_dir);
        let bookmarks = crate::features::load_bookmarks(&backend.data_dir);
        let local_llm = crate::features::load_local_llm(&backend.data_dir);
        let (project_tasks, activity_insights) =
            crate::features::collect_tasks_and_insights(&backend, &jobs, &bookmarks);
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

        let onboarding_flag = backend.data_dir.join("onboarding-done.flag");
        let onboarding_open = !onboarding_flag.exists() && (!backend.models.are_ready() || key_hints.is_empty());
        let ram_gb = crate::backend::detect_ram_gb();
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
            clear_queue_confirm: false,
            narrow_queue_open: true,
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
            tr_editing_line: None,
            tr_line_edit: TextEdit::new(""),
            speaker_editing_line: None,
            speaker_name_edit: TextEdit::new(""),
            bookmarks,
            fts_query_edit: TextEdit::new(""),
            fts_hits: Vec::new(),
            ai_clean_text: String::new(),
            ai_clean_meta: None,
            ai_clean_view_full: false,
            ai_clean_editing_idx: None,
            ai_clean_line_edit: TextEdit::new(""),
            ai_clean_provider: None,
            ai_clean_prov_open: false,
            note_stamps: BTreeMap::new(),
            last_document_poll: None,
            document_conflict: false,
            diagram_conflict: false,
            edit_items: serde_json::Value::Null,
            edit_base: serde_json::Value::Null,
            diagram_base: None,
            note_json: None,
            note_provider: None,
            note_prov_open: false,
            note_profile_id: None,
            note_prof_open: false,
            note_output_mode: NoteOutputMode::Meeting,
            note_mode_open: false,
            note_output_lang: "vi".into(),
            note_lang_open: false,
            note_use_context: true,
            chat_messages: BTreeMap::new(),
            chat_action_queue: Vec::new(),
            chat_input_edit: TextEdit::new(""),
            diagram_json: None,
            diagram_initial: None,
            diagram_variants: BTreeMap::new(),
            diagram_strategy: "auto".into(),
            diagram_uncertainty_mode: "off".into(),
            diagram_source: "raw".into(),
            diagram_stale: false,
            diagram_pixels: None,
            diagram_svg_size: (1.0, 1.0),
            diagram_hitboxes: Vec::new(),
            diagram_zoom,
            diagram_strategy_open: false,
            diagram_strategy_search: TextEdit::new(""),
            diagram_uncertainty_open: false,
            diagram_fullscreen: false,
            diagram_dark,
            diagram_focus_node: None,
            diagram_editing_node: None,
            diagram_note_pos: None,
            diagram_note_edit: TextEdit::new(""),
            diagram_drag_note: None,
            diagram_drag_preview: None,
            diagram_pan_scroll: (0.0, 0.0),
            diagram_panning: None,
            diagram_strategy_previews: crate::diagram_ui::build_strategy_previews(),
            diagram_uncertainty_previews: crate::diagram_ui::build_uncertainty_previews(),
            context: MeetingContext::default(),
            context_notes_edit: TextEdit::new(""),
            waker: None,
            audio_player: None,
            audio_job_id: None,
            audio_path: None,
            audio_rate: 1.0,
            note_editing: false,
            note_open_evidence: None,
            note_summary_edit: TextEdit::new(""),
            note_discussion_edit: TextEdit::new(""),
            note_rows_edit: Vec::new(),
            note_actions_edit: Vec::new(),
            note_pending_edit: Vec::new(),
            dark_mode: false,
            goodnotes_previews: build_goodnotes_previews(),
            ram_gb,
            file_drop_hover: false,
            onboarding_open,
            tour_open: false,
            tour_step: 0,
            live_active: false,
            live_type: RecordingType::Meeting,
            live_preview: String::new(),
            live_started_at: None,
            live_memo_edit: TextEdit::new(""),
            live_memos: Vec::new(),
            memos: Vec::new(),
            memo_selection: BTreeSet::new(),
            memos_error: None,
            project_tasks,
            activity_insights,
            tasks_filter_group: None,
            tasks_show_done: false,
            local_llm_url_edit: TextEdit::new(local_llm.base_url.clone()),
            local_llm_model_edit: TextEdit::new(local_llm.model.clone()),
            local_llm_key_edit: TextEdit::new(local_llm.api_key.clone()),
            local_llm,
            key_provider: ai_settings.default_provider,
            ai_settings,
            key_hints,
            api_key_edit: TextEdit::new(""),
            ai_models_list: BTreeMap::new(),
            glossary,
            glossary_correct_edit: TextEdit::new(""),
            glossary_heard_edit: TextEdit::new(""),
            glossary_note_edit: TextEdit::new(""),
            summary_profiles,
            diagram_examples,
            example_domain_editing: None,
            example_domain_edit: TextEdit::new(""),
            hf_query_edit: TextEdit::new("whisper vietnamese"),
            hf_results: Vec::new(),
            custom_model_open: false,
            custom_model_id_edit: TextEdit::new(""),
            custom_model_name_edit: TextEdit::new(""),
            custom_model_url_edit: TextEdit::new(""),
            update_info: None,
            mcp_status,
            storage_stats: None,
            model_download_pct: None,
            goodnotes: GoodnotesForm::default(),
            note_export_open: false,
            diagram_export_open: false,
            hover_hint: None,
            working_msg: None,
            working_started: None,
            working_est_secs: 0,
            status_msg: None,
            status_error: false,
            btn_states: BTreeMap::new(),
            btn_seq: 0,
        };
        if let Some(id) = first_done {
            s.select_job(id);
        }
        s
    }

    pub fn save_diagram_view_settings(&self) {
        save_diagram_view(&self.backend.data_dir, self.diagram_zoom, self.diagram_dark);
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

    pub fn start_working(&mut self, msg: impl Into<String>, est_secs: u64) {
        self.working_msg = Some(msg.into());
        self.working_started = Some(std::time::Instant::now());
        self.working_est_secs = est_secs;
    }

    pub fn stop_working(&mut self) {
        self.working_msg = None;
        self.working_started = None;
        self.working_est_secs = 0;
    }

    #[allow(dead_code)]
    pub fn formatted_working_msg(&self) -> Option<String> {
        let base = self.working_msg.as_ref()?;
        if let Some(started) = self.working_started
            && self.working_est_secs > 0
        {
            let elapsed = started.elapsed().as_secs();
            if self.working_est_secs > elapsed + 2 {
                let rem = self.working_est_secs - elapsed;
                return Some(format!("{base} · {elapsed}s · Ước tính còn ~{rem}s"));
            }
            return Some(format!("{base} · {elapsed}s · Sắp xong…"));
        }
        Some(base.clone())
    }

    pub fn dismiss_onboarding(&mut self) {
        self.onboarding_open = false;
        let _ = std::fs::write(self.backend.data_dir.join("onboarding-done.flag"), "1");
    }

    pub fn toggle_note_action(&mut self, idx: usize) {
        let Some(id) = self.selected_job else { return };
        let Some(mut val) = self.note_json.clone() else { return };
        if let Some(arr) = val.get_mut("actions").and_then(|v| v.as_array_mut())
            && let Some(item) = arr.get_mut(idx).and_then(|v| v.as_object_mut())
        {
            let cur = item.get("done").and_then(|v| v.as_bool()).unwrap_or(false);
            item.insert("done".into(), serde_json::json!(!cur));
            self.persist_note(id, val);
        }
    }

    pub fn btn_busy(&mut self, key: impl Into<String>, label: impl Into<String>) {
        self.btn_seq = self.btn_seq.wrapping_add(1);
        self.btn_states
            .insert(key.into(), (self.btn_seq, BtnFeedback::Busy(label.into())));
    }

    pub fn btn_flash(&mut self, key: impl Into<String>, label: impl Into<String>, error: bool) {
        let key_s = key.into();
        self.btn_seq = self.btn_seq.wrapping_add(1);
        let seq = self.btn_seq;
        let fb = if error {
            BtnFeedback::Error(label.into())
        } else {
            BtnFeedback::Success(label.into())
        };
        self.btn_states.insert(key_s.clone(), (seq, fb));
        if let Some(handle) = self.handle.clone() {
            let ms = if error { 2400 } else { 1800 };
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(ms));
                handle.update(move |s, _| {
                    if s.btn_states.get(&key_s).is_some_and(|(id, _)| *id == seq) {
                        s.btn_states.remove(&key_s);
                    }
                });
            });
        }
    }

    pub fn btn_clear(&mut self, key: &str) {
        self.btn_states.remove(key);
    }

    pub fn btn_state(&self, key: &str) -> Option<&BtnFeedback> {
        self.btn_states.get(key).map(|(_, fb)| fb)
    }

    pub fn is_btn_busy(&self, key: &str) -> bool {
        matches!(self.btn_state(key), Some(BtnFeedback::Busy(_)))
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
            self.diagram_base = None;
            self.diagram_json = None;
            self.diagram_pixels = None;
        }
    }

    pub fn select_job(&mut self, id: u64) {
        self.selected_job = Some(id);
        self.view = MainView::Records;
        self.reload_selected();
    }

    pub fn apply_diagram(&mut self, saved: Option<serde_json::Value>) {
        self.diagram_base = saved;
        let default_src = if !self.ai_clean_text.trim().is_empty() { "cleaned" } else { "raw" };
        if let Some(saved) = self.diagram_base.as_ref() {
            let (variants, strat, umode, src_mode) =
                crate::diagram_ui::hydrate_variants(saved, default_src);
            let clean = crate::diagram_ui::strip_variants(saved);
            self.diagram_variants = variants;
            self.diagram_strategy = strat;
            self.diagram_uncertainty_mode = umode;
            self.diagram_source = src_mode;
            self.diagram_initial = Some(clean.clone());
            self.diagram_json = Some(clean);
        } else {
            self.diagram_variants.clear();
            self.diagram_strategy = "auto".into();
            self.diagram_uncertainty_mode = "off".into();
            self.diagram_source = default_src.into();
            self.diagram_initial = None;
            self.diagram_json = None;
        }
        self.recompute_diagram_stale();
    }

    pub fn poll_documents(&mut self) -> bool {
        if self.last_document_poll.is_some_and(|t| t.elapsed().as_secs() < 2) {
            return false;
        }
        self.last_document_poll = Some(std::time::Instant::now());
        let mut changed = false;
        if self.view == MainView::Tasks {
            let stamps = self.jobs.iter().filter_map(|job| {
                let tr = self.backend.runner.transcript(job.id).ok()?;
                Some((job.id, tr.note_path().metadata().and_then(|m| m.modified()).ok()))
            }).collect();
            if self.note_stamps != stamps {
                self.note_stamps = stamps;
                self.refresh_tasks_and_insights();
                changed = true;
            }
        }
        let Some(id) = self.selected_job else { return changed };
        let Ok(tr) = self.backend.runner.transcript(id) else { return changed };
        let mut blocked = false;
        if let Ok(note) = tr.note() && note != self.note_json {
            if self.note_editing {
                blocked = true;
            } else {
                self.note_json = note;
                self.note_open_evidence = None;
                changed = true;
            }
        }
        self.diagram_conflict = false;
        if let Ok(diagram) = tr.diagram() && diagram != self.diagram_base {
            if self.diagram_editing_node.is_some() || self.diagram_drag_note.is_some() {
                self.diagram_conflict = true;
                blocked = true;
            } else {
                self.diagram_focus_node = None;
                self.apply_diagram(diagram);
                self.rebuild_diagram_pixels();
                changed = true;
            }
        }
        if blocked && !self.document_conflict {
            self.set_status("Có bản mới trên đĩa. Hãy sao chép nội dung đang sửa trước khi huỷ để tải lại.", true);
            changed = true;
        }
        if self.document_conflict && !blocked {
            self.set_status("Đã đồng bộ bản mới nhất.", false);
            changed = true;
        }
        self.document_conflict = blocked;
        changed
    }

    pub fn persist_note(&mut self, id: u64, value: serde_json::Value) -> bool {
        if self.selected_job != Some(id) { return false; }
        let html = crate::backend::note_value_to_email_html(&value);
        match self.backend.runner.transcript(id).and_then(|tr|
            tr.save_note_checked(&value, &html, self.note_json.as_ref())) {
            Ok(_) => {
                self.note_json = Some(value);
                self.refresh_tasks_and_insights();
                true
            }
            Err(e) => {
                self.set_status(format!("Lưu biên bản lỗi: {e}"), true);
                false
            }
        }
    }

    pub fn persist_diagram(&mut self, id: u64, payload: serde_json::Value) -> bool {
        if self.selected_job != Some(id) { return false; }
        match self.backend.runner.transcript(id).and_then(|tr|
            tr.save_diagram_checked(&payload, self.diagram_base.as_ref())) {
            Ok(_) => {
                self.diagram_base = Some(payload);
                true
            }
            Err(e) => {
                self.set_status(format!("Lưu sơ đồ lỗi: {e}"), true);
                false
            }
        }
    }

    pub fn reload_selected(&mut self) {
        let Some(id) = self.selected_job else {
            return;
        };
        self.document_conflict = false;
        self.diagram_conflict = false;
        self.context = self.backend.workspace.context_store().load(id);
        self.context_notes_edit = TextEdit::new(self.context.notes.clone());

        self.note_editing = false;
        self.note_open_evidence = None;
        self.tr_editing_line = None;
        self.ai_clean_editing_idx = None;
        self.diagram_editing_node = None;
        self.diagram_focus_node = None;
        self.diagram_drag_note = None;
        self.diagram_strategy_open = false;
        self.diagram_uncertainty_open = false;
        self.diagram_fullscreen = false;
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
                self.apply_diagram(tr.diagram().ok().flatten());
            }
            Err(_) => {
                self.transcript_text.clear();
                self.transcript_lines.clear();
                self.ai_clean_text.clear();
                self.ai_clean_meta = None;
                self.note_json = None;
                self.diagram_base = None;
                self.diagram_json = None;
                self.diagram_initial = None;
                self.diagram_variants.clear();
                self.diagram_stale = false;
            }
        }
        if self.record_tab == RecordTab::Diagram {
            self.rebuild_diagram_pixels();
        } else {
            self.diagram_pixels = None;
            self.diagram_hitboxes.clear();
        }
    }

    pub fn recompute_diagram_stale(&mut self) {
        self.diagram_stale = false;
        let Some(ref d) = self.diagram_json else {
            return;
        };
        let Some(saved_hash) = d.get("transcriptHash").and_then(|v| v.as_str()) else {
            return;
        };
        let active_text = if self.diagram_source == "cleaned" && !self.ai_clean_text.trim().is_empty() {
            &self.ai_clean_text
        } else {
            &self.transcript_text
        };
        let current_hash = asr_core::diagram::transcript_fingerprint(active_text);
        self.diagram_stale = current_hash != saved_hash;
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
            r if (r - 2.0).abs() < 0.05 => 2.5,
            r if (r - 2.5).abs() < 0.05 => 3.0,
            _ => 1.0,
        };
        if let Some(ref player) = self.audio_player {
            player.set_rate(self.audio_rate);
        }
    }

    pub fn add_bookmark(&mut self, job_id: u64, timestamp: String, seconds: f64, note: String, excerpt: String) {
        let list = self.bookmarks.entry(job_id).or_default();
        if !list.iter().any(|b| b.timestamp == timestamp && b.excerpt == excerpt) {
            list.push(Bookmark { timestamp, seconds, note, excerpt });
            crate::features::save_bookmarks(&self.backend.data_dir, &self.bookmarks);
        }
    }

    pub fn remove_bookmark(&mut self, job_id: u64, idx: usize) {
        if let Some(list) = self.bookmarks.get_mut(&job_id)
            && idx < list.len()
        {
            list.remove(idx);
            crate::features::save_bookmarks(&self.backend.data_dir, &self.bookmarks);
            self.set_status("Đã xoá dấu trang.", false);
        }
    }

    pub fn run_fts_search(&mut self) {
        let q = self.fts_query_edit.text.clone();
        self.fts_hits = crate::features::search_all_jobs(&self.backend, &self.jobs, &self.bookmarks, &q);
    }

    pub fn refresh_tasks_and_insights(&mut self) {
        let (tasks, insights) =
            crate::features::collect_tasks_and_insights(&self.backend, &self.jobs, &self.bookmarks);
        self.project_tasks = tasks;
        self.activity_insights = insights;
    }

    pub fn toggle_project_task(&mut self, job_id: u64, action_idx: usize) {
        if let Ok(tr) = self.backend.runner.transcript(job_id)
            && let Ok(Some(mut val)) = tr.note()
            && let Some(arr) = val.get_mut("actions").and_then(|v| v.as_array_mut())
            && let Some(item) = arr.get_mut(action_idx).and_then(|v| v.as_object_mut())
        {
            let displayed = self.project_tasks.iter().find(|t| t.job_id == job_id && t.action_idx == action_idx);
            let cur = item.get("done").and_then(|v| v.as_bool()).unwrap_or(false);
            if !displayed.is_some_and(|t| t.done == cur && item.get("task").and_then(|t| t.as_str()) == Some(t.task.as_str())) {
                self.refresh_tasks_and_insights();
                self.set_status("Danh sách đã thay đổi. Hãy chọn lại công việc.", true);
                return;
            }
            if self.selected_job == Some(job_id) && self.note_editing {
                self.set_status("Hãy lưu biên bản đang sửa trước.", true);
                return;
            }
            let expected = val.clone();
            val["actions"][action_idx]["done"] = serde_json::json!(!cur);
            let html = crate::backend::note_value_to_email_html(&val);
            if let Err(e) = tr.save_note_checked(&val, &html, Some(&expected)) {
                self.set_status(e, true);
                return;
            }
            if self.selected_job == Some(job_id) {
                self.note_json = Some(val);
            }
            self.refresh_tasks_and_insights();
        }
    }

    pub fn rebuild_diagram_pixels(&mut self) {
        self.diagram_pixels = None;
        self.diagram_hitboxes.clear();
        let Some(ref val) = self.diagram_json else {
            return;
        };
        let focus = self
            .diagram_editing_node
            .as_ref()
            .map(|(id, _)| id.as_str())
            .or(self.diagram_focus_node.as_deref());
        let base_dim = if self.diagram_fullscreen { 2200.0 } else { 1500.0 };
        let max_dim = (base_dim * self.diagram_zoom.max(1.0)).clamp(1500.0, 3600.0) as u32;
        let use_dark = self.diagram_dark || self.dark_mode;
        if let Some(r) = crate::diagram_ui::rasterize_diagram_with_hitboxes(val, use_dark, focus, max_dim) {
            self.diagram_pixels = Some(Pixels::from_rgba(r.width, r.height, r.rgba));
            self.diagram_svg_size = r.svg_size;
            self.diagram_hitboxes = r.hitboxes;
        }
    }

    pub fn save_diagram_node_note(&mut self, node_id: &str, text: &str, position: Option<(f64, f64)>) {
        let Some(id) = self.selected_job else { return };
        let Some(mut diag) = self.diagram_json.clone() else { return };
        crate::diagram_ui::upsert_attached_node_note(&mut diag, node_id, text, position);
        let key = crate::diagram_ui::variant_cache_key(
            &self.diagram_strategy,
            &self.diagram_uncertainty_mode,
            &self.diagram_source,
        );
        let mut variants = self.diagram_variants.clone();
        variants.insert(key, diag.clone());
        let payload = crate::diagram_ui::build_persist_payload(
            &diag,
            &variants,
            &self.diagram_strategy,
            &self.diagram_uncertainty_mode,
            &self.diagram_source,
        );
        if self.persist_diagram(id, payload) {
            self.diagram_variants = variants;
            self.diagram_json = Some(diag);
            self.diagram_editing_node = None;
            self.diagram_note_pos = None;
            self.diagram_focus_node = None;
            self.rebuild_diagram_pixels();
            self.set_status(if text.trim().is_empty() { "Đã xoá ghi chú nút." } else { "Đã lưu ghi chú nút trên sơ đồ." }, false);
        }
    }

    pub fn discard_diagram_draft(&mut self) {
        self.diagram_editing_node = None;
        self.diagram_note_pos = None;
        self.diagram_focus_node = None;
        self.diagram_drag_note = None;
        self.last_document_poll = None;
        self.poll_documents();
    }

    pub fn finish_diagram_note_edit(&mut self) {
        let Some((node_id, _)) = self.diagram_editing_node.clone() else { return };
        let text = self.diagram_note_edit.text.clone();
        self.save_diagram_node_note(&node_id, &text, None);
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
        let actions: Vec<TextEdit> = val
            .get("actions")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| a.get("task").and_then(|v| v.as_str()))
                    .map(|s| TextEdit::new(s.to_owned()))
                    .collect()
            })
            .unwrap_or_default();
        let pending: Vec<(TextEdit, TextEdit)> = val
            .get("pending")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .map(|p| {
                        let t = p
                            .get("row")
                            .and_then(|r| r.get("title"))
                            .and_then(|v| v.as_str())
                            .or_else(|| p.get("title").and_then(|v| v.as_str()))
                            .unwrap_or("");
                        let r = p.get("reason").and_then(|v| v.as_str()).unwrap_or("");
                        (TextEdit::new(t.to_owned()), TextEdit::new(r.to_owned()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        self.note_summary_edit = TextEdit::new(summary);
        self.note_discussion_edit = TextEdit::new(discussion);
        self.note_rows_edit = rows;
        self.note_actions_edit = actions;
        self.note_pending_edit = pending;
        self.edit_base = val.clone();
        self.edit_items = val.clone();
        self.note_editing = true;
    }

    pub fn save_note_edit(&mut self) {
        let Some(id) = self.selected_job else {
            return;
        };
        if self.note_json.as_ref() != Some(&self.edit_base) {
            self.set_status("Biên bản đã đổi. Hãy sao chép bản nháp trước khi tải lại.", true);
            return;
        }
        let mut val = self.edit_base.clone();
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
            let mut rows = Vec::new();
            for (i,(title, agreed, note)) in self.note_rows_edit.iter().enumerate() {
                if [title, agreed, note].iter().all(|e| e.text.trim().is_empty()) { continue; }
                let mut row = self.edit_items["rows"][i].clone();
                row["title"] = serde_json::json!(title.text.trim());
                row["agreed"] = serde_json::json!(agreed.text.trim());
                row["note"] = serde_json::json!(note.text.trim());
                rows.push(row);
            }
            obj.insert("rows".into(), serde_json::Value::Array(rows));
            let mut actions = Vec::new();
            for (i, edit) in self.note_actions_edit.iter().enumerate() {
                if edit.text.trim().is_empty() { continue; }
                let mut action = self.edit_items["actions"][i].clone();
                if action.is_null() { action = serde_json::json!({"done":false}); }
                action["task"] = serde_json::json!(edit.text.trim());
                actions.push(action);
            }
            obj.insert("actions".into(), serde_json::Value::Array(actions));
            let mut pending = Vec::new();
            for (i,(title, reason)) in self.note_pending_edit.iter().enumerate() {
                if title.text.trim().is_empty() && reason.text.trim().is_empty() { continue; }
                let mut item = self.edit_items["pending"][i].clone();
                if item.is_null() { item = serde_json::json!({"row":{"agreed":"","note":""}}); }
                item["row"]["title"] = serde_json::json!(title.text.trim());
                item["reason"] = serde_json::json!(reason.text.trim());
                pending.push(item);
            }
            obj.insert("pending".into(), serde_json::Value::Array(pending));
        }
        if self.persist_note(id, val) {
            self.note_editing = false;
            self.note_open_evidence = None;
            self.set_status("Đã lưu thay đổi biên bản.", false);
            self.btn_flash("note-edit-toggle", "✓ Đã lưu", false);
        }
    }

    pub fn refresh_settings(&mut self) {
        self.ai_settings = self.backend.workspace.ai_settings();
        self.key_hints = self.backend.workspace.key_hints().unwrap_or_default();
        self.glossary = self.backend.workspace.glossary();
        self.summary_profiles = self.backend.workspace.summary_profiles();
        self.diagram_examples = self.backend.workspace.diagram_examples();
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

fn load_diagram_view(data_dir: &std::path::Path) -> (f32, bool) {
    let path = data_dir.join("diagram-view.json");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return (1.0, false);
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return (1.0, false);
    };
    let zoom = val
        .get("zoom")
        .and_then(|v| v.as_f64())
        .map(|z| (z as f32).clamp(0.6, 2.5))
        .unwrap_or(1.0);
    let dark = val.get("dark").and_then(|v| v.as_bool()).unwrap_or(false);
    (zoom, dark)
}

fn save_diagram_view(data_dir: &std::path::Path, zoom: f32, dark: bool) {
    let path = data_dir.join("diagram-view.json");
    let val = serde_json::json!({ "zoom": zoom, "dark": dark });
    if let Ok(json) = serde_json::to_string_pretty(&val) {
        let _ = std::fs::write(path, json);
    }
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

#[cfg(test)]
mod sync_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn external_updates_preserve_edits_and_action_metadata() {
        let root = tempfile::tempdir().unwrap();
        let backend = Backend::start_at(root.path().join("data"), root.path().join("out"), |_| {}).unwrap();
        let source = root.path().join("demo.txt");
        std::fs::write(&source, "Test").unwrap();
        let id = backend.runner.import_text_in_group(source, None, None).unwrap();
        let tr = backend.runner.transcript(id).unwrap();
        let mut state = State::new(backend);
        state.select_job(id);
        let mut note = json!({"actions":[{"task":"A","owner":"Lan","deadline":"20/12","done":true}]});
        tr.save_note(&note, "A").unwrap();
        tr.save_diagram(&json!({"title":"Test"})).unwrap();
        assert!(state.poll_documents());
        assert_eq!(state.diagram_base.as_ref().unwrap()["title"], "Test");
        state.diagram_editing_node = Some(("id".into(), "Label".into()));
        state.diagram_note_edit.text = "Draft".into();
        tr.save_diagram(&json!({"title":"New"})).unwrap();
        state.last_document_poll = None;
        assert!(state.poll_documents());
        state.finish_diagram_note_edit();
        assert!(state.diagram_editing_node.is_some());
        assert_eq!(state.diagram_note_edit.text, "Draft");
        state.discard_diagram_draft();
        assert_eq!(state.diagram_base.as_ref().unwrap()["title"], "New");
        state.begin_note_edit();
        state.note_actions_edit[0].text = "B".into();
        note["actions"][0]["task"] = json!("C");
        tr.save_note(&note, "C").unwrap();
        state.last_document_poll = None;
        assert!(state.poll_documents());
        assert!(state.document_conflict);
        state.save_note_edit();
        assert!(state.note_editing);
        assert_eq!(state.note_actions_edit[0].text, "B");
        assert_eq!(tr.note().unwrap(), Some(note));
        state.note_editing = false;
        state.last_document_poll = None;
        assert!(state.poll_documents());
        state.begin_note_edit();
        state.note_actions_edit[0].text = "D".into();
        state.save_note_edit();
        assert!(!state.note_editing);
        let saved = tr.note().unwrap().unwrap();
        assert_eq!(saved["actions"][0], json!({"task":"D","owner":"Lan","deadline":"20/12","done":true}));
    }
}
