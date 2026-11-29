#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use asr_core::ai::{AiSettings, Provider};
use asr_core::clean::AiCleanProposal;
use asr_core::deliverable::{MeetingRow, TemplateFormat};
use asr_core::glossary::Term;
use asr_core::models::{CustomModel, DiscoveredModel, ModelStore};
use asr_core::summary::Draft;
use asr_core::transcriber::{self, ResourceProfile};
use asr_core::workspace::{UpdateInfo, Workspace};
use asr_core::{Job, JobRunner, JobState, Paths, Queue};
use eframe::egui;
use rodio::{Decoder, DeviceSinkBuilder, Player, Source};

struct AudioPlayback {
    path: PathBuf,
    device: rodio::MixerDeviceSink,
    player: Player,
    duration: Duration,
}

impl AudioPlayback {
    fn open(path: &std::path::Path, start_s: f64) -> Result<Self, String> {
        let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
        let mut decoder = Decoder::try_from(file).map_err(|error| error.to_string())?;
        let duration = decoder.total_duration().unwrap_or_default();
        if start_s > 0.0 {
            decoder
                .try_seek(Duration::from_secs_f64(start_s))
                .map_err(|error| error.to_string())?;
        }
        let mut device =
            DeviceSinkBuilder::open_default_sink().map_err(|error| error.to_string())?;
        device.log_on_drop(false);
        let player = Player::connect_new(device.mixer());
        player.append(decoder);
        player.play();
        Ok(Self {
            path: path.to_owned(),
            device,
            player,
            duration,
        })
    }

    fn seek(&self, seconds: f64) -> Result<(), String> {
        self.player
            .try_seek(Duration::from_secs_f64(seconds.max(0.0)))
            .map_err(|error| error.to_string())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Queue,
    Transcript,
    Models,
    Meeting,
    Settings,
    VoiceMemos,
}

enum TaskMessage {
    Text(String),
    Draft(Draft),
    Diagram(Box<asr_core::diagram::ProcessDiagram>),
    Clean(AiCleanProposal),
    DiscoveredModels(Vec<DiscoveredModel>),
    ProviderModels(Vec<String>),
    Update(UpdateInfo),
}

#[derive(Default)]
struct KeepAwake(Mutex<Option<Child>>);

impl KeepAwake {
    fn update(&self, busy: bool) {
        #[cfg(target_os = "macos")]
        {
            let mut child = self.0.lock().unwrap_or_else(|e| e.into_inner());
            match (busy, child.is_some()) {
                (true, false) => {
                    *child = Command::new("caffeinate")
                        .args(["-i", "-w", &std::process::id().to_string()])
                        .spawn()
                        .ok();
                }
                (false, true) => {
                    if let Some(mut process) = child.take() {
                        let _ = process.kill();
                        let _ = process.wait();
                    }
                }
                _ => {}
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = (&self.0, busy);
    }
}

struct DesktopApp {
    runner: JobRunner,
    workspace: Workspace,
    models: ModelStore,
    output_dir: PathBuf,
    page: Page,
    selected_job: Option<u64>,
    transcript: String,
    transcript_dirty: bool,
    ai_settings: AiSettings,
    selected_provider: Provider,
    api_key: String,
    message: String,
    new_group: String,
    task_tx: mpsc::Sender<TaskMessage>,
    task_rx: mpsc::Receiver<TaskMessage>,
    glossary: Vec<Term>,
    #[cfg(target_os = "macos")]
    memo_selection: Vec<PathBuf>,
    draft: Option<Draft>,
    meeting_title: String,
    meeting_context_notes: String,
    saved_diagram: Option<asr_core::diagram::ProcessDiagram>,
    context_job_id: Option<u64>,
    clean_proposal: Option<AiCleanProposal>,
    audio: Option<AudioPlayback>,
    seek_seconds: f64,
    model_search: String,
    discovered_models: Vec<DiscoveredModel>,
    provider_models: Vec<String>,
    update_info: Option<UpdateInfo>,
}

impl DesktopApp {
    fn new() -> Result<Self, String> {
        let data_dir = app_data_dir()?;
        let output_dir = documents_dir().join("ASR Studio");
        let models_dir = app_data_root()?.join("asr-studio").join("models");
        std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&output_dir).map_err(|e| e.to_string())?;

        let workspace = Workspace::at(&data_dir);
        let models = ModelStore::new(models_dir);
        let keep_awake = Arc::new(KeepAwake::default());
        let awake = keep_awake.clone();
        let load_models = models.clone();
        let load_workspace = workspace.clone();
        let runner = JobRunner::start(
            Paths {
                data: data_dir,
                output: output_dir.clone(),
            },
            workspace.asr_model(),
            move |model_id| {
                let prompt = transcriber::glossary_prompt(&load_workspace.glossary());
                load_models.load(model_id, load_workspace.resource_profile(), prompt)
            },
            move |queue: &Queue| awake.update(queue.busy),
        )
        .map_err(|e| e.to_string())?;

        let ai_settings = workspace.ai_settings();
        let glossary = workspace.glossary();
        let (task_tx, task_rx) = mpsc::channel();
        let first_run = !models.are_ready();
        Ok(Self {
            runner,
            workspace,
            models,
            output_dir,
            page: if first_run { Page::Models } else { Page::Queue },
            selected_job: None,
            transcript: String::new(),
            transcript_dirty: false,
            ai_settings,
            selected_provider: Provider::Claude,
            api_key: String::new(),
            message: if first_run {
                "Chọn Tải model để cài model chép lời trên máy này.".into()
            } else {
                "Chép lời được xử lý trên máy này.".into()
            },
            new_group: String::new(),
            task_tx,
            task_rx,
            glossary,
            #[cfg(target_os = "macos")]
            memo_selection: Vec::new(),
            draft: None,
            meeting_title: String::new(),
            meeting_context_notes: String::new(),
            saved_diagram: None,
            context_job_id: None,
            clean_proposal: None,
            audio: None,
            seek_seconds: 0.0,
            model_search: String::new(),
            discovered_models: Vec::new(),
            provider_models: Vec::new(),
            update_info: None,
        })
    }

    fn add_files(&mut self, paths: impl IntoIterator<Item = PathBuf>, group: Option<String>) {
        let mut added = 0;
        let mut errors = Vec::new();
        for path in paths {
            match self
                .runner
                .enqueue_in_group(path.clone(), None, group.clone())
            {
                Ok(_) => added += 1,
                Err(error) => errors.push(format!("{}: {error}", path.display())),
            }
        }
        self.message = if errors.is_empty() {
            format!("Đã thêm {added} tệp vào hàng đợi.")
        } else {
            errors.join("\n")
        };
    }

    fn open_job(&mut self, job: &Job) {
        self.selected_job = Some(job.id);
        self.page = Page::Transcript;
        self.transcript = self
            .runner
            .transcript(job.id)
            .and_then(|transcript| transcript.text())
            .unwrap_or_default();
        self.transcript_dirty = false;
    }

    fn save_transcript(&mut self) {
        let Some(id) = self.selected_job else { return };
        let Ok(transcript) = self.runner.transcript(id) else {
            return;
        };
        if let Err(error) = transcript.replace_text(&self.transcript) {
            self.message = error;
            return;
        }
        self.transcript_dirty = false;
        self.message = "Đã lưu bản chép lời.".into();
    }

    fn render_queue(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Hàng đợi");
            if ui.button("Thêm tệp âm thanh").clicked()
                && let Some(files) = rfd::FileDialog::new()
                    .add_filter("Âm thanh", &asr_core::audio::EXTENSIONS)
                    .pick_files()
            {
                self.add_files(files, None);
            }
            if ui
                .button(if self.runner.is_paused() {
                    "Tiếp tục"
                } else {
                    "Tạm dừng"
                })
                .clicked()
            {
                self.runner.set_paused(!self.runner.is_paused());
            }
        });
        ui.horizontal(|ui| {
            ui.label("Thư mục kết quả");
            ui.monospace(self.output_dir.display().to_string());
            if ui.button("Mở").clicked() {
                open_path(&self.output_dir);
            }
            if ui.button("Xóa việc đã xong / đã hủy").clicked() {
                let removed = self.runner.clear_removable();
                self.message = format!("Đã xóa {} việc khỏi hàng đợi.", removed.len());
            }
        });
        ui.separator();

        let groups = self.runner.groups();
        ui.horizontal_wrapped(|ui| {
            for group in &groups {
                ui.label(format!("▰ {group}"));
            }
            ui.add(egui::TextEdit::singleline(&mut self.new_group).hint_text("Tên nhóm mới"));
            if ui.button("Tạo nhóm").clicked() {
                match self.runner.create_group(&self.new_group) {
                    Ok(name) => {
                        self.message = format!("Đã tạo nhóm {name}.");
                        self.new_group.clear();
                    }
                    Err(error) => self.message = error,
                }
            }
        });

        let jobs = self.runner.jobs();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for job in &jobs {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.strong(job.title.as_deref().unwrap_or_else(|| {
                                job.source
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("Tệp âm thanh")
                            }));
                            ui.small(format!(
                                "{} · {}",
                                job.source.display(),
                                job.group.as_deref().unwrap_or("Chưa phân nhóm")
                            ));
                            egui::ComboBox::from_id_salt(("job_group", job.id))
                                .selected_text(job.group.as_deref().unwrap_or("Chưa phân nhóm"))
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_label(job.group.is_none(), "Chưa phân nhóm")
                                        .clicked()
                                    {
                                        let _ = self.runner.set_job_group(job.id, None);
                                    }
                                    for group in &groups {
                                        if ui
                                            .selectable_label(
                                                job.group.as_deref() == Some(group),
                                                group,
                                            )
                                            .clicked()
                                        {
                                            let _ = self
                                                .runner
                                                .set_job_group(job.id, Some(group.clone()));
                                        }
                                    }
                                });
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            match &job.state {
                                JobState::Queued => {
                                    ui.label("Đang chờ");
                                }
                                JobState::Running { percent, .. } => {
                                    ui.add(
                                        egui::ProgressBar::new(*percent as f32 / 100.0)
                                            .text(format!("{percent}%")),
                                    );
                                }
                                JobState::Done { .. } => {
                                    if ui.button("Mở bản chép").clicked() {
                                        self.open_job(job);
                                    }
                                    if ui.button("Chạy lại").clicked() {
                                        match self.runner.rerun(job.id) {
                                            Ok(id) => {
                                                self.message =
                                                    format!("Đã thêm lần chạy mới, việc số {id}.")
                                            }
                                            Err(error) => self.message = error.to_string(),
                                        }
                                    }
                                }
                                JobState::Failed { message } => {
                                    ui.colored_label(egui::Color32::LIGHT_RED, message);
                                }
                                JobState::Cancelled => {
                                    ui.label("Đã hủy");
                                }
                            }
                            if job.state.is_active() && ui.button("Hủy").clicked() {
                                self.runner.cancel(job.id);
                            }
                            if matches!(job.state, JobState::Failed { .. } | JobState::Cancelled)
                                && ui.button("Thử lại").clicked()
                            {
                                self.runner.retry(job.id);
                            }
                            if !matches!(job.state, JobState::Running { .. })
                                && ui.button("Xóa").clicked()
                            {
                                self.runner.remove(job.id);
                            }
                        });
                    });
                });
            }
            if jobs.is_empty() {
                ui.add_space(24.0);
                ui.centered_and_justified(|ui| ui.label("Thêm tệp ghi âm để bắt đầu chép lời."));
            }
        });
    }

    fn render_transcript(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Bản chép lời");
            if let Some(job) = self
                .selected_job
                .and_then(|id| self.runner.jobs().into_iter().find(|job| job.id == id))
            {
                let active = self.audio.as_ref().filter(|audio| audio.path == job.source);
                if ui
                    .button(if active.is_some_and(|audio| !audio.player.is_paused()) {
                        "Tạm dừng"
                    } else {
                        "Phát ghi âm"
                    })
                    .clicked()
                {
                    if let Some(audio) =
                        self.audio.as_ref().filter(|audio| audio.path == job.source)
                    {
                        if audio.player.is_paused() {
                            audio.player.play();
                        } else {
                            audio.player.pause();
                        }
                    } else {
                        match AudioPlayback::open(&job.source, self.seek_seconds) {
                            Ok(audio) => self.audio = Some(audio),
                            Err(error) => self.message = format!("Không phát được ghi âm: {error}"),
                        }
                    }
                }
                if let Some(audio) = self.audio.as_ref().filter(|audio| audio.path == job.source) {
                    self.seek_seconds = audio.player.get_pos().as_secs_f64();
                    let max = audio.duration.as_secs_f64().max(1.0);
                    let response = ui.add(
                        egui::Slider::new(&mut self.seek_seconds, 0.0..=max).show_value(false),
                    );
                    ui.label(format!(
                        "{:02}:{:02} / {:02}:{:02}",
                        (self.seek_seconds as u64) / 60,
                        self.seek_seconds as u64 % 60,
                        max as u64 / 60,
                        max as u64 % 60
                    ));
                    if response.drag_stopped()
                        && let Err(error) = audio.seek(self.seek_seconds)
                    {
                        self.message = format!("Không tua được ghi âm: {error}");
                    }
                    let _ = &audio.device;
                }
            }
            if ui.button("Mở tệp kết quả").clicked()
                && let Some(file) = rfd::FileDialog::new()
                    .add_filter("Văn bản", &["txt"])
                    .pick_file()
            {
                self.transcript = std::fs::read_to_string(file).unwrap_or_default();
                self.transcript_dirty = false;
            }
            if ui.button("Lưu").clicked() {
                self.save_transcript();
            }
            if ui.button("Tạo bản làm sạch").clicked()
                && let Some(id) = self.selected_job
            {
                match self
                    .runner
                    .transcript(id)
                    .and_then(|t| t.write_cleaned_with_glossary(&self.workspace.glossary()))
                {
                    Ok(path) => self.message = format!("Đã lưu {}", path.display()),
                    Err(error) => self.message = error,
                }
            }
            if ui.button("Đề xuất làm sạch bằng AI").clicked()
                && let Some(id) = self.selected_job
            {
                match self
                    .runner
                    .transcript(id)
                    .and_then(|transcript| transcript.text())
                {
                    Ok(text) => {
                        let workspace = self.workspace.clone();
                        let provider = self.ai_settings.default_provider;
                        let tx = self.task_tx.clone();
                        let ctx = ui.ctx().clone();
                        let store = workspace.context_store();
                        self.message = "Đang chuẩn bị bản so sánh AI…".into();
                        std::thread::spawn(move || {
                            let result = store
                                .load_ai_attachments(id)
                                .and_then(|(notes, attachments)| {
                                    workspace
                                        .propose_ai_clean(provider, &text, &notes, &attachments)
                                        .map(TaskMessage::Clean)
                                        .map_err(|error| error.to_string())
                                })
                                .unwrap_or_else(TaskMessage::Text);
                            let _ = tx.send(result);
                            ctx.request_repaint();
                        });
                    }
                    Err(error) => self.message = error,
                }
            }
        });
        ui.separator();
        if let Some(job) = self
            .selected_job
            .and_then(|id| self.runner.jobs().into_iter().find(|job| job.id == id))
        {
            egui::CollapsingHeader::new("Mốc phát trong bản chép").show(ui, |ui| {
                for line in asr_core::transcript::lines(&self.transcript) {
                    if line.start.is_empty() {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        if ui.small_button(&line.start).clicked() {
                            let seconds = timestamp_seconds(&line.start);
                            if self
                                .audio
                                .as_ref()
                                .is_some_and(|audio| audio.path == job.source)
                            {
                                if let Some(audio) = &self.audio
                                    && let Err(error) = audio.seek(seconds)
                                {
                                    self.message = error;
                                }
                            } else {
                                match AudioPlayback::open(&job.source, seconds) {
                                    Ok(audio) => self.audio = Some(audio),
                                    Err(error) => {
                                        self.message = format!("Không phát được ghi âm: {error}")
                                    }
                                }
                            }
                        }
                        ui.label(line.text);
                    });
                }
            });
        }
        ui.add(
            egui::TextEdit::multiline(&mut self.transcript)
                .desired_rows(24)
                .desired_width(f32::INFINITY)
                .lock_focus(true),
        )
        .changed()
        .then(|| self.transcript_dirty = true);
        if let Some(proposal) = &self.clean_proposal {
            ui.separator();
            ui.heading(format!("{} thay đổi được đề xuất", proposal.edits.len()));
            egui::ScrollArea::vertical()
                .max_height(220.0)
                .show(ui, |ui| {
                    for edit in &proposal.edits {
                        ui.group(|ui| {
                            ui.label(format!("Dòng {} · {}", edit.line, edit.reason));
                            ui.colored_label(egui::Color32::LIGHT_RED, &edit.original);
                            ui.colored_label(egui::Color32::LIGHT_GREEN, &edit.suggested);
                        });
                    }
                });
            if ui.button("Áp dụng bản làm sạch AI").clicked()
                && let Some(id) = self.selected_job
            {
                match self.runner.transcript(id).and_then(|transcript| {
                    transcript.write_ai_cleaned(&proposal.cleaned_text)?;
                    transcript
                        .save_ai_clean_meta(&serde_json::to_value(proposal).unwrap_or_default())
                }) {
                    Ok(()) => {
                        self.message = "Đã lưu bản AI làm sạch riêng; bản gốc vẫn được giữ.".into()
                    }
                    Err(error) => self.message = error,
                }
            }
        }
    }

    fn render_models(&mut self, ui: &mut egui::Ui) {
        ui.heading("Model chép lời");
        ui.label("Model chạy cục bộ; việc tải model cần kết nối Internet.");
        ui.separator();
        let selected = self.workspace.asr_model();
        for model in self.models.list() {
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.strong(&model.name);
                        ui.small(format!(
                            "{} · {:.1} GB",
                            model.engine,
                            model.bytes as f64 / 1_000_000_000.0
                        ));
                        ui.label(&model.description);
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if model.ready {
                            if selected == model.id {
                                ui.label("Đang dùng");
                            } else if ui.button("Chọn").clicked() {
                                match self.workspace.set_asr_model(&model.id) {
                                    Ok(()) => {
                                        self.runner.set_default_model(model.id.clone());
                                        self.message = "Đã đổi model cho tác vụ mới.".into();
                                    }
                                    Err(error) => self.message = error,
                                }
                            }
                            if ui.button("Xóa model").clicked() {
                                match self.models.delete(&model.id, &selected) {
                                    Ok(()) => self.message = "Đã xóa model.".into(),
                                    Err(error) => self.message = error,
                                }
                            }
                        } else if ui.button("Tải model").clicked() {
                            let models = self.models.clone();
                            let id = model.id.clone();
                            let tx = self.task_tx.clone();
                            let ctx = ui.ctx().clone();
                            self.message = format!("Đang tải {}…", model.name);
                            std::thread::spawn(move || {
                                let result = models.download(&id, &|_| ctx.request_repaint());
                                let _ = tx.send(TaskMessage::Text(
                                    result
                                        .map(|()| format!("Đã tải xong model {id}."))
                                        .unwrap_or_else(|error| {
                                            format!("Tải model thất bại: {error}")
                                        }),
                                ));
                                ctx.request_repaint();
                            });
                        }
                    });
                });
            });
        }
        ui.separator();
        ui.heading("Thêm model Whisper từ Hugging Face");
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.model_search)
                    .hint_text("Tên model hoặc kho Hugging Face"),
            );
            if ui.button("Tìm model").clicked() {
                let models = self.models.clone();
                let query = self.model_search.clone();
                let tx = self.task_tx.clone();
                let ctx = ui.ctx().clone();
                self.message = "Đang tìm model Whisper GGML…".into();
                std::thread::spawn(move || {
                    let result = models.discover_hf(&query).unwrap_or_default();
                    let _ = tx.send(TaskMessage::DiscoveredModels(result));
                    ctx.request_repaint();
                });
            }
        });
        for model in &self.discovered_models {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{} · {} · {:.1} GB",
                    model.name,
                    model.repo,
                    model.bytes as f64 / 1_000_000_000.0
                ));
                if model.already_added {
                    ui.weak("Đã thêm");
                } else if ui.button("Thêm").clicked() {
                    let custom = CustomModel {
                        id: model.id.clone(),
                        name: model.name.clone(),
                        description: format!("Whisper GGML từ {}", model.repo),
                        repo: model.repo.clone(),
                        file: model.file.clone(),
                        url: model.url.clone(),
                        sha256: model.sha256.clone(),
                        bytes: model.bytes,
                    };
                    match self.models.add_custom_model(custom) {
                        Ok(()) => self.message = format!("Đã thêm model {}.", model.name),
                        Err(error) => self.message = error,
                    }
                }
            });
        }
    }

    fn render_meeting(&mut self, ui: &mut egui::Ui) {
        ui.heading("Biên bản và AI");
        let selected_job = self
            .selected_job
            .and_then(|id| self.runner.jobs().into_iter().find(|j| j.id == id));
        let Some(job) = selected_job else {
            ui.label("Mở một bản chép lời đã hoàn tất để tạo biên bản.");
            return;
        };
        if self.context_job_id != Some(job.id) {
            self.meeting_context_notes = self.workspace.context_store().load(job.id).notes;
            self.context_job_id = Some(job.id);
            self.draft = self
                .runner
                .transcript(job.id)
                .ok()
                .and_then(|transcript| transcript.note().ok().flatten())
                .and_then(|value| serde_json::from_value(value).ok());
            self.saved_diagram = self
                .runner
                .transcript(job.id)
                .ok()
                .and_then(|transcript| transcript.diagram().ok().flatten())
                .and_then(|value| serde_json::from_value(value).ok());
        }
        ui.label(job.title.as_deref().unwrap_or("Bản ghi đã chọn"));
        ui.collapsing("Ngữ cảnh cuộc họp", |ui| {
            ui.label("Ghi chú và tệp đính kèm chỉ được gửi đến nhà cung cấp AI khi bạn bấm tạo biên bản.");
            ui.add(egui::TextEdit::multiline(&mut self.meeting_context_notes).desired_rows(4).desired_width(f32::INFINITY));
            ui.horizontal(|ui| {
                if ui.button("Lưu ghi chú").clicked() {
                    match self.workspace.context_store().save_notes(job.id, &self.meeting_context_notes) {
                        Ok(_) => self.message = "Đã lưu ngữ cảnh cuộc họp.".into(),
                        Err(error) => self.message = error,
                    }
                }
                if ui.button("Thêm tệp đính kèm").clicked()
                    && let Some(files) = rfd::FileDialog::new().add_filter("Tệp hỗ trợ", &asr_core::context::ACCEPTED_EXTENSIONS).pick_files() {
                        match self.workspace.context_store().add_files(job.id, &files) {
                            Ok(result) => self.message = if result.errors.is_empty() { format!("Đã thêm {} tệp.", files.len()) } else { result.errors.join("\n") },
                            Err(error) => self.message = error,
                        }
                    }
            });
            for item in self.workspace.context_store().load(job.id).attachments {
                ui.horizontal(|ui| {
                    ui.label(format!("{} · {:.1} KB", item.name, item.bytes as f64 / 1024.0));
                    if ui.small_button("Gỡ").clicked()
                        && let Err(error) = self.workspace.context_store().remove_file(job.id, &item.id) { self.message = error; }
                });
            }
        });
        ui.horizontal(|ui| {
            egui::ComboBox::from_label("Nhà cung cấp AI")
                .selected_text(self.ai_settings.default_provider.label())
                .show_ui(ui, |ui| {
                    for provider in Provider::ALL {
                        ui.selectable_value(
                            &mut self.ai_settings.default_provider,
                            provider,
                            provider.label(),
                        );
                    }
                });
            if ui.button("Tạo biên bản").clicked() {
                let transcript = self
                    .runner
                    .transcript(job.id)
                    .and_then(|t| t.text_for_summary());
                match transcript {
                    Ok(text) => {
                        let workspace = self.workspace.clone();
                        let provider = self.ai_settings.default_provider;
                        let tx = self.task_tx.clone();
                        let ctx = ui.ctx().clone();
                        self.message = "Đang tạo biên bản…".into();
                        let store = workspace.context_store();
                        let notes = self.meeting_context_notes.clone();
                        std::thread::spawn(move || {
                            let attachments = store.load_ai_attachments(job.id);
                            let result = attachments.and_then(|(stored_notes, files)| {
                                workspace
                                    .summarize_with_context(
                                        provider,
                                        &text,
                                        None,
                                        if notes.trim().is_empty() {
                                            &stored_notes
                                        } else {
                                            &notes
                                        },
                                        &files,
                                    )
                                    .map_err(|error| error.to_string())
                            });
                            let _ = tx.send(match result {
                                Ok(draft) => TaskMessage::Draft(draft),
                                Err(error) => TaskMessage::Text(error),
                            });
                            ctx.request_repaint();
                        });
                    }
                    Err(error) => self.message = error,
                }
            }
            if ui.button("Tạo sơ đồ quy trình").clicked() {
                match self
                    .runner
                    .transcript(job.id)
                    .and_then(|t| t.text_for_summary())
                {
                    Ok(text) => {
                        let workspace = self.workspace.clone();
                        let tx = self.task_tx.clone();
                        let ctx = ui.ctx().clone();
                        self.message = "Đang tạo sơ đồ…".into();
                        std::thread::spawn(move || {
                            let result = workspace.generate_diagram(&text);
                            let message = result
                                .map(|diagram| TaskMessage::Diagram(Box::new(diagram)))
                                .unwrap_or_else(|error| TaskMessage::Text(error.to_string()));
                            let _ = tx.send(message);
                            ctx.request_repaint();
                        });
                    }
                    Err(error) => self.message = error,
                }
            }
        });
        ui.separator();
        if let Some(draft) = &mut self.draft {
            let mut save_draft = false;
            let mut export_excel = false;
            let mut export_docx = false;
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{} hạng mục · {} việc cần làm",
                    draft.rows.len(),
                    draft.actions.len()
                ));
                save_draft = ui.button("Lưu biên bản").clicked();
                export_excel = ui.button("Xuất Excel").clicked();
                export_docx = ui.button("Xuất Word").clicked();
            });
            ui.add(egui::TextEdit::singleline(&mut self.meeting_title).hint_text("Tên biên bản"));
            for (idx, row) in draft.rows.iter_mut().enumerate() {
                ui.collapsing(format!("{} · {}", idx + 1, row.title), |ui| {
                    ui.label("Hạng mục");
                    ui.text_edit_singleline(&mut row.title);
                    ui.label("Nội dung thống nhất");
                    ui.add(egui::TextEdit::multiline(&mut row.agreed).desired_rows(3));
                    ui.label("Ghi chú");
                    ui.add(egui::TextEdit::multiline(&mut row.note).desired_rows(2));
                    for (column, value) in &mut row.fields {
                        ui.horizontal(|ui| {
                            ui.label(column);
                            ui.text_edit_singleline(value);
                        });
                    }
                    for evidence in &row.evidence {
                        ui.small(format!("{} · {}", evidence.time, evidence.quote));
                    }
                });
            }
            ui.collapsing("Nội dung trao đổi", |ui| {
                for point in &mut draft.discussion {
                    ui.text_edit_singleline(point);
                }
                if ui.button("Thêm ý").clicked() {
                    draft.discussion.push(String::new());
                }
            });
            ui.collapsing("Việc cần làm", |ui| {
                for (idx, action) in draft.actions.iter_mut().enumerate() {
                    ui.group(|ui| {
                        ui.label(format!("Việc {}", idx + 1));
                        ui.text_edit_singleline(&mut action.task);
                        ui.horizontal(|ui| {
                            ui.label("Người phụ trách");
                            ui.text_edit_singleline(action.owner.get_or_insert_default());
                            ui.label("Thời hạn");
                            ui.text_edit_singleline(action.deadline.get_or_insert_default());
                        });
                    });
                }
                if ui.button("Thêm việc").clicked() {
                    draft.actions.push(asr_core::summary::ActionItem {
                        task: String::new(),
                        owner: None,
                        deadline: None,
                        missing: Vec::new(),
                        evidence: Vec::new(),
                    });
                }
            });
            if save_draft {
                let value = serde_json::to_value(&*draft).unwrap_or_default();
                let html = draft_html(&self.meeting_title, draft);
                match self
                    .runner
                    .transcript(job.id)
                    .and_then(|transcript| transcript.save_note(&value, &html))
                {
                    Ok(path) => self.message = format!("Đã lưu biên bản tại {}", path.display()),
                    Err(error) => self.message = error,
                }
            }
            if export_excel {
                self.message = Self::export_meeting(
                    &self.workspace,
                    &self.meeting_title,
                    draft,
                    TemplateFormat::Excel,
                );
            }
            if export_docx {
                self.message = Self::export_meeting(
                    &self.workspace,
                    &self.meeting_title,
                    draft,
                    TemplateFormat::Docx,
                );
            }
            if !draft.pending.is_empty() {
                ui.collapsing(
                    format!("{} mục cần xác nhận", draft.pending.len()),
                    |ui| {
                        for item in &draft.pending {
                            ui.label(format!("{} · {}", item.row.title, item.reason));
                        }
                    },
                );
            }
        }
        if self.saved_diagram.is_some() {
            if let Some(diagram) = &self.saved_diagram {
                ui.group(|ui| {
                    ui.heading(&diagram.title);
                    if !diagram.caption.is_empty() {
                        ui.label(&diagram.caption);
                    }
                    if !diagram.summary.is_empty() && diagram.summary != diagram.caption {
                        ui.small(&diagram.summary);
                    }
                    let reader = if diagram.reader.trim().is_empty() {
                        "Chưa lưu người đọc mục tiêu"
                    } else {
                        diagram.reader.as_str()
                    };
                    let reader_mode = match diagram.reader_mode.as_str() {
                        "explainer" => "Giải thích cho người mới",
                        "compact" => "Cô đọng",
                        _ => "Chưa lưu cách trình bày",
                    };
                    ui.small(format!(
                        "Người đọc: {reader} · Cách trình bày: {reader_mode} · Chiến lược: {}",
                        diagram.strategy.as_deref().unwrap_or("chưa xác định")
                    ));
                    if !diagram.surely_knows.is_empty() {
                        ui.collapsing("Kiến thức nền đã giả định", |ui| {
                            for item in &diagram.surely_knows {
                                ui.label(format!("• {item}"));
                            }
                        });
                    }
                    if !diagram.assumptions.is_empty() {
                        ui.collapsing("Giả định cần người dùng rà soát", |ui| {
                            for item in &diagram.assumptions {
                                ui.label(format!("• {item}"));
                            }
                        });
                    }
                    if !diagram.review_notes.is_empty() {
                        ui.collapsing("Điểm kiểm tra hình cần rà soát", |ui| {
                            for item in &diagram.review_notes {
                                ui.label(format!("• {item}"));
                            }
                        });
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.label("Đã có sơ đồ lưu cùng bản ghi.");
                if ui.button("Xuất SVG sáng").clicked() {
                    self.export_diagram(job.id, "svg");
                }
                if ui.button("Xuất SVG tối").clicked() {
                    self.export_diagram(job.id, "svg-dark");
                }
                if ui.button("Xuất Excalidraw").clicked() {
                    self.export_diagram(job.id, "excalidraw");
                }
                if ui.button("Xuất Draw.io").clicked() {
                    self.export_diagram(job.id, "drawio");
                }
            });
            ui.small("Hãy mở hình đã xuất để kiểm tra bố cục, chữ, nhánh và khả năng tự hiểu trước khi dùng.");
        }
        ui.label(&self.message);
    }

    fn export_meeting(
        workspace: &Workspace,
        title: &str,
        draft: &Draft,
        format: TemplateFormat,
    ) -> String {
        let (extension, filter) = match format {
            TemplateFormat::Excel => ("xlsx", "Excel"),
            TemplateFormat::Docx => ("docx", "Word"),
        };
        let Some(path) = rfd::FileDialog::new()
            .add_filter(filter, &[extension])
            .set_file_name("bien-ban")
            .save_file()
        else {
            return "Đã hủy xuất tệp.".into();
        };
        let rows = draft
            .rows
            .iter()
            .map(|row| MeetingRow {
                title: row.title.clone(),
                agreed: row.agreed.clone(),
                note: row.note.clone(),
                fields: row.fields.clone(),
            })
            .collect::<Vec<_>>();
        let result = match format {
            TemplateFormat::Excel => workspace.export_excel(&rows, &path),
            TemplateFormat::Docx => workspace.export_docx(title, "", "", &rows, &path),
        };
        result
            .map(|()| format!("Đã xuất {}", path.display()))
            .unwrap_or_else(|error| error)
    }

    fn export_diagram(&mut self, id: u64, format: &str) {
        let Some(diagram) = &self.saved_diagram else {
            return;
        };
        let rendered = match asr_core::diagram_render::render_diagram(diagram) {
            Ok(rendered) => rendered,
            Err(error) => {
                self.message = error;
                return;
            }
        };
        let (extension, bytes) = match format {
            "excalidraw" => ("excalidraw", rendered.excalidraw_json.into_bytes()),
            "drawio" => ("drawio", rendered.drawio_xml.into_bytes()),
            "svg-dark" => ("svg", rendered.dark_svg.into_bytes()),
            _ => ("svg", rendered.svg.into_bytes()),
        };
        let name = self
            .runner
            .jobs()
            .into_iter()
            .find(|job| job.id == id)
            .and_then(|job| job.title)
            .unwrap_or_else(|| "so-do-quy-trinh".into());
        let file_name = if format == "svg-dark" {
            format!("{name}-dark.svg")
        } else {
            format!("{name}.{extension}")
        };
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(extension, &[extension])
            .set_file_name(file_name)
            .save_file()
        {
            match std::fs::write(&path, bytes) {
                Ok(()) => self.message = format!("Đã xuất {}", path.display()),
                Err(error) => self.message = error.to_string(),
            }
        }
    }

    fn render_settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Cấu hình");
        ui.separator();
        ui.label("Hiệu năng chép lời");
        let mut profile = self.workspace.resource_profile();
        egui::ComboBox::from_label("Mức sử dụng tài nguyên")
            .selected_text(match profile {
                ResourceProfile::Eco => "Tiết kiệm",
                ResourceProfile::Balanced => "Cân bằng",
                ResourceProfile::Max => "Tối đa",
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut profile, ResourceProfile::Eco, "Tiết kiệm");
                ui.selectable_value(&mut profile, ResourceProfile::Balanced, "Cân bằng");
                ui.selectable_value(&mut profile, ResourceProfile::Max, "Tối đa");
            });
        if profile != self.workspace.resource_profile()
            && let Err(error) = self.workspace.set_resource_profile(profile)
        {
            self.message = error;
        }

        ui.add_space(16.0);
        ui.label("Tài khoản AI");
        for provider in Provider::ALL {
            let mut model = self.ai_settings.model(provider).to_owned();
            ui.horizontal(|ui| {
                ui.label(provider.label());
                ui.text_edit_singleline(&mut model);
            });
            self.ai_settings.models.insert(provider, model);
        }
        if ui
            .button("Tải danh sách model của nhà cung cấp đang chọn")
            .clicked()
        {
            let workspace = self.workspace.clone();
            let provider = self.selected_provider;
            let tx = self.task_tx.clone();
            let ctx = ui.ctx().clone();
            self.message = format!("Đang lấy danh sách model của {}…", provider.label());
            std::thread::spawn(move || {
                let result = workspace
                    .client(provider, None)
                    .and_then(|client| client.list_models())
                    .map_err(|error| error.to_string())
                    .unwrap_or_default();
                let _ = tx.send(TaskMessage::ProviderModels(result));
                ctx.request_repaint();
            });
        }
        egui::ScrollArea::vertical()
            .max_height(150.0)
            .show(ui, |ui| {
                for model in &self.provider_models {
                    if ui
                        .selectable_label(
                            self.ai_settings.model(self.selected_provider) == model,
                            model,
                        )
                        .clicked()
                    {
                        self.ai_settings
                            .models
                            .insert(self.selected_provider, model.clone());
                    }
                }
            });
        egui::ComboBox::from_label("Văn phong biên bản")
            .selected_text(self.ai_settings.summary_style.label())
            .show_ui(ui, |ui| {
                for style in asr_core::ai::SummaryStyle::ALL {
                    ui.selectable_value(&mut self.ai_settings.summary_style, style, style.label());
                }
            });
        ui.horizontal(|ui| {
            egui::ComboBox::from_label("Key cho")
                .selected_text(self.selected_provider.label())
                .show_ui(ui, |ui| {
                    for provider in Provider::ALL {
                        ui.selectable_value(
                            &mut self.selected_provider,
                            provider,
                            provider.label(),
                        );
                    }
                });
            ui.add(
                egui::TextEdit::singleline(&mut self.api_key)
                    .password(true)
                    .hint_text("API key"),
            );
            if ui.button("Lưu key").clicked() {
                match self
                    .workspace
                    .set_key(self.selected_provider, &self.api_key)
                {
                    Ok(()) => {
                        self.api_key.clear();
                        self.message =
                            "Đã lưu API key trong vùng dữ liệu riêng của ứng dụng.".into();
                    }
                    Err(error) => self.message = error.to_string(),
                }
            }
        });
        if let Ok(hints) = self.workspace.key_hints()
            && let Some(hint) = hints.get(&self.selected_provider)
        {
            ui.small(format!("Key đã lưu: {hint}"));
        }
        if ui
            .button("Xóa key đã lưu cho nhà cung cấp đang chọn")
            .clicked()
        {
            match self.workspace.delete_key(self.selected_provider) {
                Ok(()) => self.message = format!("Đã xóa key {}.", self.selected_provider.label()),
                Err(error) => self.message = error.to_string(),
            }
        }
        if ui.button("Lưu cấu hình AI").clicked() {
            match self.workspace.save_ai_settings(&self.ai_settings) {
                Ok(()) => self.message = "Đã lưu cấu hình AI.".into(),
                Err(error) => self.message = error,
            }
        }
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.label("Thư mục model");
            ui.monospace(self.models.dir().display().to_string());
            if ui.button("Mở thư mục").clicked() {
                open_path(self.models.dir());
            }
        });

        ui.add_space(18.0);
        ui.heading("Từ điển thuật ngữ");
        egui::Grid::new("glossary").striped(true).show(ui, |ui| {
            ui.strong("Viết đúng");
            ui.strong("Hay bị nghe thành");
            ui.strong("Giải thích");
            ui.end_row();
            let mut remove = None;
            for (idx, term) in self.glossary.iter_mut().enumerate() {
                ui.text_edit_singleline(&mut term.correct);
                ui.text_edit_singleline(&mut term.heard_as);
                ui.text_edit_singleline(&mut term.note);
                if ui.small_button("Xóa").clicked() {
                    remove = Some(idx);
                }
                ui.end_row();
            }
            if let Some(idx) = remove {
                self.glossary.remove(idx);
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Thêm thuật ngữ").clicked() {
                self.glossary.push(Term {
                    correct: String::new(),
                    heard_as: String::new(),
                    note: String::new(),
                });
            }
            if ui.button("Lưu từ điển").clicked() {
                match self.workspace.save_glossary(&self.glossary) {
                    Ok(()) => self.message = "Đã lưu từ điển.".into(),
                    Err(error) => self.message = error,
                }
            }
            if ui.button("Nhập CSV").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("CSV", &["csv"])
                    .pick_file()
            {
                match self.workspace.import_glossary(&self.glossary, &path) {
                    Ok(terms) => {
                        self.glossary = terms;
                        self.message = "Đã nhập từ điển.".into();
                    }
                    Err(error) => self.message = error,
                }
            }
            if ui.button("Xuất CSV").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("CSV", &["csv"])
                    .set_file_name("tu-dien.csv")
                    .save_file()
            {
                match self.workspace.export_glossary(&self.glossary, &path) {
                    Ok(()) => self.message = format!("Đã xuất {}.", path.display()),
                    Err(error) => self.message = error,
                }
            }
        });

        ui.add_space(18.0);
        ui.heading("Dung lượng ứng dụng");
        let active = self
            .runner
            .jobs()
            .into_iter()
            .filter(|job| job.state.is_active())
            .map(|job| job.id)
            .collect::<Vec<_>>();
        let stats = self.workspace.storage_stats(&self.output_dir, &active);
        for (label, bucket) in [
            ("Tệp tạm", stats.cache),
            ("Bản làm sạch", stats.cleaned),
            ("Sơ đồ", stats.diagrams),
            ("Bản chép và biên bản", stats.transcripts),
        ] {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{label}: {} tệp · {:.1} MB",
                    bucket.files,
                    bucket.bytes as f64 / 1_000_000.0
                ));
                let target = match label {
                    "Tệp tạm" => asr_core::workspace::CleanupTarget::Cache,
                    "Bản làm sạch" => asr_core::workspace::CleanupTarget::Cleaned,
                    "Sơ đồ" => asr_core::workspace::CleanupTarget::Diagrams,
                    _ => asr_core::workspace::CleanupTarget::Transcripts,
                };
                if ui.button("Dọn").clicked() {
                    match self
                        .workspace
                        .clear_storage(&self.output_dir, target, &active)
                    {
                        Ok(outcome) => {
                            self.message = format!(
                                "Đã xóa {} tệp, giải phóng {:.1} MB.",
                                outcome.removed_files,
                                outcome.freed_bytes as f64 / 1_000_000.0
                            )
                        }
                        Err(error) => self.message = error,
                    }
                }
            });
        }

        ui.add_space(18.0);
        ui.heading("Hướng dẫn biên bản");
        let mut profiles = self.workspace.summary_profiles();
        let mut enabled = profiles.enabled;
        if ui
            .checkbox(&mut enabled, "Dùng hướng dẫn tóm tắt")
            .changed()
        {
            match self.workspace.set_profiles_enabled(enabled) {
                Ok(updated) => profiles = updated,
                Err(error) => self.message = error,
            }
        }
        egui::ComboBox::from_label("Hướng dẫn đang dùng")
            .selected_text(
                profiles
                    .custom
                    .iter()
                    .find(|profile| profile.id == profiles.active_id)
                    .map(|profile| profile.name.as_str())
                    .unwrap_or("BA Open Kit"),
            )
            .show_ui(ui, |ui| {
                if ui
                    .selectable_value(&mut profiles.active_id, "ba-open-kit".into(), "BA Open Kit")
                    .clicked()
                    && let Err(error) = self.workspace.select_summary_profile("ba-open-kit")
                {
                    self.message = error;
                }
                for profile in &profiles.custom {
                    if ui
                        .selectable_value(
                            &mut profiles.active_id,
                            profile.id.clone(),
                            &profile.name,
                        )
                        .clicked()
                        && let Err(error) = self.workspace.select_summary_profile(&profile.id)
                    {
                        self.message = error;
                    }
                }
            });
        if ui.button("Nhập hướng dẫn Markdown").clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("Markdown", &["md", "markdown"])
                .pick_file()
        {
            match self.workspace.import_summary_profile(&path) {
                Ok(_) => self.message = "Đã nhập và chọn hướng dẫn mới.".into(),
                Err(error) => self.message = error,
            }
        }
        for profile in &profiles.custom {
            ui.horizontal(|ui| {
                ui.label(format!("{} · {}", profile.name, profile.description));
                if ui.small_button("Xóa").clicked() {
                    match self.workspace.delete_summary_profile(&profile.id) {
                        Ok(_) => self.message = format!("Đã xóa hướng dẫn {}.", profile.name),
                        Err(error) => self.message = error,
                    }
                }
            });
        }

        ui.add_space(18.0);
        ui.heading("Mẫu biên bản");
        let mut templates_enabled = self.workspace.templates_enabled();
        if ui
            .checkbox(
                &mut templates_enabled,
                "Dùng cột từ mẫu đã nhập khi tạo biên bản",
            )
            .changed()
            && let Err(error) = self.workspace.set_templates_enabled(templates_enabled)
        {
            self.message = error;
        }
        for (format, label, extension) in [
            (TemplateFormat::Excel, "Excel", "xlsx"),
            (TemplateFormat::Docx, "Word", "docx"),
        ] {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{label}: {}",
                    self.workspace
                        .template_name(format)
                        .unwrap_or_else(|| "Dùng mẫu mặc định".into())
                ));
                if ui.button("Nhập mẫu").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter(label, &[extension])
                        .pick_file()
                {
                    match self.workspace.import_template(&path) {
                        Ok((_, name)) => self.message = format!("Đã nhập mẫu {name}."),
                        Err(error) => self.message = error,
                    }
                }
                if ui.button("Đặt lại").clicked() {
                    match self.workspace.reset_template(format) {
                        Ok(()) => self.message = format!("Đã đặt lại mẫu {label}."),
                        Err(error) => self.message = error,
                    }
                }
            });
        }

        ui.add_space(18.0);
        ui.heading("Kết nối và cập nhật");
        if ui.button("Kiểm tra kết nối AI").clicked() {
            let workspace = self.workspace.clone();
            let provider = self.selected_provider;
            let tx = self.task_tx.clone();
            let ctx = ui.ctx().clone();
            self.message = format!("Đang kiểm tra {}…", provider.label());
            std::thread::spawn(move || {
                let result = workspace
                    .client(provider, None)
                    .and_then(|client| client.ping())
                    .map(|()| "Kết nối thành công.".into())
                    .unwrap_or_else(|error| error.to_string());
                let _ = tx.send(TaskMessage::Text(result));
                ctx.request_repaint();
            });
        }
        if ui.button("Kiểm tra bản cập nhật").clicked() {
            let tx = self.task_tx.clone();
            let ctx = ui.ctx().clone();
            self.message = "Đang kiểm tra phiên bản mới…".into();
            std::thread::spawn(move || {
                let result = asr_core::workspace::check_github_update(
                    env!("CARGO_PKG_VERSION"),
                    "kiettang974/a-sir",
                )
                .map(TaskMessage::Update)
                .unwrap_or_else(TaskMessage::Text);
                let _ = tx.send(result);
                ctx.request_repaint();
            });
        }
        if let Some(update) = &self.update_info {
            ui.label(if update.has_update {
                format!(
                    "Có bản mới v{} (đang dùng v{}).",
                    update.latest_version, update.current_version
                )
            } else {
                format!("Đang dùng phiên bản mới nhất v{}.", update.current_version)
            });
            if ui.button("Mở trang cập nhật").clicked() {
                open_url(&update.release_url);
            }
        }
    }

    fn render_voice_memos(&mut self, ui: &mut egui::Ui) {
        ui.heading("Ghi âm của Apple");
        #[cfg(not(target_os = "macos"))]
        {
            ui.label("Danh sách này chỉ có trên macOS.");
        }
        #[cfg(target_os = "macos")]
        {
            let dir = asr_core::voice_memos::folder(&home_dir());
            match asr_core::voice_memos::list(&dir) {
                Ok(recordings) => {
                    ui.label(format!(
                        "{} bản ghi khả dụng",
                        recordings.iter().filter(|r| r.on_disk).count()
                    ));
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for item in recordings {
                            ui.horizontal(|ui| {
                                let mut selected = self.memo_selection.contains(&item.path);
                                if ui.checkbox(&mut selected, "").changed() {
                                    if selected {
                                        self.memo_selection.push(item.path.clone());
                                    } else {
                                        self.memo_selection.retain(|path| path != &item.path);
                                    }
                                }
                                ui.vertical(|ui| {
                                    ui.strong(&item.title);
                                    ui.small(format!(
                                        "{} · {}",
                                        item.recorded_at,
                                        item.path.display()
                                    ));
                                });
                                if !item.on_disk {
                                    ui.weak("Đã xóa khỏi thiết bị");
                                }
                            });
                        }
                    });
                    if ui
                        .button(format!(
                            "Thêm {} bản ghi đã chọn",
                            self.memo_selection.len()
                        ))
                        .clicked()
                    {
                        let mut added = 0;
                        for path in &self.memo_selection {
                            if self
                                .runner
                                .enqueue_titled(
                                    path.clone(),
                                    Some(
                                        path.file_stem()
                                            .unwrap_or_default()
                                            .to_string_lossy()
                                            .into_owned(),
                                    ),
                                )
                                .is_ok()
                            {
                                added += 1;
                            }
                        }
                        self.message = format!("Đã thêm {added} bản ghi vào hàng đợi.");
                        self.memo_selection.clear();
                    }
                }
                Err(asr_core::voice_memos::ListError::NoPermission) => {
                    ui.label("Hãy cấp quyền truy cập toàn bộ ổ đĩa cho A-Sir trong Cài đặt hệ thống để đọc bản ghi.");
                    if ui.button("Mở Cài đặt quyền riêng tư").clicked() {
                        open_url(
                            "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles",
                        );
                    }
                }
                Err(asr_core::voice_memos::ListError::Other(error)) => {
                    ui.colored_label(egui::Color32::LIGHT_RED, error);
                }
            }
        }
    }
}

impl eframe::App for DesktopApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ctx.request_repaint_after(Duration::from_millis(800));
        while let Ok(message) = self.task_rx.try_recv() {
            match message {
                TaskMessage::Text(text) => self.message = text,
                TaskMessage::Draft(draft) => {
                    self.draft = Some(draft);
                    self.message = "Đã tạo biên bản nháp. Hãy rà soát trước khi xuất.".into();
                }
                TaskMessage::Diagram(diagram) => {
                    if let Some(id) = self.selected_job {
                        let saved = self.runner.transcript(id).and_then(|transcript| {
                            let value = serde_json::to_value(&*diagram)
                                .map_err(|error| error.to_string())?;
                            transcript.save_diagram(&value).map(|_| ())
                        });
                        match saved {
                            Ok(()) => {
                                self.saved_diagram = Some(*diagram);
                                self.message = "Đã lưu sơ đồ cạnh bản ghi.".into();
                            }
                            Err(error) => self.message = error,
                        }
                    }
                }
                TaskMessage::Clean(proposal) => {
                    self.clean_proposal = Some(proposal);
                    self.message = "Rà soát từng thay đổi trước khi áp dụng.".into();
                }
                TaskMessage::DiscoveredModels(models) => {
                    self.discovered_models = models;
                    self.message = format!("Tìm thấy {} model.", self.discovered_models.len());
                }
                TaskMessage::ProviderModels(models) => {
                    self.provider_models = models;
                    self.message = format!("Đã nhận {} model.", self.provider_models.len());
                }
                TaskMessage::Update(update) => {
                    self.message = if update.has_update {
                        format!("Có bản mới v{}.", update.latest_version)
                    } else {
                        "Đang dùng phiên bản mới nhất.".into()
                    };
                    self.update_info = Some(update);
                }
            }
        }
        for file in ctx.input(|i| i.raw.dropped_files.clone()) {
            let path = file.path();
            if !path.as_os_str().is_empty() {
                self.add_files([path.to_path_buf()], None);
            }
        }

        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(184.0, ui.available_height()),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.add_space(12.0);
                        ui.heading("A-Sir");
                        ui.label("Chép lời trên máy");
                        ui.add_space(20.0);
                        for (page, label) in [
                            (Page::Queue, "Hàng đợi"),
                            (Page::Transcript, "Bản chép"),
                            (Page::Meeting, "Biên bản và sơ đồ"),
                            (Page::Models, "Model"),
                            (Page::Settings, "Cấu hình"),
                            (Page::VoiceMemos, "Ghi âm Apple"),
                        ] {
                            if ui.selectable_label(self.page == page, label).clicked() {
                                self.page = page;
                            }
                        }
                        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                            ui.separator();
                            ui.small(format!("Phiên bản {}", env!("CARGO_PKG_VERSION")));
                            ui.small("Âm thanh được xử lý cục bộ.");
                        });
                    },
                );

                ui.separator();
                ui.vertical(|ui| {
                    ui.add_space(12.0);
                    ui.set_width(ui.available_width());
                    egui::ScrollArea::vertical().show(ui, |ui| match self.page {
                        Page::Queue => self.render_queue(ui),
                        Page::Transcript => self.render_transcript(ui),
                        Page::Models => self.render_models(ui),
                        Page::Meeting => self.render_meeting(ui),
                        Page::Settings => self.render_settings(ui),
                        Page::VoiceMemos => self.render_voice_memos(ui),
                    });
                });
            });
            ui.separator();
            ui.label(&self.message);
        });
    }
}

fn app_data_root() -> Result<PathBuf, String> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .ok_or("Không tìm thấy APPDATA".into())
    }
    #[cfg(target_os = "macos")]
    {
        return std::env::var_os("HOME")
            .map(PathBuf::from)
            .map(|p| p.join("Library/Application Support"))
            .ok_or("Không tìm thấy HOME".into());
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        Ok(std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join(".local/share")))
    }
}

fn app_data_dir() -> Result<PathBuf, String> {
    Ok(app_data_root()?.join("com.asir.app"))
}
fn documents_dir() -> PathBuf {
    home_dir().join("Documents")
}
fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn draft_html(title: &str, draft: &Draft) -> String {
    let rows = draft
        .rows
        .iter()
        .map(|row| {
            format!(
                "<tr><th>{}</th><td>{}</td><td>{}</td></tr>",
                escape_html(&row.title),
                escape_html(&row.agreed).replace('\n', "<br>"),
                escape_html(&row.note).replace('\n', "<br>")
            )
        })
        .collect::<String>();
    let discussion = draft
        .discussion
        .iter()
        .map(|item| format!("<li>{}</li>", escape_html(item)))
        .collect::<String>();
    let actions = draft
        .actions
        .iter()
        .map(|action| {
            format!(
                "<li>{} · {} · {}</li>",
                escape_html(&action.task),
                escape_html(action.owner.as_deref().unwrap_or("Chưa giao")),
                escape_html(action.deadline.as_deref().unwrap_or("Chưa đặt hạn"))
            )
        })
        .collect::<String>();
    format!(
        "<!doctype html><html lang=\"vi\"><meta charset=\"utf-8\"><title>{}</title><h1>{}</h1><h2>Nội dung trao đổi</h2><ul>{}</ul><h2>Việc cần làm</h2><ul>{}</ul><table><thead><tr><th>Hạng mục</th><th>Nội dung thống nhất</th><th>Ghi chú</th></tr></thead><tbody>{}</tbody></table></html>",
        escape_html(title),
        escape_html(title),
        discussion,
        actions,
        rows
    )
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn timestamp_seconds(timestamp: &str) -> f64 {
    let mut parts = timestamp
        .split(':')
        .rev()
        .map(|part| part.parse::<u64>().unwrap_or(0));
    let seconds = parts.next().unwrap_or(0);
    let minutes = parts.next().unwrap_or(0);
    let hours = parts.next().unwrap_or(0);
    (hours * 3600 + minutes * 60 + seconds) as f64
}

fn open_path(path: &std::path::Path) {
    #[cfg(target_os = "macos")]
    let result = Command::new("open").arg(path).status();
    #[cfg(target_os = "windows")]
    let result = Command::new("explorer").arg(path).status();
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    let result = Command::new("xdg-open").arg(path).status();
    let _ = result;
}

fn open_url(url: &str) {
    #[cfg(target_os = "macos")]
    let result = Command::new("open").arg(url).status();
    #[cfg(target_os = "windows")]
    let result = Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .status();
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    let result = Command::new("xdg-open").arg(url).status();
    let _ = result;
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = DesktopApp::new().map_err(std::io::Error::other)?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("A-Sir")
            .with_inner_size([1120.0, 760.0])
            .with_min_inner_size([600.0, 460.0])
            .with_icon(window_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "A-Sir",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::light());
            Ok(Box::new(app))
        }),
    )?;
    Ok(())
}

fn window_icon() -> egui::IconData {
    let rgba = image::load_from_memory(include_bytes!("../icons/icon.png"))
        .expect("embedded app icon must be a valid PNG")
        .to_rgba8();
    egui::IconData {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    }
}
