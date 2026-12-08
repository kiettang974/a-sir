//! Full application state for A-Sir on Rune.

use std::collections::BTreeMap;

use asr_core::ai::{AiSettings, Provider};
use asr_core::context::MeetingContext;
use asr_core::glossary::Term;
use asr_core::voice_memos::Recording;
use asr_core::workspace::StorageStats;
use asr_core::{Job, RecordingType};
use rune::{AppHandle, TextEdit};

use crate::backend::{Backend, McpStatusView};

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
    pub search_edit: TextEdit,
    pub selected_job: Option<u64>,
    pub merge_selection: Vec<u64>,
    pub merge_mode: bool,
    pub rename_open: bool,
    pub rename_edit: TextEdit,
    pub new_group_open: bool,
    pub new_group_edit: TextEdit,

    // Loaded data for selected job
    pub transcript_text: String,
    pub ai_clean_text: String,
    pub note_json: Option<serde_json::Value>,
    pub diagram_json: Option<serde_json::Value>,
    pub context: MeetingContext,
    pub context_notes_edit: TextEdit,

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

    // Goodnotes PDF panel & feedback
    pub goodnotes: GoodnotesForm,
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
            search_edit: TextEdit::new(""),
            selected_job: None,
            merge_selection: Vec::new(),
            merge_mode: false,
            rename_open: false,
            rename_edit: TextEdit::new(""),
            new_group_open: false,
            new_group_edit: TextEdit::new(""),
            transcript_text: String::new(),
            ai_clean_text: String::new(),
            note_json: None,
            diagram_json: None,
            context: MeetingContext::default(),
            context_notes_edit: TextEdit::new(""),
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
            working_msg: None,
            status_msg: None,
            status_error: false,
        };
        if let Some(id) = first_done {
            s.select_job(id);
        }
        s
    }

    pub fn set_status(&mut self, msg: impl Into<String>, error: bool) {
        self.status_msg = Some(msg.into());
        self.status_error = error;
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

        match self.backend.runner.transcript(id) {
            Ok(tr) => {
                self.transcript_text = tr.text().unwrap_or_default();
                self.ai_clean_text = tr.read_ai_cleaned().ok().flatten().unwrap_or_default();
                self.note_json = tr.note().ok().flatten();
                self.diagram_json = tr.diagram().ok().flatten();
            }
            Err(_) => {
                self.transcript_text.clear();
                self.ai_clean_text.clear();
                self.note_json = None;
                self.diagram_json = None;
            }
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
