#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio_server;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use audio_server::AudioServer;

use asr_core::ai::{
    AiSettings, ModelProbe, ModelValidation, Provider, SummaryStyle, SummaryStyleInfo,
};
use asr_core::clean::AiCleanProposal;
use asr_core::context::{
    ACCEPTED_EXTENSIONS, ContextAttachment, MAX_FILE_BYTES, MAX_TOTAL_BYTES, MeetingContext,
};
use asr_core::deliverable::{MeetingRow, TemplateFormat};
use asr_core::diagram::ProcessDiagram;
use asr_core::diagram_render::{self, RenderedDiagram};
use asr_core::glossary::Term;
use asr_core::live_capture::{CapturedAudio, LiveRecorder};
use asr_core::models::{CustomModel, DiscoveredModel, ModelStore, ModelSummary};
use asr_core::summary::Draft;
use asr_core::transcriber::{self, ResourceProfile, TranscriptionStyle};
use asr_core::transcript::Line;
use asr_core::voice_memos::{self, ListError, Recording};
use asr_core::workspace::{
    CleanupOutcome, CleanupTarget, ProfilesConfig, StorageStats, UpdateInfo, Workspace,
};
use asr_core::{Job, JobRunner, JobState, Paths, Queue, audio};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AsrRuntimeInfo {
    model_id: String,
    backend: String,
    threads: usize,
}

struct App {
    runner: JobRunner,
    workspace: Workspace,
    models: ModelStore,
    output_dir: PathBuf,
    audio_server: AudioServer,
    live_recorder: Mutex<Option<LiveRecorder>>,
    live_recording_type: Mutex<asr_core::RecordingType>,
    live_recording_language: Mutex<String>,
    live_speaker_count: Mutex<Option<u8>>,
    live_transcription_style: Mutex<TranscriptionStyle>,
    live_recording_model: Mutex<String>,
    live_starting: AtomicBool,
    recordings_dir: PathBuf,
    last_asr_runtime: Arc<Mutex<Option<AsrRuntimeInfo>>>,
}

struct LiveStartReservation<'a>(&'a AtomicBool);

impl Drop for LiveStartReservation<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn live_recording_active(app: &App) -> bool {
    app.live_starting.load(Ordering::Acquire)
        || app
            .live_recorder
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    jobs: Vec<Job>,
    groups: Vec<String>,
    paused: bool,
    busy: bool,
    models_ready: bool,
    output_dir: PathBuf,
    audio_extensions: &'static [&'static str],
    model_labels: BTreeMap<String, String>,
}

#[tauri::command]
fn snapshot(app: State<App>) -> Snapshot {
    Snapshot {
        jobs: app.runner.jobs(),
        groups: app.runner.groups(),
        paused: app.runner.is_paused(),
        busy: app.runner.is_busy(),
        models_ready: app.models.are_ready(),
        output_dir: app.output_dir.clone(),
        audio_extensions: &audio::EXTENSIONS,
        model_labels: app.models.short_labels(),
    }
}

/// Adds what it can and says why the rest were skipped.
/// Plain text (.txt / .md) files bypass Whisper and are imported immediately as finished transcripts.
#[tauri::command]
fn enqueue(app: State<App>, paths: Vec<PathBuf>, group: Option<String>) -> Vec<String> {
    let style = app.workspace.transcription_style();
    paths
        .into_iter()
        .filter_map(|path| {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            if asr_core::is_text_import(&path) {
                app.runner
                    .import_text_in_group(path, None, group.clone())
                    .err()
                    .map(|e| format!("{name}: {e}"))
            } else {
                app.runner
                    .enqueue_in_group_with_style(path, None, group.clone(), style)
                    .err()
                    .map(|e| format!("{name}: {e}"))
            }
        })
        .collect()
}

#[tauri::command]
fn create_group(app: State<App>, name: String) -> Result<String, String> {
    app.runner.create_group(&name)
}

#[tauri::command]
fn delete_group(app: State<App>, name: String) -> Result<(), String> {
    app.runner.delete_group(&name)
}

#[tauri::command]
fn set_job_group(app: State<App>, id: u64, group: Option<String>) -> Result<(), String> {
    app.runner.set_job_group(id, group)
}

#[tauri::command]
fn rename_job(app: State<App>, id: u64, title: String) -> Result<(), String> {
    app.runner.rename_job(id, &title)
}

fn open_in_os(target: impl AsRef<std::ffi::OsStr>) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(target.as_ref());
        c
    };
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", ""]).arg(target.as_ref());
        c
    };
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(target.as_ref());
        c
    };
    cmd.status().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_group_dir(app: State<App>, name: String) -> Result<(), String> {
    let dir = app.runner.group_dir(&name)?;
    open_in_os(dir)
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
enum MemoList {
    Ok { recordings: Vec<Recording> },
    NoPermission,
    Failed { message: String },
}

#[tauri::command]
fn list_voice_memos(handle: AppHandle) -> MemoList {
    let dir = match handle.path().home_dir() {
        Ok(home) => voice_memos::folder(&home),
        Err(e) => {
            return MemoList::Failed {
                message: e.to_string(),
            };
        }
    };
    match voice_memos::list(&dir) {
        Ok(recordings) => MemoList::Ok { recordings },
        Err(ListError::NoPermission) => MemoList::NoPermission,
        Err(ListError::Other(message)) => MemoList::Failed { message },
    }
}

#[derive(Deserialize)]
struct MemoChoice {
    path: PathBuf,
    title: String,
}

#[tauri::command]
fn enqueue_voice_memos(app: State<App>, choices: Vec<MemoChoice>) -> Vec<String> {
    let style = app.workspace.transcription_style();
    choices
        .into_iter()
        .filter_map(|choice| {
            let title = choice.title.clone();
            app.runner
                .enqueue_titled_with_style(choice.path, Some(choice.title), style)
                .err()
                .map(|e| format!("{title}: {e}"))
        })
        .collect()
}

/// Only the person can grant this, in System Settings, and macOS wants the app reopened after.
#[tauri::command]
fn open_full_disk_settings() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        open_in_os("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")
    }
    #[cfg(not(target_os = "macos"))]
    Ok(())
}

#[tauri::command]
fn relaunch(handle: AppHandle) {
    handle.restart();
}

#[tauri::command]
fn cancel(app: State<App>, id: u64) {
    app.runner.cancel(id);
}

#[tauri::command]
fn start_job(app: State<App>, id: u64) -> Result<(), String> {
    if live_recording_active(&app) {
        return Err("hãy dừng ghi âm trực tiếp trước khi bắt đầu chép lời".into());
    }
    app.runner.start_job(id)
}

#[tauri::command]
async fn merge_jobs(app: State<'_, App>, ids: Vec<u64>) -> Result<u64, String> {
    let runner = app.runner.clone();
    off_thread(move || runner.merge_sources(ids)).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LiveRecordingResult {
    job_id: u64,
    path: PathBuf,
    duration_ms: u64,
    speaker_warning: Option<String>,
}

#[tauri::command]
async fn start_live_recording(
    app: State<'_, App>,
    handle: AppHandle,
    recording_type: asr_core::RecordingType,
    language: String,
    speaker_count: Option<u8>,
) -> Result<(), String> {
    app.live_starting
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .map_err(|_| "đang chuẩn bị ghi âm trực tiếp".to_owned())?;
    let _reservation = LiveStartReservation(&app.live_starting);
    if !matches!(language.as_str(), "auto" | "vi" | "en") {
        return Err("ngôn ngữ ghi âm không hợp lệ".into());
    }
    if speaker_count.is_some_and(|count| count > 16) {
        return Err("số người nói tối đa là 16".into());
    }
    let jobs = app.runner.jobs();
    let running = jobs
        .iter()
        .any(|job| matches!(job.state, JobState::Running { .. }));
    let queued_and_unpaused =
        !app.runner.is_paused() && jobs.iter().any(|job| matches!(job.state, JobState::Queued));
    if running || queued_and_unpaused {
        return Err("hãy tạm dừng hoặc chờ hàng đợi trước khi ghi âm trực tiếp".into());
    }
    if app
        .live_recorder
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some()
    {
        return Err("đang có phiên ghi âm khác".into());
    }
    let transcription_style = app.workspace.transcription_style();
    let prompt = transcriber::transcription_prompt(
        transcription_style,
        transcriber::glossary_prompt(&app.workspace.glossary()),
    );
    let model_id = app.runner.default_model();
    let profile = app.workspace.resource_profile();
    let live_recording_model = model_id.clone();
    let models = app.models.clone();
    let live_runtime = app.last_asr_runtime.clone();
    let preview_language = language.clone();
    let preview_handle = handle.clone();
    let recordings_dir = app.recordings_dir.clone();
    let recorder = off_thread(move || {
        if speaker_count.is_some() {
            models.download_speaker_models(&|_| {})?;
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = recordings_dir.join(format!("ghi-am-{stamp}.wav"));
        let engine_models = models.clone();
        let live_model_id = model_id.clone();
        LiveRecorder::start(
            path,
            move || {
                let engine = engine_models
                    .load_with_language(&model_id, profile, prompt, Some(&preview_language))
                    .map_err(|e| e.to_string())?;
                *live_runtime.lock().unwrap_or_else(|e| e.into_inner()) = Some(AsrRuntimeInfo {
                    model_id: live_model_id,
                    backend: engine.backend_name().to_owned(),
                    threads: profile.threads(),
                });
                Ok(engine)
            },
            move |text| {
                preview_handle.emit("live-transcript", text).ok();
            },
        )
    })
    .await?;
    *app.live_recorder.lock().unwrap_or_else(|e| e.into_inner()) = Some(recorder);
    *app.live_recording_type
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = recording_type;
    *app.live_recording_language
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = language;
    *app.live_speaker_count
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = speaker_count;
    *app.live_transcription_style
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = transcription_style;
    *app.live_recording_model
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = live_recording_model;
    Ok(())
}

fn live_preview_covers_audio(
    chunks: &[asr_core::transcriber::LiveTranscriptChunk],
    duration_ms: u64,
) -> bool {
    let mut end_ms = 0;
    for chunk in chunks {
        if chunk.start_ms != end_ms || chunk.end_ms <= chunk.start_ms {
            return false;
        }
        end_ms = chunk.end_ms;
    }
    !chunks.is_empty() && end_ms >= duration_ms
}

#[tauri::command]
async fn stop_live_recording(app: State<'_, App>) -> Result<LiveRecordingResult, String> {
    let recorder = app
        .live_recorder
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .ok_or("không có phiên ghi âm đang chạy")?;
    let recording_type = *app
        .live_recording_type
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let language = app
        .live_recording_language
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let speaker_count = *app
        .live_speaker_count
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let transcription_style = *app
        .live_transcription_style
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let model = app
        .live_recording_model
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let runner = app.runner.clone();
    let models = app.models.clone();
    off_thread(move || {
        let captured = recorder.stop()?;
        finish_live_recording(
            captured,
            recording_type,
            language,
            speaker_count,
            transcription_style,
            model,
            runner,
            models,
        )
    })
    .await
}

fn finish_live_recording(
    captured: CapturedAudio,
    recording_type: asr_core::RecordingType,
    language: String,
    speaker_count: Option<u8>,
    transcription_style: TranscriptionStyle,
    model: String,
    runner: JobRunner,
    models: ModelStore,
) -> Result<LiveRecordingResult, String> {
    let mut speaker_warning = None;
    if let Some(speaker_count) = speaker_count {
        let speaker_result = (|| {
            let pcm_path = captured.path.with_extension("speaker-work.pcm");
            let decoded = (|| {
                let pcm = asr_core::audio::decode_to_pcm16(&captured.path, &pcm_path)?;
                let samples = pcm.read_range(0, pcm.len())?;
                Ok::<_, String>(samples)
            })();
            fs::remove_file(&pcm_path).ok();
            let samples = decoded?;
            let (segmentation_model, embedding_model) = models.speaker_model_paths();
            let ranges = asr_core::speaker::separate(
                &samples,
                &segmentation_model,
                &embedding_model,
                (speaker_count > 0).then_some(speaker_count),
            )?;
            let sidecar = captured.path.with_extension("speakers.json");
            let temp = sidecar.with_extension(format!("speakers-{}.tmp", std::process::id()));
            fs::write(
                &temp,
                serde_json::to_vec(&ranges).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            fs::rename(&temp, &sidecar).map_err(|e| e.to_string())?;
            Ok::<(), String>(())
        })();
        if let Err(error) = speaker_result {
            speaker_warning = Some(format!(
                "Không tách được người nói; bản chép lời vẫn tiếp tục: {error}"
            ));
        }
    }
    let preview_covers_audio =
        live_preview_covers_audio(&captured.preview_chunks, captured.duration_ms);
    let job_id = if preview_covers_audio
        && captured
            .preview_chunks
            .iter()
            .all(|chunk| chunk.segments.is_some())
    {
        let segments = captured
            .preview_chunks
            .into_iter()
            .flat_map(|chunk| chunk.segments.unwrap_or_default())
            .collect();
        runner.complete_recording_with_preview(
            captured.path.clone(),
            None,
            recording_type,
            Some(language),
            speaker_count,
            transcription_style,
            model,
            segments,
        )?
    } else if preview_covers_audio {
        let job_id = runner.enqueue_recording_with_preview(
            captured.path.clone(),
            None,
            recording_type,
            Some(language),
            speaker_count,
            transcription_style,
            model,
            captured.duration_ms,
            captured.preview_chunks,
        )?;
        runner.start_job(job_id)?;
        job_id
    } else {
        let job_id = runner
            .enqueue_recording(
                captured.path.clone(),
                None,
                recording_type,
                Some(language),
                speaker_count,
                transcription_style,
            )
            .map_err(|e| e.to_string())?;
        runner.start_job(job_id)?;
        job_id
    };
    Ok(LiveRecordingResult {
        job_id,
        path: captured.path,
        duration_ms: captured.duration_ms,
        speaker_warning,
    })
}

#[tauri::command]
fn retry(app: State<App>, id: u64) {
    app.runner.retry(id);
}

#[tauri::command]
fn rerun(app: State<App>, id: u64) -> Result<u64, String> {
    app.runner.rerun(id).map_err(|e| e.to_string())
}

#[tauri::command]
fn remove(app: State<App>, id: u64) {
    app.runner.remove(id);
}

#[tauri::command]
fn clear_queue(app: State<App>) -> Vec<u64> {
    app.runner.clear_removable()
}

#[tauri::command]
fn set_paused(app: State<App>, paused: bool) -> Result<(), String> {
    if !paused && live_recording_active(&app) {
        return Err("hãy dừng ghi âm trực tiếp trước khi tiếp tục hàng đợi".into());
    }
    app.runner.set_paused(paused);
    Ok(())
}

#[derive(Serialize)]
struct TranscriptView {
    text: String,
    lines: Vec<Line>,
}

/// The transcript of a finished job. Takes an id, not a path, so the page can't read other files.
#[tauri::command]
fn read_transcript(app: State<App>, id: u64) -> Result<TranscriptView, String> {
    let text = app.runner.transcript(id)?.text()?;
    let lines = asr_core::transcript::lines(&text);
    Ok(TranscriptView { text, lines })
}

#[tauri::command]
fn update_transcript_line(
    app: State<App>,
    id: u64,
    index: usize,
    text: String,
) -> Result<TranscriptView, String> {
    let updated = app.runner.transcript(id)?.update_line(index, &text)?;
    let lines = asr_core::transcript::lines(&updated);
    Ok(TranscriptView {
        text: updated,
        lines,
    })
}

/// Writes the cleaned copy (with user glossary applied) beside the transcript and returns its path.
#[tauri::command]
fn clean_transcript(app: State<App>, id: u64) -> Result<PathBuf, String> {
    let terms = app.workspace.glossary();
    let path = app
        .runner
        .transcript(id)?
        .write_cleaned_with_glossary(&terms)?;
    app.runner.mark_job_cleaned(id)?;
    Ok(path)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AiView {
    #[serde(flatten)]
    settings: AiSettings,
    /// A masked hint for each provider that has a key. The key itself never reaches the page.
    keys: BTreeMap<Provider, String>,
    recommended_models: BTreeMap<Provider, &'static [&'static str]>,
    summary_styles: Vec<SummaryStyleInfo>,
}

#[tauri::command]
fn ai_settings(app: State<App>) -> Result<AiView, String> {
    let recommended_models = Provider::ALL
        .iter()
        .map(|&p| (p, p.recommended_models()))
        .collect();
    Ok(AiView {
        settings: app.workspace.ai_settings(),
        keys: app.workspace.key_hints().map_err(|e| e.to_string())?,
        recommended_models,
        summary_styles: SummaryStyle::catalog(),
    })
}

#[tauri::command]
fn save_ai_settings(app: State<App>, settings: AiSettings) -> Result<(), String> {
    app.workspace.save_ai_settings(&settings)
}

#[tauri::command]
fn set_api_key(app: State<App>, provider: Provider, key: String) -> Result<(), String> {
    app.workspace
        .set_key(provider, &key)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_api_key(app: State<App>, provider: Provider) -> Result<(), String> {
    app.workspace
        .delete_key(provider)
        .map_err(|e| e.to_string())
}

/// Runs blocking network work off the main thread.
async fn off_thread<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TestConnectionView {
    ok: bool,
    transient: bool,
    message: String,
}

#[tauri::command]
async fn test_provider(
    app: State<'_, App>,
    provider: Provider,
    model: String,
) -> Result<TestConnectionView, String> {
    let client = app
        .workspace
        .client(provider, Some(&model))
        .map_err(|e| e.to_string())?;
    off_thread(move || match client.ping() {
        Ok(()) => Ok(TestConnectionView {
            ok: true,
            transient: false,
            message: "Kết nối thành công.".into(),
        }),
        Err(e) if e.is_transient() => Ok(TestConnectionView {
            ok: false,
            transient: true,
            message: "Key và model hợp lệ, nhưng nhà cung cấp đang quá tải. Thử lại sau.".into(),
        }),
        Err(e) => Err(e.to_string()),
    })
    .await
}

#[tauri::command]
async fn list_models(app: State<'_, App>, provider: Provider) -> Result<Vec<String>, String> {
    let client = app
        .workspace
        .client(provider, Some(""))
        .map_err(|e| e.to_string())?;
    off_thread(move || {
        client
            .list_models()
            .map(|models| asr_core::ai::filter_modern_models(provider, models))
            .map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
async fn validate_saved_model(
    app: State<'_, App>,
    provider: Provider,
    model: Option<String>,
) -> Result<ModelValidation, String> {
    let saved = model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| app.workspace.ai_settings().model(provider).to_owned());
    let client = app
        .workspace
        .client(provider, Some(""))
        .map_err(|e| e.to_string())?;
    off_thread(move || {
        client
            .validate_saved_model(&saved)
            .map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
async fn probe_accessible_models(
    app: State<'_, App>,
    provider: Provider,
    candidates: Option<Vec<String>>,
    model: Option<String>,
) -> Result<ModelProbe, String> {
    let client = app
        .workspace
        .client(provider, model.as_deref())
        .map_err(|e| e.to_string())?;
    off_thread(move || {
        client
            .probe_accessible_models(candidates.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
fn summary_profiles(app: State<App>) -> ProfilesConfig {
    app.workspace.summary_profiles()
}

#[tauri::command]
fn set_profiles_enabled(app: State<App>, enabled: bool) -> Result<ProfilesConfig, String> {
    app.workspace.set_profiles_enabled(enabled)
}

#[tauri::command]
fn select_summary_profile(app: State<App>, id: String) -> Result<ProfilesConfig, String> {
    app.workspace.select_summary_profile(&id)
}

#[tauri::command]
async fn import_summary_profile(
    app: State<'_, App>,
    path: PathBuf,
) -> Result<ProfilesConfig, String> {
    let workspace = app.workspace.clone();
    off_thread(move || workspace.import_summary_profile(&path)).await
}

#[tauri::command]
fn delete_summary_profile(app: State<App>, id: String) -> Result<ProfilesConfig, String> {
    app.workspace.delete_summary_profile(&id)
}

#[tauri::command]
fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

#[tauri::command]
async fn check_update() -> Result<UpdateInfo, String> {
    off_thread(|| {
        asr_core::workspace::check_github_update(env!("CARGO_PKG_VERSION"), "kiettang974/a-sir")
    })
    .await
}

/// Downloads the installer to the user's Downloads folder and opens it.
#[tauri::command]
async fn install_update(handle: AppHandle, url: String) -> Result<String, String> {
    let dir = handle.path().download_dir().map_err(|e| e.to_string())?;
    let saved = off_thread(move || asr_core::workspace::download_update(&url, &dir)).await?;
    open_in_os(&saved)?;
    Ok(saved.display().to_string())
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("chỉ mở được liên kết https://".into());
    }
    open_in_os(url)
}

fn active_running_job_ids(runner: &JobRunner) -> Vec<u64> {
    runner
        .jobs()
        .into_iter()
        .filter(|j| matches!(j.state, JobState::Running { .. }))
        .map(|j| j.id)
        .collect()
}

#[tauri::command]
fn storage_stats(app: State<App>) -> StorageStats {
    let active = active_running_job_ids(&app.runner);
    app.workspace.storage_stats(&app.output_dir, &active)
}

#[tauri::command]
fn clear_storage(app: State<App>, target: CleanupTarget) -> Result<CleanupOutcome, String> {
    let active = active_running_job_ids(&app.runner);
    if target == CleanupTarget::Transcripts {
        let _ = app.runner.clear_removable();
    }
    app.workspace
        .clear_storage(&app.output_dir, target, &active)
}

#[tauri::command]
fn open_output_dir(app: State<App>) -> Result<(), String> {
    std::fs::create_dir_all(&app.output_dir).map_err(|e| e.to_string())?;
    open_in_os(&app.output_dir)
}

#[tauri::command]
fn get_glossary(app: State<App>) -> Vec<Term> {
    app.workspace.glossary()
}

#[tauri::command]
fn save_glossary(app: State<App>, terms: Vec<Term>) -> Result<(), String> {
    app.workspace.save_glossary(&terms)
}

/// Adds the file's terms to the list on screen and returns the result.
#[tauri::command]
fn import_glossary(app: State<App>, terms: Vec<Term>, path: PathBuf) -> Result<Vec<Term>, String> {
    app.workspace.import_glossary(&terms, &path)
}

#[tauri::command]
fn export_glossary(app: State<App>, terms: Vec<Term>, path: PathBuf) -> Result<(), String> {
    app.workspace.export_glossary(&terms, &path)
}

/// Sends the transcript to the provider the user picked, and only that one.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MeetingContextView {
    notes: String,
    attachments: Vec<ContextAttachment>,
    max_file_bytes: u64,
    max_total_bytes: u64,
    accepted_extensions: &'static [&'static str],
}

impl From<MeetingContext> for MeetingContextView {
    fn from(ctx: MeetingContext) -> Self {
        Self {
            notes: ctx.notes,
            attachments: ctx.attachments,
            max_file_bytes: MAX_FILE_BYTES,
            max_total_bytes: MAX_TOTAL_BYTES,
            accepted_extensions: &ACCEPTED_EXTENSIONS,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AddContextFilesView {
    context: MeetingContextView,
    errors: Vec<String>,
}

#[tauri::command]
fn get_meeting_context(app: State<App>, id: u64) -> MeetingContextView {
    app.workspace.context_store().load(id).into()
}

#[tauri::command]
fn save_meeting_context_notes(
    app: State<App>,
    id: u64,
    notes: String,
) -> Result<MeetingContextView, String> {
    app.workspace
        .context_store()
        .save_notes(id, &notes)
        .map(Into::into)
}

#[tauri::command]
fn add_meeting_context_files(
    app: State<App>,
    id: u64,
    paths: Vec<PathBuf>,
) -> Result<AddContextFilesView, String> {
    let res = app.workspace.context_store().add_files(id, &paths)?;
    Ok(AddContextFilesView {
        context: res.context.into(),
        errors: res.errors,
    })
}

#[tauri::command]
fn remove_meeting_context_file(
    app: State<App>,
    id: u64,
    attachment_id: String,
) -> Result<MeetingContextView, String> {
    app.workspace
        .context_store()
        .remove_file(id, &attachment_id)
        .map(Into::into)
}

#[tauri::command]
async fn preview_ai_clean(
    app: State<'_, App>,
    id: u64,
    provider: Provider,
    use_context: bool,
) -> Result<AiCleanProposal, String> {
    let transcript = app.runner.transcript(id)?.text()?;
    let workspace = app.workspace.clone();
    off_thread(move || {
        let (notes, attachments) = if use_context {
            workspace.context_store().load_ai_attachments(id)?
        } else {
            (String::new(), Vec::new())
        };
        workspace
            .propose_ai_clean(provider, &transcript, &notes, &attachments)
            .map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
fn save_ai_clean(
    app: State<App>,
    id: u64,
    cleaned_text: String,
    meta: Option<serde_json::Value>,
) -> Result<PathBuf, String> {
    let transcript = app.runner.transcript(id)?;
    let path = transcript.write_ai_cleaned(&cleaned_text)?;
    if let Some(mut meta) = meta {
        if let (Some(object), Some(name)) = (meta.as_object_mut(), path.file_name()) {
            object.insert(
                "savedFileName".into(),
                name.to_string_lossy().into_owned().into(),
            );
        }
        transcript.save_ai_clean_meta(&meta)?;
    }
    app.runner.mark_job_cleaned(id)?;
    Ok(path)
}

#[tauri::command]
fn load_ai_clean(app: State<App>, id: u64) -> Result<Option<serde_json::Value>, String> {
    Ok(app.runner.transcript(id)?.load_ai_clean_meta())
}

#[tauri::command]
fn read_ai_cleaned(app: State<App>, id: u64) -> Result<Option<String>, String> {
    app.runner.transcript(id)?.read_ai_cleaned()
}

#[tauri::command]
async fn summarize_job(
    app: State<'_, App>,
    id: u64,
    provider: Provider,
    profile_id: Option<String>,
    use_context: Option<bool>,
) -> Result<Draft, String> {
    let transcript = app.runner.transcript(id)?.text_for_summary()?;
    let workspace = app.workspace.clone();
    let include_context = use_context.unwrap_or(false);
    off_thread(move || {
        let (notes, attachments) = if include_context {
            workspace.context_store().load_ai_attachments(id)?
        } else {
            (String::new(), Vec::new())
        };
        workspace
            .summarize_with_context(
                provider,
                &transcript,
                profile_id.as_deref(),
                &notes,
                &attachments,
            )
            .map_err(|e| e.to_string())
    })
    .await
}

/// Saves the working draft and the finished page beside the transcript; returns the page's path.
#[tauri::command]
fn save_note(
    app: State<App>,
    id: u64,
    draft: serde_json::Value,
    html: String,
) -> Result<PathBuf, String> {
    app.runner.transcript(id)?.save_note(&draft, &html)
}

#[tauri::command]
fn load_note(app: State<App>, id: u64) -> Result<Option<serde_json::Value>, String> {
    app.runner.transcript(id)?.note()
}

/// Applies the current user glossary to a working meeting-note draft (`discussion`, `rows`,
/// `actions`, `pending`, `greeting`, `intro`) while keeping verbatim evidence quotes intact.
#[tauri::command]
fn sync_note_glossary(
    app: State<App>,
    draft: serde_json::Value,
) -> asr_core::summary::GlossarySyncResult {
    let terms = app.workspace.glossary();
    asr_core::summary::sync_note_value_glossary(draft, &terms)
}

/// Sends the chosen transcript source (`"raw"` or default `"cleaned"` falling back to raw)
/// to the configured AI model to extract a diagram.
#[tauri::command]
async fn generate_diagram(
    app: State<'_, App>,
    id: u64,
    strategy: Option<String>,
    uncertainty_mode: Option<String>,
    source: Option<String>,
    force: bool,
) -> Result<ProcessDiagram, String> {
    let t = app.runner.transcript(id)?;
    let transcript = match source.as_deref() {
        Some("raw") => t.text()?,
        _ => t.text_for_summary()?,
    };
    let workspace = app.workspace.clone();
    off_thread(move || {
        let mut diagram = workspace
            .generate_diagram_with_options_and_force(
                &transcript,
                strategy.as_deref(),
                uncertainty_mode.as_deref(),
                force,
            )
            .map_err(|e| e.to_string())?;
        diagram.transcript_hash = Some(asr_core::diagram::transcript_fingerprint(&transcript));
        Ok(diagram)
    })
    .await
}

#[tauri::command]
fn diagram_source_hash(app: State<App>, id: u64, source: Option<String>) -> Result<String, String> {
    let transcript = app.runner.transcript(id)?;
    let text = match source.as_deref() {
        Some("raw") => transcript.text()?,
        _ => transcript.text_for_summary()?,
    };
    Ok(asr_core::diagram::transcript_fingerprint(&text))
}

#[tauri::command]
fn load_diagram(app: State<App>, id: u64) -> Result<Option<serde_json::Value>, String> {
    app.runner.transcript(id)?.diagram()
}

#[tauri::command]
fn save_diagram(app: State<App>, id: u64, diagram: serde_json::Value) -> Result<PathBuf, String> {
    app.runner.transcript(id)?.save_diagram(&diagram)
}

#[tauri::command]
fn diagram_examples(app: State<App>) -> Vec<asr_core::diagram_examples::DiagramExample> {
    app.workspace.diagram_examples()
}

#[tauri::command]
fn update_diagram_example_domain(
    app: State<App>,
    id: String,
    domain: String,
) -> Result<(), String> {
    app.workspace.update_diagram_example_domain(&id, &domain)
}

#[tauri::command]
fn remove_diagram_example(app: State<App>, id: String) -> Result<(), String> {
    app.workspace.remove_diagram_example(&id)
}

#[tauri::command]
fn clear_diagram_examples(app: State<App>) -> Result<(), String> {
    app.workspace.save_diagram_examples(&[])
}

#[tauri::command]
fn record_diagram_export(
    app: State<App>,
    id: u64,
    initial: serde_json::Value,
    final_diagram: serde_json::Value,
    format: String,
) -> Result<(), String> {
    let transcript = app.runner.transcript(id)?;
    let text = match initial.get("source").and_then(|v| v.as_str()) {
        Some("cleaned") => transcript.text_for_summary()?,
        _ => transcript.text()?,
    };
    let domain = initial
        .get("domain")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_owned();
    app.workspace
        .record_diagram_export(&text, initial, final_diagram, domain, format)
}

#[tauri::command]
fn render_diagram(diagram: ProcessDiagram) -> Result<RenderedDiagram, String> {
    diagram_render::render_diagram(&diagram)
}

#[tauri::command]
fn export_diagram_file(path: PathBuf, bytes: Vec<u8>) -> Result<PathBuf, String> {
    std::fs::write(&path, &bytes)
        .map_err(|e| format!("không lưu được tệp xuất ({}): {e}", path.display()))?;
    Ok(path)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MeetingTemplatesView {
    enabled: bool,
    excel: Option<String>,
    docx: Option<String>,
    excel_columns: Vec<String>,
    docx_columns: Vec<String>,
}

fn meeting_templates_view(app: &App) -> MeetingTemplatesView {
    MeetingTemplatesView {
        enabled: app.workspace.templates_enabled(),
        excel: app.workspace.template_name(TemplateFormat::Excel),
        docx: app.workspace.template_name(TemplateFormat::Docx),
        excel_columns: app.workspace.template_columns(TemplateFormat::Excel),
        docx_columns: app.workspace.template_columns(TemplateFormat::Docx),
    }
}

#[tauri::command]
fn meeting_templates(app: State<App>) -> MeetingTemplatesView {
    meeting_templates_view(&app)
}

#[tauri::command]
fn set_templates_enabled(app: State<App>, enabled: bool) -> Result<MeetingTemplatesView, String> {
    app.workspace.set_templates_enabled(enabled)?;
    Ok(meeting_templates_view(&app))
}

#[tauri::command]
fn import_meeting_template(app: State<App>, path: PathBuf) -> Result<MeetingTemplatesView, String> {
    app.workspace.import_template(&path)?;
    Ok(meeting_templates_view(&app))
}

#[tauri::command]
fn reset_meeting_template(
    app: State<App>,
    kind: TemplateFormat,
) -> Result<MeetingTemplatesView, String> {
    app.workspace.reset_template(kind)?;
    Ok(meeting_templates_view(&app))
}

#[tauri::command]
fn export_note_excel(
    app: State<App>,
    rows: Vec<MeetingRow>,
    path: PathBuf,
) -> Result<PathBuf, String> {
    app.workspace.export_excel(&rows, &path)?;
    Ok(path)
}

#[tauri::command]
fn export_note_docx(
    app: State<App>,
    title: String,
    greeting: String,
    intro: String,
    rows: Vec<MeetingRow>,
    path: PathBuf,
) -> Result<PathBuf, String> {
    app.workspace
        .export_docx(&title, &greeting, &intro, &rows, &path)?;
    Ok(path)
}

#[tauri::command]
fn export_note_markdown(content: String, path: PathBuf) -> Result<PathBuf, String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Không tạo được thư mục xuất Markdown: {e}"))?;
    }
    std::fs::write(&path, content.as_bytes())
        .map_err(|e| format!("Không ghi được file Markdown: {e}"))?;
    Ok(path)
}

#[tauri::command]
async fn export_goodnotes_pdf(
    app: State<'_, App>,
    id: Option<u64>,
    options: asr_core::goodnotes_pdf::GoodnotesPdfOptions,
    path: PathBuf,
) -> Result<asr_core::goodnotes_pdf::GoodnotesPdfResult, String> {
    let (note, diagram, context_images) = if options.blank_template {
        (None, None, Vec::new())
    } else {
        let job_id = id.ok_or_else(|| "Thiếu ID bản ghi để xuất PDF Goodnotes".to_owned())?;
        let tr = app.runner.transcript(job_id)?;
        let mut imgs = Vec::new();
        if options.include_context_images
            && let Ok((_, attachments)) = app.workspace.context_store().load_ai_attachments(job_id)
        {
            for att in attachments {
                if let asr_core::ai::AiAttachment::Binary {
                    name,
                    mime_type,
                    base64,
                } = att
                    && mime_type.starts_with("image/")
                {
                    let stem = std::path::Path::new(&name)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&name)
                        .to_owned();
                    imgs.push(asr_core::goodnotes_pdf::EmbeddedImage {
                        stem,
                        data_uri: format!("data:{mime_type};base64,{base64}"),
                    });
                }
            }
        }
        (tr.note()?, tr.diagram()?, imgs)
    };
    off_thread(move || {
        asr_core::goodnotes_pdf::export_pdf(
            &options,
            note.as_ref(),
            diagram.as_ref(),
            &context_images,
            &path,
        )
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct McpClientStatus {
    id: String,
    name: String,
    config_path: String,
    installed: bool,
    asr_studio: bool,
    goodnotes: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct McpStatusView {
    server_ready: bool,
    python_path: String,
    server_path: String,
    data_dir: String,
    goodnotes_url: String,
    config_json: String,
    clients: Vec<McpClientStatus>,
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn check_json_mcp(path: &std::path::Path) -> (bool, bool, bool) {
    if !path.exists() {
        return (false, false, false);
    }
    let Ok(raw) = std::fs::read_to_string(path) else {
        return (true, false, false);
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return (true, false, false);
    };
    let servers = val.get("mcpServers").and_then(|v| v.as_object());
    let has_asr = servers.is_some_and(|m| m.contains_key("asr-studio"));
    let has_gn = servers.is_some_and(|m| m.contains_key("goodnotes"));
    (true, has_asr, has_gn)
}

fn claude_desktop_config_path(home: &std::path::Path) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata)
                .join("Claude")
                .join("claude_desktop_config.json");
        }
        return home
            .join("AppData")
            .join("Roaming")
            .join("Claude")
            .join("claude_desktop_config.json");
    }
    #[cfg(not(target_os = "windows"))]
    {
        home.join("Library")
            .join("Application Support")
            .join("Claude")
            .join("claude_desktop_config.json")
    }
}

#[tauri::command]
fn mcp_status(app: State<App>) -> McpStatusView {
    let home = home_dir();
    let mcp_dir = home.join("tools").join("asr-studio-mcp");
    #[cfg(target_os = "windows")]
    let python_path = mcp_dir.join(".venv").join("Scripts").join("python.exe");
    #[cfg(not(target_os = "windows"))]
    let python_path = mcp_dir.join(".venv").join("bin").join("python");
    let server_path = mcp_dir.join("server.py");
    let server_ready = python_path.exists() && server_path.exists();
    let data_dir = app.output_dir.display().to_string();
    let goodnotes_url = "https://claude-mcp-api.ml.goodnotes.com/mcp".to_owned();

    let config_json = serde_json::to_string_pretty(&serde_json::json!({
        "mcpServers": {
            "asr-studio": {
                "command": python_path.display().to_string(),
                "args": [server_path.display().to_string()],
                "env": { "ASR_STUDIO_DIR": data_dir }
            },
            "goodnotes": {
                "url": goodnotes_url
            }
        }
    }))
    .unwrap_or_default();

    let agy_path = home.join(".gemini").join("config").join("mcp_config.json");
    let (agy_ok, agy_asr, agy_gn) = check_json_mcp(&agy_path);

    let claude_desktop_path = claude_desktop_config_path(&home);
    let (cd_ok, cd_asr, cd_gn) = check_json_mcp(&claude_desktop_path);

    let claude_code_path = home.join(".claude.json");
    let (cc_ok, cc_asr, cc_gn) = check_json_mcp(&claude_code_path);

    let codex_path = home.join(".codex").join("config.toml");
    let codex_raw = std::fs::read_to_string(&codex_path).unwrap_or_default();
    let codex_ok = codex_path.exists();
    let codex_asr = codex_raw.contains("mcp_servers.asr-studio") || codex_raw.contains("mcp_servers.\"asr-studio\"");
    let codex_gn = codex_raw.contains("mcp_servers.goodnotes");

    McpStatusView {
        server_ready,
        python_path: python_path.display().to_string(),
        server_path: server_path.display().to_string(),
        data_dir,
        goodnotes_url,
        config_json,
        clients: vec![
            McpClientStatus {
                id: "antigravity".into(),
                name: "Antigravity".into(),
                config_path: agy_path.display().to_string(),
                installed: agy_ok,
                asr_studio: agy_asr,
                goodnotes: agy_gn,
            },
            McpClientStatus {
                id: "claude_desktop".into(),
                name: "Claude Desktop".into(),
                config_path: claude_desktop_path.display().to_string(),
                installed: cd_ok,
                asr_studio: cd_asr,
                goodnotes: cd_gn,
            },
            McpClientStatus {
                id: "claude_code".into(),
                name: "Claude Code".into(),
                config_path: claude_code_path.display().to_string(),
                installed: cc_ok,
                asr_studio: cc_asr,
                goodnotes: cc_gn,
            },
            McpClientStatus {
                id: "codex".into(),
                name: "Codex".into(),
                config_path: codex_path.display().to_string(),
                installed: codex_ok,
                asr_studio: codex_asr,
                goodnotes: codex_gn,
            },
        ],
    }
}

fn install_codex_mcp(
    home: &std::path::Path,
    python_path: &std::path::Path,
    server_path: &std::path::Path,
    data_dir: &str,
) -> Result<(), String> {
    let codex_dir = home.join(".codex");
    std::fs::create_dir_all(&codex_dir)
        .map_err(|e| format!("Không tạo được thư mục ~/.codex: {e}"))?;
    let cfg_path = codex_dir.join("config.toml");
    let mut content = std::fs::read_to_string(&cfg_path).unwrap_or_default();

    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    if !content.contains("mcp_servers.asr-studio") && !content.contains("mcp_servers.\"asr-studio\"") {
        if !content.is_empty() && !content.ends_with('\n') {
            content.push('\n');
        }
        content.push_str(&format!(
            "\n[mcp_servers.asr-studio]\ncommand = \"{}\"\nargs = [\"{}\"]\n\n[mcp_servers.asr-studio.env]\nASR_STUDIO_DIR = \"{}\"\n",
            esc(&python_path.display().to_string()),
            esc(&server_path.display().to_string()),
            esc(data_dir),
        ));
    }
    if !content.contains("mcp_servers.goodnotes") {
        if !content.is_empty() && !content.ends_with('\n') {
            content.push('\n');
        }
        content.push_str(
            "\n[mcp_servers.goodnotes]\nurl = \"https://claude-mcp-api.ml.goodnotes.com/mcp\"\n",
        );
    }
    std::fs::write(&cfg_path, content)
        .map_err(|e| format!("Không ghi được ~/.codex/config.toml: {e}"))?;
    Ok(())
}

fn install_one_mcp_client(
    home: &std::path::Path,
    python_path: &std::path::Path,
    server_path: &std::path::Path,
    data_dir: &str,
    client: &str,
) -> Result<(), String> {
    if client == "codex" {
        return install_codex_mcp(home, python_path, server_path, data_dir);
    }

    let (target_path, include_goodnotes) = match client {
        "antigravity" => (home.join(".gemini").join("config").join("mcp_config.json"), true),
        "claude_desktop" => (claude_desktop_config_path(home), false),
        "claude_code" => (home.join(".claude.json"), true),
        other => return Err(format!("Chưa hỗ trợ tự cài cho client: {other}")),
    };

    if let Some(parent) = target_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Không tạo được thư mục cấu hình: {e}"))?;
    }
    let mut root: serde_json::Value = if target_path.exists() {
        let raw = std::fs::read_to_string(&target_path)
            .map_err(|e| format!("Không đọc được file cấu hình: {e}"))?;
        serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::json!({}))
    } else {
        serde_json::json!({})
    };
    if !root.is_object() {
        root = serde_json::json!({});
    }
    let servers = root
        .as_object_mut()
        .unwrap()
        .entry("mcpServers")
        .or_insert_with(|| serde_json::json!({}));
    if !servers.is_object() {
        *servers = serde_json::json!({});
    }
    let map = servers.as_object_mut().unwrap();
    map.insert(
        "asr-studio".into(),
        serde_json::json!({
            "command": python_path.display().to_string(),
            "args": [server_path.display().to_string()],
            "env": { "ASR_STUDIO_DIR": data_dir }
        }),
    );
    if include_goodnotes {
        map.insert(
            "goodnotes".into(),
            if client == "claude_code" {
                serde_json::json!({ "type": "http", "url": "https://claude-mcp-api.ml.goodnotes.com/mcp" })
            } else {
                serde_json::json!({ "url": "https://claude-mcp-api.ml.goodnotes.com/mcp" })
            },
        );
    }
    let formatted = serde_json::to_string_pretty(&root)
        .map_err(|e| format!("Lỗi định dạng JSON: {e}"))?;
    std::fs::write(&target_path, format!("{formatted}\n"))
        .map_err(|e| format!("Không ghi được file cấu hình: {e}"))?;
    Ok(())
}

#[tauri::command]
fn install_mcp_client(app: State<App>, client: String) -> Result<McpStatusView, String> {
    let home = home_dir();
    let mcp_dir = home.join("tools").join("asr-studio-mcp");
    #[cfg(target_os = "windows")]
    let python_path = mcp_dir.join(".venv").join("Scripts").join("python.exe");
    #[cfg(not(target_os = "windows"))]
    let python_path = mcp_dir.join(".venv").join("bin").join("python");
    let server_path = mcp_dir.join("server.py");
    let data_dir = app.output_dir.display().to_string();

    if client == "all" {
        for c in ["antigravity", "claude_desktop", "claude_code", "codex"] {
            install_one_mcp_client(&home, &python_path, &server_path, &data_dir, c)?;
        }
    } else {
        install_one_mcp_client(&home, &python_path, &server_path, &data_dir, &client)?;
    }
    Ok(mcp_status(app))
}

/// Lets the page play this job's recording, and no other file.
#[tauri::command]
fn allow_job_audio(app: State<App>, id: u64) -> Result<String, String> {
    let source = app.runner.transcript(id)?.source().to_owned();
    if let Err(e) = std::fs::File::open(&source) {
        return Err(match e.kind() {
            std::io::ErrorKind::NotFound => {
                "Không tìm thấy file ghi âm gốc (file có thể đã bị xoá hoặc di chuyển).".into()
            }
            std::io::ErrorKind::PermissionDenied => {
                "Không có quyền mở file ghi âm (nếu là bản ghi từ app Ghi âm, hãy cấp quyền Truy cập toàn bộ ổ đĩa trong Cài đặt hệ thống rồi mở lại app).".into()
            }
            _ => format!("Không mở được file ghi âm: {e}"),
        });
    }
    Ok(app.audio_server.register(id, source))
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SystemInfo {
    os: &'static str,
    arch: &'static str,
    chip: String,
    ram_gb: u64,
    available_ram_gb: u64,
    cpu_cores: usize,
}

fn current_os_id() -> &'static str {
    if cfg!(target_os = "macos") {
        "mac"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    }
}

fn detect_system_info() -> &'static SystemInfo {
    static INFO: std::sync::OnceLock<SystemInfo> = std::sync::OnceLock::new();
    INFO.get_or_init(|| {
        let cpu_cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(0);
        let (chip, ram_gb) = detect_hw();
        SystemInfo {
            os: current_os_id(),
            arch: std::env::consts::ARCH,
            chip,
            ram_gb,
            available_ram_gb: 0,
            cpu_cores,
        }
    })
}

#[cfg(target_os = "macos")]
fn detect_available_ram_gb() -> u64 {
    let Ok(output) = Command::new("vm_stat").output() else {
        return 0;
    };
    let Ok(stats) = String::from_utf8(output.stdout) else {
        return 0;
    };
    let page_size = stats
        .lines()
        .next()
        .into_iter()
        .flat_map(|line| line.split(|c: char| !c.is_ascii_digit()))
        .find_map(|part| part.parse::<u64>().ok())
        .unwrap_or(0);
    if page_size == 0 {
        return 0;
    }
    let reclaimable_pages: u64 = stats
        .lines()
        .filter(|line| {
            line.starts_with("Pages free:")
                || line.starts_with("Pages inactive:")
                || line.starts_with("Pages speculative:")
        })
        .filter_map(|line| {
            line.split_once(':')
                .and_then(|(_, value)| value.trim().trim_end_matches('.').parse::<u64>().ok())
        })
        .sum();
    reclaimable_pages.saturating_mul(page_size) / 1_073_741_824
}

#[cfg(target_os = "windows")]
fn windows_memory_bytes() -> Option<(u64, u64)> {
    #[repr(C)]
    struct MemoryStatusEx {
        dw_length: u32,
        dw_memory_load: u32,
        ull_total_phys: u64,
        ull_avail_phys: u64,
        ull_total_page_file: u64,
        ull_avail_page_file: u64,
        ull_total_virtual: u64,
        ull_avail_virtual: u64,
        ull_avail_extended_virtual: u64,
    }
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
    }
    let mut status = MemoryStatusEx {
        dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
        dw_memory_load: 0,
        ull_total_phys: 0,
        ull_avail_phys: 0,
        ull_total_page_file: 0,
        ull_avail_page_file: 0,
        ull_total_virtual: 0,
        ull_avail_virtual: 0,
        ull_avail_extended_virtual: 0,
    };
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0)
        .then_some((status.ull_total_phys, status.ull_avail_phys))
}

#[cfg(target_os = "windows")]
fn detect_available_ram_gb() -> u64 {
    windows_memory_bytes()
        .map(|(_, available)| available / 1_073_741_824)
        .unwrap_or(0)
}

#[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
fn detect_available_ram_gb() -> u64 {
    std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|contents| {
            contents
                .lines()
                .find(|line| line.starts_with("MemAvailable:"))
                .and_then(|line| line.split_whitespace().nth(1))
                .and_then(|value| value.parse::<u64>().ok())
        })
        .map(|ram_kb| ram_kb / 1_048_576)
        .unwrap_or(0)
}

#[cfg(target_os = "macos")]
fn detect_hw() -> (String, u64) {
    let chip = Command::new("sysctl")
        .args(["-n", "machdep.cpu.brand_string"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_owned())
        .unwrap_or_default();
    let ram_bytes = Command::new("sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0);
    let ram_gb = (ram_bytes + 536_870_912) / 1_073_741_824;
    (chip, ram_gb)
}

#[cfg(target_os = "windows")]
fn detect_hw() -> (String, u64) {
    let ram_gb = windows_memory_bytes()
        .map(|(total, _)| (total + 536_870_912) / 1_073_741_824)
        .unwrap_or(0);
    let chip = std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_default();
    (chip, ram_gb)
}

#[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
fn detect_hw() -> (String, u64) {
    let ram_kb = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("MemTotal:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|n| n.parse::<u64>().ok())
        })
        .unwrap_or(0);
    let ram_gb = (ram_kb + 524_288) / 1_048_576;
    (String::new(), ram_gb)
}

fn min_ram_for_model(bytes: u64) -> u64 {
    if bytes <= 600_000_000 {
        4
    } else if bytes <= 2_000_000_000 {
        8
    } else {
        16
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LocalModelView {
    #[serde(flatten)]
    summary: ModelSummary,
    selected: bool,
    min_ram_gb: u64,
    compatible: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LocalModelsView {
    selected: String,
    resource_profile: ResourceProfile,
    transcription_style: TranscriptionStyle,
    system: SystemInfo,
    models: Vec<LocalModelView>,
    last_engine: Option<AsrRuntimeInfo>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LocalModelProgress {
    model_id: String,
    percent: u8,
}

fn local_models_view(app: &App) -> LocalModelsView {
    let selected = app.workspace.asr_model();
    let mut system = detect_system_info().clone();
    system.available_ram_gb = detect_available_ram_gb();
    let models = app
        .models
        .list()
        .into_iter()
        .map(|summary| {
            let min_ram_gb = min_ram_for_model(summary.bytes);
            let os_ok = summary.platforms.contains(&system.os);
            let ram_ok = system.ram_gb == 0 || system.ram_gb >= min_ram_gb;
            LocalModelView {
                selected: summary.id == selected,
                min_ram_gb,
                compatible: os_ok && ram_ok,
                summary,
            }
        })
        .collect();
    LocalModelsView {
        selected,
        resource_profile: app.workspace.resource_profile(),
        transcription_style: app.workspace.transcription_style(),
        system,
        models,
        last_engine: app
            .last_asr_runtime
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone(),
    }
}

#[tauri::command]
fn local_models(app: State<App>) -> LocalModelsView {
    local_models_view(&app)
}

#[tauri::command]
async fn discover_hf_models(
    app: State<'_, App>,
    query: String,
) -> Result<Vec<DiscoveredModel>, String> {
    let store = app.models.clone();
    off_thread(move || store.discover_hf(&query)).await
}

#[tauri::command]
fn add_custom_model(app: State<App>, model: CustomModel) -> Result<LocalModelsView, String> {
    app.models.add_custom_model(model)?;
    Ok(local_models_view(&app))
}

#[tauri::command]
fn open_hf_asr_hub() -> Result<(), String> {
    open_in_os(
        "https://huggingface.co/models?pipeline_tag=automatic-speech-recognition&sort=trending",
    )
}

#[tauri::command]
fn open_models_dir(app: State<App>) -> Result<(), String> {
    let dir = app.models.dir();
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    open_in_os(dir)
}

#[tauri::command]
async fn download_local_model(
    handle: AppHandle,
    app: State<'_, App>,
    model_id: Option<String>,
) -> Result<(), String> {
    let model_id = model_id.unwrap_or_else(|| app.workspace.asr_model());
    let store = app.models.clone();
    off_thread(move || {
        let id = model_id.clone();
        store.download(&model_id, &|percent| {
            handle
                .emit(
                    "local-model-progress",
                    LocalModelProgress {
                        model_id: id.clone(),
                        percent,
                    },
                )
                .ok();
        })
    })
    .await
}

#[tauri::command]
fn select_local_model(app: State<App>, model_id: String) -> Result<LocalModelsView, String> {
    app.models.validate_select(&model_id)?;
    app.workspace.set_asr_model(&model_id)?;
    app.runner.set_default_model(model_id);
    Ok(local_models_view(&app))
}

#[tauri::command]
fn delete_local_model(app: State<App>, model_id: String) -> Result<LocalModelsView, String> {
    app.models.delete(&model_id, &app.workspace.asr_model())?;
    Ok(local_models_view(&app))
}

#[tauri::command]
fn set_resource_profile(
    app: State<App>,
    profile: ResourceProfile,
) -> Result<LocalModelsView, String> {
    app.workspace.set_resource_profile(profile)?;
    app.runner.reload_engine();
    Ok(local_models_view(&app))
}

#[tauri::command]
fn set_transcription_style(
    app: State<App>,
    style: TranscriptionStyle,
) -> Result<LocalModelsView, String> {
    app.workspace.set_transcription_style(style)?;
    Ok(local_models_view(&app))
}

/// Keeps the machine awake while there is work, or a long job dies when the lid timer fires.
#[derive(Default)]
struct KeepAwake(Mutex<Option<Child>>);

impl KeepAwake {
    fn update(&self, busy: bool) {
        #[cfg(target_os = "macos")]
        {
            let mut child = self.0.lock().unwrap_or_else(|e| e.into_inner());
            match (busy, child.is_some()) {
                (true, false) => {
                    // -w: caffeinate exits by itself if the app dies.
                    *child = Command::new("caffeinate")
                        .args(["-i", "-w", &std::process::id().to_string()])
                        .spawn()
                        .ok();
                }
                (false, true) => {
                    if let Some(mut c) = child.take() {
                        c.kill().ok();
                        c.wait().ok();
                    }
                }
                _ => {}
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = (&self.0, busy);
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|tauri_app| {
            let handle = tauri_app.handle().clone();
            let data = tauri_app.path().app_data_dir()?;
            let data_dir = data.clone();
            let recordings_dir = data.join("recordings");
            fs::create_dir_all(&recordings_dir)?;
            let output_dir = tauri_app.path().document_dir()?.join("ASR Studio");
            // Same folder the benchmark and any earlier download used.
            let models_dir = tauri_app
                .path()
                .data_dir()?
                .join("asr-studio")
                .join("models");

            let workspace = Workspace::at(&data_dir);
            let models_store = ModelStore::new(models_dir);
            let selected_model = workspace.asr_model();
            let live_default_model = selected_model.clone();
            let awake = KeepAwake::default();
            let load_store = models_store.clone();
            let load_ws = workspace.clone();
            let last_asr_runtime = Arc::new(Mutex::new(None));
            let load_runtime = last_asr_runtime.clone();
            let runner = JobRunner::start(
                Paths {
                    data: data.clone(),
                    output: output_dir.clone(),
                },
                selected_model,
                move |model_id, language, style| {
                    let profile = load_ws.resource_profile();
                    let prompt = transcriber::transcription_prompt(
                        style,
                        transcriber::glossary_prompt(&load_ws.glossary()),
                    );
                    let engine =
                        load_store.load_with_language(model_id, profile, prompt, language)?;
                    *load_runtime.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some(AsrRuntimeInfo {
                            model_id: model_id.to_owned(),
                            backend: engine.backend_name().to_owned(),
                            threads: profile.threads(),
                        });
                    Ok(engine)
                },
                move |queue: &Queue| {
                    awake.update(queue.busy);
                    handle.emit("queue", queue).ok();
                },
            )?;
            let audio_server = AudioServer::start()?;
            tauri_app.manage(App {
                runner,
                workspace,
                models: models_store,
                output_dir,
                audio_server,
                live_recorder: Mutex::new(None),
                live_recording_type: Mutex::new(asr_core::RecordingType::Meeting),
                live_recording_language: Mutex::new("auto".into()),
                live_speaker_count: Mutex::new(Some(0)),
                live_transcription_style: Mutex::new(TranscriptionStyle::default()),
                live_recording_model: Mutex::new(live_default_model),
                live_starting: AtomicBool::new(false),
                recordings_dir,
                last_asr_runtime,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            enqueue,
            create_group,
            delete_group,
            set_job_group,
            rename_job,
            open_group_dir,
            cancel,
            start_job,
            merge_jobs,
            start_live_recording,
            stop_live_recording,
            retry,
            rerun,
            remove,
            clear_queue,
            set_paused,
            read_transcript,
            update_transcript_line,
            clean_transcript,
            local_models,
            discover_hf_models,
            add_custom_model,
            open_hf_asr_hub,
            open_models_dir,
            download_local_model,
            select_local_model,
            delete_local_model,
            set_resource_profile,
            set_transcription_style,
            list_voice_memos,
            enqueue_voice_memos,
            open_full_disk_settings,
            relaunch,
            ai_settings,
            save_ai_settings,
            set_api_key,
            delete_api_key,
            test_provider,
            list_models,
            validate_saved_model,
            probe_accessible_models,
            summary_profiles,
            set_profiles_enabled,
            select_summary_profile,
            import_summary_profile,
            delete_summary_profile,
            app_version,
            check_update,
            install_update,
            open_url,
            storage_stats,
            clear_storage,
            open_output_dir,
            get_glossary,
            save_glossary,
            import_glossary,
            export_glossary,
            summarize_job,
            get_meeting_context,
            save_meeting_context_notes,
            add_meeting_context_files,
            remove_meeting_context_file,
            preview_ai_clean,
            save_ai_clean,
            load_ai_clean,
            read_ai_cleaned,
            save_note,
            load_note,
            sync_note_glossary,
            generate_diagram,
            diagram_source_hash,
            load_diagram,
            save_diagram,
            diagram_examples,
            update_diagram_example_domain,
            remove_diagram_example,
            clear_diagram_examples,
            record_diagram_export,
            render_diagram,
            export_diagram_file,
            meeting_templates,
            set_templates_enabled,
            import_meeting_template,
            reset_meeting_template,
            export_note_excel,
            export_note_docx,
            export_note_markdown,
            export_goodnotes_pdf,
            mcp_status,
            install_mcp_client,
            allow_job_audio
        ])
        .run(tauri::generate_context!())
        .expect("không mở được cửa sổ app");
}
