//! The queue. Callers add files and watch `Job`s change; everything else lives here:
//! one job at a time, splitting long audio at silences, resuming after a crash,
//! pause, cancel, and writing the transcripts.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Instant, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::output::{candidates, save_atomic};
use crate::transcriber::{
    Control, LiveTranscriptChunk, SAMPLE_RATE, Segment, TranscribeError, Transcriber,
    TranscriptionStyle,
};
use crate::transcript::{Transcript, companion_paths};
use crate::{audio, output};

const CHUNK_S: usize = 300;
const SEARCH_S: usize = 45;
/// Only split when more than this remains, so the last piece is never tiny.
const MAX_LAST_CHUNK_S: usize = 450;
const MIN_CHUNK_S: usize = 60;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum JobState {
    Queued,
    Running {
        percent: u8,
        eta_s: Option<u64>,
        #[serde(default)]
        phase: JobPhase,
    },
    Done {
        txt: PathBuf,
        srt: PathBuf,
    },
    Failed {
        message: String,
    },
    Cancelled,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JobPhase {
    #[default]
    LoadingModel,
    PreparingAudio,
    FindingSilences,
    Transcribing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub id: u64,
    pub source: PathBuf,
    /// Names the transcript instead of the source file, whose own name may mean nothing.
    #[serde(default)]
    pub title: Option<String>,
    /// True when the title was explicitly chosen by the user.
    #[serde(default, rename = "titleCustomized")]
    pub title_customized: bool,
    /// Local transcription model pinned to this job so resuming never mixes chunks across models.
    #[serde(default)]
    pub model: Option<String>,
    /// Optional user group / subfolder name under the output directory.
    #[serde(default)]
    pub group: Option<String>,
    /// Summary preset chosen when a live recording was created.
    #[serde(default)]
    pub recording_type: Option<RecordingType>,
    /// Language hint used by transcription for this job (`auto`, `vi`, or `en`).
    #[serde(default)]
    pub language: Option<String>,
    /// `None` disables diarization, `Some(0)` chooses the speaker count automatically.
    #[serde(default)]
    pub speaker_count: Option<u8>,
    #[serde(default)]
    pub transcription_style: TranscriptionStyle,
    /// Original files and decoded durations retained for the queue's merged-job detail.
    #[serde(
        default,
        rename = "mergedSources",
        alias = "merge_sources",
        alias = "mergeSources",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub merged_sources: Vec<MergedSource>,
    pub state: JobState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergedSource {
    pub name: String,
    #[serde(default, alias = "duration_ms")]
    pub duration_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none", alias = "duration_s")]
    pub duration_s: Option<u64>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RecordingType {
    #[default]
    Meeting,
    Interview,
    SelfNote,
    Lecture,
}

/// What a watcher sees after every change.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Queue<'a> {
    pub jobs: &'a [Job],
    pub groups: &'a [String],
    pub paused: bool,
    /// Work is waiting or running and the queue isn't paused: keep the machine awake.
    pub busy: bool,
}

impl<'a> Queue<'a> {
    fn of(state: &'a State) -> Self {
        Queue {
            jobs: &state.jobs,
            groups: &state.groups,
            paused: state.paused,
            busy: !state.paused && state.jobs.iter().any(|j| j.state.is_active()),
        }
    }
}

impl JobState {
    /// Queued or running: work that is still to be done.
    pub fn is_active(&self) -> bool {
        matches!(self, JobState::Queued | JobState::Running { .. })
    }
}

/// Why a file was not added.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Rejected {
    #[error("file này đang chờ hoặc đang chạy (việc số {0})")]
    AlreadyQueued(u64),
    #[error("không đọc được định dạng file này")]
    Unsupported,
}

#[derive(Debug, Clone)]
pub struct Paths {
    /// App-private: the job list and checkpoints.
    pub data: PathBuf,
    /// Where transcripts land.
    pub output: PathBuf,
}

/// Finished chunks of one job, so a crash or a restart loses at most one chunk.
#[derive(Serialize, Deserialize)]
struct Checkpoint {
    fingerprint: String,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    transcription_style: TranscriptionStyle,
    chunks: Vec<(usize, usize)>,
    done: Vec<Vec<Segment>>,
}

#[derive(Serialize, Deserialize)]
struct LivePreviewCache {
    fingerprint: String,
    model: String,
    language: Option<String>,
    transcription_style: TranscriptionStyle,
    duration_ms: u64,
    chunks: Vec<LiveTranscriptChunk>,
}

struct State {
    jobs: Vec<Job>,
    groups: Vec<String>,
    paused: bool,
    next_id: u64,
    default_model: String,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    /// Interrupts the chunk being transcribed, for pause or for cancelling the current job.
    interrupt: Arc<AtomicBool>,
    engine_revision: AtomicU64,
    current: Mutex<Option<u64>>,
    /// A direct start runs exactly one queued job before pausing again.
    single_job: AtomicBool,
    paths: Paths,
    on_change: Box<dyn Fn(&Queue) + Send + Sync>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Saves the job & group lists and tells the watcher.
    fn publish(&self, state: &State) {
        let saved = save_atomic(
            &self.paths.data.join("jobs.json"),
            &serde_json::to_vec(&state.jobs).unwrap_or_default(),
        );
        if let Err(e) = saved {
            eprintln!("không lưu được danh sách việc: {e}");
        }
        let saved_groups = save_atomic(
            &self.paths.data.join("groups.json"),
            &serde_json::to_vec(&state.groups).unwrap_or_default(),
        );
        if let Err(e) = saved_groups {
            eprintln!("không lưu được danh sách nhóm: {e}");
        }
        self.notify(state);
    }

    /// Tells the watcher without saving. For progress ticks: a running job is queued again
    /// on restart, so its percentage on disk is never read.
    fn notify(&self, state: &State) {
        (self.on_change)(&Queue::of(state));
    }

    fn set_state(&self, id: u64, new: JobState) {
        let mut state = self.lock();
        if let Some(job) = state.jobs.iter_mut().find(|j| j.id == id) {
            job.state = new;
        }
        self.publish(&state);
    }

    fn set_running_phase(&self, id: u64, phase: JobPhase) {
        let mut state = self.lock();
        if let Some(job) = state.jobs.iter_mut().find(|j| j.id == id)
            && let JobState::Running { phase: current, .. } = &mut job.state
            && *current != phase
        {
            *current = phase;
            self.publish(&state);
        }
    }

    fn work_dir(&self, id: u64) -> PathBuf {
        self.paths.data.join("work").join(id.to_string())
    }
}

#[derive(Clone)]
pub struct JobRunner {
    shared: Arc<Shared>,
}

impl JobRunner {
    /// Reloads earlier jobs and starts the worker. Jobs that were running when the app last
    /// closed are queued again. `load` runs when a job needs an engine (identified by model ID)
    /// and a different model or none is loaded: the engine is dropped whenever the queue runs
    /// empty, and a failed load is retried on the next job. `on_change` runs with the queue
    /// locked, so it must be quick and must not call back into this runner.
    pub fn start<L, C>(
        paths: Paths,
        default_model: String,
        load: L,
        on_change: C,
    ) -> std::io::Result<Self>
    where
        L: Fn(
                &str,
                Option<&str>,
                TranscriptionStyle,
            ) -> Result<Box<dyn Transcriber>, TranscribeError>
            + Send
            + 'static,
        C: Fn(&Queue) + Send + Sync + 'static,
    {
        fs::create_dir_all(&paths.data)?;
        fs::create_dir_all(&paths.output)?;
        let mut jobs: Vec<Job> = fs::read(paths.data.join("jobs.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut groups: Vec<String> = fs::read(paths.data.join("groups.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        for job in &mut jobs {
            // Older app versions did not store this flag. Preserve title overrides already
            // present in the queue instead of replacing them with an automatic clean suffix.
            if !job.title_customized
                && job.merged_sources.is_empty()
                && job.title.as_ref().is_some_and(|title| {
                    let source_name = job
                        .source
                        .file_stem()
                        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
                    title != &source_name
                })
            {
                job.title_customized = true;
            }
            if matches!(job.state, JobState::Running { .. }) {
                job.state = JobState::Queued;
            }
            if let Some(ref g) = job.group
                && !groups.contains(g)
            {
                groups.push(g.clone());
            }
        }
        let mut next_id = jobs.iter().map(|j| j.id + 1).max().unwrap_or(1);
        discover_external_outputs(&paths.output, &mut jobs, &mut groups, &mut next_id);
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                jobs,
                groups,
                // New and recovered jobs wait for an explicit user action.
                paused: true,
                next_id,
                default_model,
            }),
            wake: Condvar::new(),
            interrupt: Arc::default(),
            engine_revision: AtomicU64::new(0),
            current: Mutex::default(),
            single_job: AtomicBool::new(false),
            paths,
            on_change: Box::new(on_change),
        });
        let worker = shared.clone();
        thread::spawn(move || run_worker(&worker, load));
        Ok(Self { shared })
    }

    pub fn default_model(&self) -> String {
        self.shared.lock().default_model.clone()
    }

    /// Sets the model used for newly enqueued jobs. Existing jobs keep their own pinned model.
    pub fn set_default_model(&self, model_id: String) {
        self.shared.lock().default_model = model_id;
    }

    /// Reloads the engine before the next queued job so changed resource settings take effect.
    pub fn reload_engine(&self) {
        self.shared.engine_revision.fetch_add(1, Ordering::Release);
        self.shared.wake.notify_one();
    }

    pub fn jobs(&self) -> Vec<Job> {
        self.shared.lock().jobs.clone()
    }

    /// Changes the title shown for a recording and used for its transcript output.
    pub fn rename_job(&self, id: u64, title: &str) -> Result<(), String> {
        let title = title.trim();
        if title.is_empty() {
            return Err("tên bản ghi không được để trống".into());
        }
        let mut state = self.shared.lock();
        let Some(job) = state.jobs.iter_mut().find(|job| job.id == id) else {
            return Err("không tìm thấy bản ghi này".into());
        };
        job.title = Some(title.to_owned());
        job.title_customized = true;
        self.shared.publish(&state);
        Ok(())
    }

    /// Marks the transcript as cleaned while preserving a title set by the user.
    pub fn mark_job_cleaned(&self, id: u64) -> Result<String, String> {
        let mut state = self.shared.lock();
        let Some(job) = state.jobs.iter_mut().find(|job| job.id == id) else {
            return Err("không tìm thấy bản ghi này".into());
        };
        if !job.title_customized {
            let base = job.title.clone().unwrap_or_else(|| {
                job.source
                    .file_stem()
                    .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
            });
            let suffix = " (Đã làm sạch)";
            if !base.ends_with(suffix) {
                job.title = Some(format!("{base}{suffix}"));
            }
        }
        let title = job.title.clone().unwrap_or_else(|| {
            job.source
                .file_stem()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
        });
        self.shared.publish(&state);
        Ok(title)
    }

    pub fn groups(&self) -> Vec<String> {
        self.shared.lock().groups.clone()
    }

    /// Creates a named group in the sidebar and its matching folder inside `paths.output`.
    pub fn create_group(&self, name: &str) -> Result<String, String> {
        let clean = sanitize_group_name(name)?;
        let dir = self.shared.paths.output.join(&clean);
        fs::create_dir_all(&dir).map_err(|e| format!("không tạo được thư mục nhóm: {e}"))?;
        let mut state = self.shared.lock();
        if !state.groups.contains(&clean) {
            state.groups.push(clean.clone());
            self.shared.publish(&state);
        }
        Ok(clean)
    }

    /// Returns the output folder path for a group, creating it if needed.
    pub fn group_dir(&self, name: &str) -> Result<PathBuf, String> {
        let clean = sanitize_group_name(name)?;
        let dir = self.shared.paths.output.join(&clean);
        fs::create_dir_all(&dir).map_err(|e| format!("không mở được thư mục nhóm: {e}"))?;
        Ok(dir)
    }

    /// Removes a group, moving any finished transcripts back to the root output folder.
    /// Non-empty folders are never force-deleted.
    pub fn delete_group(&self, name: &str) -> Result<(), String> {
        let mut state = self.shared.lock();
        let root_out = self.shared.paths.output.clone();
        let mut move_error = None;
        for job in &mut state.jobs {
            if job.group.as_deref() == Some(name) {
                if let JobState::Done { txt, srt } = &job.state
                    && txt.parent() != Some(root_out.as_path())
                {
                    match move_done_outputs(txt, srt, &root_out) {
                        Ok((txt, srt)) => job.state = JobState::Done { txt, srt },
                        Err(error) => {
                            move_error = Some(error);
                            break;
                        }
                    }
                }
                job.group = None;
            }
        }
        if let Some(error) = move_error {
            self.shared.publish(&state);
            return Err(error);
        }
        state.groups.retain(|g| g != name);
        fs::remove_dir(root_out.join(name)).ok();
        self.shared.publish(&state);
        Ok(())
    }

    /// Assigns (or unassigns) a job's group, creating the group folder and moving finished
    /// output files into that folder so disk layout stays in sync with the sidebar.
    pub fn set_job_group(&self, id: u64, group: Option<String>) -> Result<(), String> {
        let clean = match group.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(raw) => Some(sanitize_group_name(raw)?),
            None => None,
        };
        let target_dir = match &clean {
            Some(g) => self.shared.paths.output.join(g),
            None => self.shared.paths.output.clone(),
        };
        fs::create_dir_all(&target_dir).map_err(|e| format!("không tạo được thư mục nhóm: {e}"))?;

        let mut state = self.shared.lock();
        let Some(job) = state.jobs.iter_mut().find(|j| j.id == id) else {
            return Err("không tìm thấy bản ghi này".into());
        };
        if let JobState::Done { txt, srt } = &job.state
            && txt.parent() != Some(target_dir.as_path())
        {
            let (new_txt, new_srt) = move_done_outputs(txt, srt, &target_dir)?;
            job.state = JobState::Done {
                txt: new_txt,
                srt: new_srt,
            };
        }
        job.group = clean.clone();
        if let Some(group) = clean
            && !state.groups.contains(&group)
        {
            state.groups.push(group);
        }
        self.shared.publish(&state);
        Ok(())
    }

    pub fn is_paused(&self) -> bool {
        self.shared.lock().paused
    }

    pub fn is_busy(&self) -> bool {
        Queue::of(&self.shared.lock()).busy
    }

    /// Starts one queued job next, preserving the rest of the queue behind it.
    pub fn start_job(&self, id: u64) -> Result<(), String> {
        let mut state = self.shared.lock();
        if self
            .shared
            .current
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
        {
            return Err("đang chép lời file khác; hãy chờ hoàn tất rồi bắt đầu file này".into());
        }
        let Some(index) = state.jobs.iter().position(|job| job.id == id) else {
            return Err("không tìm thấy bản ghi trong hàng chờ".into());
        };
        if state.jobs[index].state != JobState::Queued {
            return Err("bản ghi này không còn ở trạng thái chờ".into());
        }
        let job = state.jobs.remove(index);
        let next = state
            .jobs
            .iter()
            .position(|j| j.state == JobState::Queued)
            .unwrap_or(0);
        state.jobs.insert(next, job);
        state.paused = false;
        self.shared.single_job.store(true, Ordering::Release);
        self.shared.interrupt.store(false, Ordering::Relaxed);
        self.shared.publish(&state);
        self.shared.wake.notify_all();
        Ok(())
    }

    /// Creates a new retained WAV from two to five non-running source jobs and queues it.
    pub fn merge_sources(&self, ids: Vec<u64>) -> Result<u64, String> {
        if !(2..=5).contains(&ids.len()) {
            return Err("chọn từ 2 đến 5 bản ghi để ghép".into());
        }
        let mut unique_ids = std::collections::HashSet::with_capacity(ids.len());
        if ids.iter().any(|id| !unique_ids.insert(*id)) {
            return Err("không chọn trùng bản ghi để ghép".into());
        }
        let (sources, title, transcription_style, source_groups) = {
            let state = self.shared.lock();
            let mut selected = Vec::with_capacity(ids.len());
            let mut titles = Vec::with_capacity(ids.len());
            let mut source_groups = Vec::with_capacity(ids.len());
            for id in &ids {
                let job = state
                    .jobs
                    .iter()
                    .find(|job| job.id == *id)
                    .ok_or_else(|| "không tìm thấy bản ghi được chọn".to_owned())?;
                if matches!(job.state, JobState::Running { .. }) {
                    return Err("hãy dừng chép lời trước khi ghép file".into());
                }
                if !job.source.is_file() {
                    return Err(format!(
                        "không tìm thấy file nguồn: {}",
                        job.source.display()
                    ));
                }
                selected.push(job.source.clone());
                titles.push(job.title.clone().unwrap_or_else(|| {
                    job.source
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                }));
                let display_name = job
                    .source
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                source_groups.push((
                    display_name,
                    (!job.merged_sources.is_empty()).then(|| job.merged_sources.clone()),
                ));
            }
            let title = titles.join(" + ");
            let style = state
                .jobs
                .iter()
                .find(|job| job.id == ids[0])
                .map(|job| job.transcription_style)
                .unwrap_or_default();
            (selected, title, style, source_groups)
        };
        let merged_dir = self.shared.paths.data.join("merged");
        fs::create_dir_all(&merged_dir)
            .map_err(|e| format!("không tạo được thư mục audio ghép: {e}"))?;
        let stamp = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let merged_path = merged_dir.join(format!("merged-{stamp}.wav"));
        let durations_ms = audio::merge_to_wav(&sources, &merged_path)?;
        let merged_sources = source_groups
            .into_iter()
            .zip(durations_ms)
            .flat_map(|((name, nested), duration_ms)| {
                nested.unwrap_or_else(|| {
                    vec![MergedSource {
                        name,
                        duration_ms,
                        duration_s: None,
                    }]
                })
            })
            .collect();
        let mut state = self.shared.lock();
        let still_available = ids.iter().all(|id| {
            state
                .jobs
                .iter()
                .find(|job| job.id == *id)
                .is_some_and(|job| {
                    !matches!(job.state, JobState::Running { .. }) && job.source.is_file()
                })
        });
        if !still_available {
            fs::remove_file(&merged_path).ok();
            return Err("một file đã bắt đầu chép lời; hãy dừng rồi thử ghép lại".into());
        }
        let id = state.next_id;
        state.next_id += 1;
        let model = Some(state.default_model.clone());
        state.jobs.push(Job {
            id,
            source: merged_path,
            title: Some(title),
            title_customized: false,
            model,
            group: None,
            recording_type: None,
            language: None,
            speaker_count: None,
            transcription_style,
            merged_sources,
            state: JobState::Queued,
        });
        state.paused = true;
        self.shared.interrupt.store(true, Ordering::Relaxed);
        self.shared.publish(&state);
        self.shared.wake.notify_all();
        Ok(id)
    }

    pub fn enqueue(&self, source: PathBuf) -> Result<u64, Rejected> {
        self.enqueue_titled(source, None)
    }

    /// Refuses a file whose format can't be read, and a file that is already waiting or
    /// running. A finished, failed or cancelled file may be added again.
    pub fn enqueue_titled(&self, source: PathBuf, title: Option<String>) -> Result<u64, Rejected> {
        self.enqueue_in_group(source, title, None)
    }

    pub fn enqueue_titled_with_style(
        &self,
        source: PathBuf,
        title: Option<String>,
        transcription_style: TranscriptionStyle,
    ) -> Result<u64, Rejected> {
        self.enqueue_in_group_with_style(source, title, None, transcription_style)
    }

    pub fn enqueue_recording(
        &self,
        source: PathBuf,
        title: Option<String>,
        kind: RecordingType,
        language: Option<String>,
        speaker_count: Option<u8>,
        transcription_style: TranscriptionStyle,
    ) -> Result<u64, Rejected> {
        let id = self.enqueue_titled_with_style(source, title, transcription_style)?;
        let mut state = self.shared.lock();
        if let Some(job) = state.jobs.iter_mut().find(|job| job.id == id) {
            job.recording_type = Some(kind);
            job.language = language;
            job.speaker_count = speaker_count;
        }
        self.shared.publish(&state);
        Ok(id)
    }

    /// Reuses the chunks captured by the live preview and retries only failed windows.
    pub fn enqueue_recording_with_preview(
        &self,
        source: PathBuf,
        title: Option<String>,
        kind: RecordingType,
        language: Option<String>,
        speaker_count: Option<u8>,
        transcription_style: TranscriptionStyle,
        model: String,
        duration_ms: u64,
        chunks: Vec<LiveTranscriptChunk>,
    ) -> Result<u64, String> {
        let id = self
            .enqueue_recording(
                source.clone(),
                title,
                kind,
                language.clone(),
                speaker_count,
                transcription_style,
            )
            .map_err(|e| e.to_string())?;
        let result = (|| {
            let cache = LivePreviewCache {
                fingerprint: fingerprint(&source)?,
                model: model.clone(),
                language,
                transcription_style,
                duration_ms,
                chunks,
            };
            let work = self.shared.work_dir(id);
            fs::create_dir_all(&work).map_err(|e| e.to_string())?;
            save_atomic(
                &work.join("live-preview.json"),
                &serde_json::to_vec(&cache).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            let mut state = self.shared.lock();
            if let Some(job) = state.jobs.iter_mut().find(|job| job.id == id) {
                job.model = Some(model);
            }
            self.shared.publish(&state);
            Ok(id)
        })();
        if result.is_err() {
            self.remove(id);
        }
        result
    }

    /// Writes a complete live transcript directly, without running the full audio through ASR again.
    pub fn complete_recording_with_preview(
        &self,
        source: PathBuf,
        title: Option<String>,
        kind: RecordingType,
        language: Option<String>,
        speaker_count: Option<u8>,
        transcription_style: TranscriptionStyle,
        model: String,
        segments: Vec<Segment>,
    ) -> Result<u64, String> {
        let id = self
            .enqueue_recording(
                source,
                title,
                kind,
                language,
                speaker_count,
                transcription_style,
            )
            .map_err(|e| e.to_string())?;
        let job = {
            let mut state = self.shared.lock();
            let job = state
                .jobs
                .iter_mut()
                .find(|job| job.id == id)
                .expect("new job exists");
            job.model = Some(model);
            job.clone()
        };
        let result = write_job_outputs(&self.shared, &job, segments);
        match result {
            Ok(done) => {
                self.shared.set_state(id, done);
                Ok(id)
            }
            Err(error) => {
                self.shared.set_state(
                    id,
                    JobState::Failed {
                        message: error.clone(),
                    },
                );
                Err(error)
            }
        }
    }

    pub fn enqueue_in_group(
        &self,
        source: PathBuf,
        title: Option<String>,
        group: Option<String>,
    ) -> Result<u64, Rejected> {
        self.enqueue_in_group_with_style(source, title, group, TranscriptionStyle::default())
    }

    pub fn enqueue_in_group_with_style(
        &self,
        source: PathBuf,
        title: Option<String>,
        group: Option<String>,
        transcription_style: TranscriptionStyle,
    ) -> Result<u64, Rejected> {
        if !audio::is_supported(&source) {
            return Err(Rejected::Unsupported);
        }
        let clean_group = group.as_deref().and_then(|g| sanitize_group_name(g).ok());
        if let Some(ref g) = clean_group {
            fs::create_dir_all(self.shared.paths.output.join(g)).ok();
        }
        let mut state = self.shared.lock();
        if let Some(job) = state
            .jobs
            .iter()
            .find(|j| j.source == source && j.state.is_active())
        {
            return Err(Rejected::AlreadyQueued(job.id));
        }
        if let Some(ref g) = clean_group
            && !state.groups.contains(g)
        {
            state.groups.push(g.clone());
        }
        let id = state.next_id;
        state.next_id += 1;
        let model = Some(state.default_model.clone());
        state.jobs.push(Job {
            id,
            source,
            title,
            title_customized: false,
            model,
            group: clean_group,
            recording_type: None,
            language: None,
            speaker_count: None,
            transcription_style,
            merged_sources: Vec::new(),
            state: JobState::Queued,
        });
        // Each upload requires an explicit start, even if a previous batch was running.
        state.paused = true;
        self.shared.interrupt.store(true, Ordering::Relaxed);
        self.shared.publish(&state);
        self.shared.wake.notify_all();
        Ok(id)
    }

    /// Imports a plain text or markdown file directly as a finished transcript (bypassing Whisper)
    /// so the user can immediately run AI Clean, Diagram, Meeting Note, and Goodnotes PDF export.
    pub fn import_text_in_group(
        &self,
        source: PathBuf,
        title: Option<String>,
        group: Option<String>,
    ) -> Result<u64, String> {
        if !is_text_import(&source) {
            return Err("Chỉ hỗ trợ file .txt hoặc .md".into());
        }
        let raw = fs::read_to_string(&source)
            .map_err(|e| format!("Không đọc được file văn bản: {e}"))?;
        let segments = text_to_segments(&raw);
        if segments.is_empty() {
            return Err("File văn bản trống".into());
        }
        let clean_group = group.as_deref().and_then(|g| sanitize_group_name(g).ok());
        let out_dir = match &clean_group {
            Some(g) => self.shared.paths.output.join(g),
            None => self.shared.paths.output.clone(),
        };
        fs::create_dir_all(&out_dir)
            .map_err(|e| format!("Không tạo được thư mục đầu ra: {e}"))?;

        let mut state = self.shared.lock();
        if let Some(ref g) = clean_group
            && !state.groups.contains(g)
        {
            state.groups.push(g.clone());
        }
        let id = state.next_id;
        state.next_id += 1;
        let draft_job = Job {
            id,
            source: source.clone(),
            title: title.clone(),
            title_customized: title.is_some(),
            model: Some("text-import".into()),
            group: clean_group.clone(),
            recording_type: None,
            language: None,
            speaker_count: None,
            transcription_style: TranscriptionStyle::default(),
            merged_sources: Vec::new(),
            state: JobState::Queued,
        };
        let stem = output_name(&draft_job);
        let (txt, srt) = write_outputs(&out_dir, &stem, &segments)
            .map_err(|e| format!("Không ghi được file bản chép: {e}"))?;

        let mut job = draft_job;
        job.state = JobState::Done { txt, srt };
        state.jobs.push(job);
        self.shared.publish(&state);
        Ok(id)
    }

    /// The transcript of a finished job.
    pub fn transcript(&self, id: u64) -> Result<Transcript, String> {
        self.shared
            .lock()
            .jobs
            .iter()
            .find_map(|j| match &j.state {
                JobState::Done { txt, .. } if j.id == id => {
                    Some(Transcript::new(txt.clone(), j.source.clone()))
                }
                _ => None,
            })
            .ok_or_else(|| "bản chép lời này không còn trong danh sách".to_owned())
    }

    /// Takes effect at once: the chunk in progress stops and is redone on resume.
    pub fn set_paused(&self, paused: bool) {
        let mut state = self.shared.lock();
        state.paused = paused;
        if !paused {
            self.shared.single_job.store(false, Ordering::Release);
        }
        self.shared.interrupt.store(paused, Ordering::Relaxed);
        self.shared.publish(&state);
        self.shared.wake.notify_all();
    }

    /// Stops a queued or running job and forgets its progress.
    pub fn cancel(&self, id: u64) {
        let mut state = self.shared.lock();
        let Some(job) = state.jobs.iter_mut().find(|j| j.id == id) else {
            return;
        };
        if !matches!(job.state, JobState::Queued | JobState::Running { .. }) {
            return;
        }
        job.state = JobState::Cancelled;
        if *self
            .shared
            .current
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            == Some(id)
        {
            self.shared.interrupt.store(true, Ordering::Relaxed);
        } else {
            fs::remove_dir_all(self.shared.work_dir(id)).ok();
        }
        self.shared.publish(&state);
        self.shared.wake.notify_all();
    }

    /// Queues a failed or cancelled job again. A failed job keeps its finished chunks.
    pub fn retry(&self, id: u64) {
        let mut state = self.shared.lock();
        if let Some(job) = state.jobs.iter_mut().find(|j| j.id == id)
            && matches!(job.state, JobState::Failed { .. } | JobState::Cancelled)
        {
            job.state = JobState::Queued;
            self.shared.publish(&state);
            self.shared.wake.notify_all();
        }
    }

    /// Enqueues a fresh job for the same recording using the current default model,
    /// keeping the previous job and its transcript files intact for comparison.
    pub fn rerun(&self, id: u64) -> Result<u64, Rejected> {
        let (
            source,
            title,
            title_customized,
            group,
            recording_type,
            language,
            speaker_count,
            transcription_style,
        ) = {
            let state = self.shared.lock();
            let Some(job) = state.jobs.iter().find(|j| j.id == id) else {
                return Err(Rejected::Unsupported);
            };
            (
                job.source.clone(),
                job.title.clone(),
                job.title_customized,
                job.group.clone(),
                job.recording_type,
                job.language.clone(),
                job.speaker_count,
                job.transcription_style,
            )
        };
        let new_id = self.enqueue_in_group_with_style(source, title, group, transcription_style)?;
        let mut state = self.shared.lock();
        if let Some(job) = state.jobs.iter_mut().find(|j| j.id == new_id) {
            job.title_customized = title_customized;
            job.recording_type = recording_type;
            job.language = language;
            job.speaker_count = speaker_count;
        }
        self.shared.publish(&state);
        Ok(new_id)
    }

    /// Removes a job that isn't running from the list. Transcripts stay on disk.
    pub fn remove(&self, id: u64) {
        let mut state = self.shared.lock();
        let before = state.jobs.len();
        state
            .jobs
            .retain(|j| j.id != id || matches!(j.state, JobState::Running { .. }));
        if state.jobs.len() != before {
            fs::remove_dir_all(self.shared.work_dir(id)).ok();
            self.shared.publish(&state);
        }
    }

    /// Removes every non-running job in a single lock + publish cycle and returns their IDs.
    pub fn clear_removable(&self) -> Vec<u64> {
        let mut state = self.shared.lock();
        let mut removed = Vec::new();
        state.jobs.retain(|j| {
            if matches!(j.state, JobState::Running { .. }) {
                true
            } else {
                removed.push(j.id);
                false
            }
        });
        if !removed.is_empty() {
            for &id in &removed {
                fs::remove_dir_all(self.shared.work_dir(id)).ok();
            }
            self.shared.publish(&state);
        }
        removed
    }
}

fn run_worker<L>(shared: &Arc<Shared>, load: L)
where
    L: Fn(&str, Option<&str>, TranscriptionStyle) -> Result<Box<dyn Transcriber>, TranscribeError>,
{
    let mut loaded: Option<(
        String,
        Option<String>,
        TranscriptionStyle,
        u64,
        Box<dyn Transcriber>,
    )> = None;
    loop {
        let job = {
            let mut state = shared.lock();
            loop {
                let next = state.jobs.iter().find(|j| j.state == JobState::Queued);
                match next.cloned() {
                    Some(job) if !state.paused => {
                        *shared.current.lock().unwrap_or_else(|e| e.into_inner()) = Some(job.id);
                        if let Some(current) = state.jobs.iter_mut().find(|j| j.id == job.id) {
                            current.state = JobState::Running {
                                percent: 0,
                                eta_s: None,
                                phase: JobPhase::LoadingModel,
                            };
                        }
                        shared.publish(&state);
                        break job;
                    }
                    // A paused queue must not keep a large ASR engine resident while idle.
                    Some(_) => loaded = None,
                    // The model takes about 1.8 GB and reloads in about a second, so
                    // an idle app shouldn't hold on to it. A paused queue keeps it.
                    None => loaded = None,
                }
                state = shared.wake.wait(state).unwrap_or_else(|e| e.into_inner());
            }
        };
        let job_model = job
            .model
            .as_deref()
            .unwrap_or(crate::models::DEFAULT_MODEL_ID);
        let job_language = job.language.clone();
        let job_style = job.transcription_style;
        let revision = shared.engine_revision.load(Ordering::Acquire);
        if loaded
            .as_ref()
            .is_some_and(|(id, language, style, loaded_revision, _)| {
                id != job_model
                    || *language != job_language
                    || *style != job_style
                    || *loaded_revision != revision
            })
        {
            loaded = None;
        }
        let outcome = match &loaded {
            Some(_) => Ok(()),
            None => load(job_model, job_language.as_deref(), job_style)
                .map(|e| {
                    loaded = Some((job_model.to_owned(), job_language, job_style, revision, e))
                })
                .map_err(|e| e.to_string()),
        }
        .and_then(|()| {
            shared.set_running_phase(job.id, JobPhase::PreparingAudio);
            process(
                shared,
                loaded.as_ref().expect("loaded above").4.as_ref(),
                &job,
                job_model,
            )
        });
        finish_current(shared);
        match outcome {
            Ok(done) => shared.set_state(job.id, done),
            Err(_) if is_cancelled(shared, job.id) => {}
            Err(message) => shared.set_state(job.id, JobState::Failed { message }),
        }
        let mut state = shared.lock();
        if shared.single_job.swap(false, Ordering::AcqRel) {
            state.paused = true;
            shared.publish(&state);
        }
        if !state.jobs.iter().any(|job| job.state == JobState::Queued) {
            state.paused = true;
            shared.publish(&state);
        }
    }
}

fn finish_current(shared: &Shared) {
    *shared.current.lock().unwrap_or_else(|e| e.into_inner()) = None;
    // Only a pause may stay interrupting across jobs.
    let paused = shared.lock().paused;
    shared.interrupt.store(paused, Ordering::Relaxed);
}

fn is_cancelled(shared: &Shared, id: u64) -> bool {
    shared
        .lock()
        .jobs
        .iter()
        .find(|j| j.id == id)
        .is_none_or(|j| j.state == JobState::Cancelled)
}

fn process(
    shared: &Arc<Shared>,
    engine: &dyn Transcriber,
    job: &Job,
    job_model: &str,
) -> Result<JobState, String> {
    let fingerprint = fingerprint(&job.source)?;
    let work = shared.work_dir(job.id);
    fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    if let Some(cache) = load_live_preview(&work, &fingerprint, job, job_model) {
        return process_live_preview(shared, engine, job, cache);
    }
    let checkpoint_path = work.join("checkpoint.json");
    let pcm_path = work.join("audio_16k.pcm");

    let saved_checkpoint = fs::read(&checkpoint_path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Checkpoint>(&b).ok())
        .filter(|c| {
            c.fingerprint == fingerprint
                && c.model
                    .as_deref()
                    .unwrap_or(crate::models::DEFAULT_MODEL_ID)
                    == job_model
                && c.transcription_style == job.transcription_style
        });

    // Reuse cached 16 kHz PCM16 on resume so pausing/restarting skips re-decoding long files.
    let pcm = match (
        saved_checkpoint.as_ref(),
        audio::Pcm16File::open_existing(&pcm_path),
    ) {
        (Some(cp), Some(existing))
            if cp.chunks.last().map(|&(_, end)| end) == Some(existing.len()) =>
        {
            existing
        }
        _ => audio::decode_to_pcm16(&job.source, &pcm_path)?,
    };

    let mut checkpoint = match saved_checkpoint {
        Some(cp) if cp.chunks.last().map(|&(_, end)| end) == Some(pcm.len()) => cp,
        _ => {
            shared.set_running_phase(job.id, JobPhase::FindingSilences);
            Checkpoint {
                fingerprint,
                model: Some(job_model.to_owned()),
                transcription_style: job.transcription_style,
                chunks: plan_chunks(&pcm.silence_ends()?, pcm.len()),
                done: Vec::new(),
            }
        }
    };

    let total = pcm.len().max(1);
    let started = Instant::now();
    let resumed: usize = checkpoint.chunks[..checkpoint.done.len()]
        .iter()
        .map(|(s, e)| e - s)
        .sum();
    let progress_of = {
        let chunks = checkpoint.chunks.clone();
        move |index: usize, percent: u8| {
            let before: usize = chunks[..index].iter().map(|(s, e)| e - s).sum();
            before + (chunks[index].1 - chunks[index].0) * percent as usize / 100
        }
    };

    while checkpoint.done.len() < checkpoint.chunks.len() {
        if is_cancelled(shared, job.id) {
            fs::remove_dir_all(&work).ok();
            return Ok(JobState::Cancelled);
        }
        wait_while_paused(shared);
        // Whatever interrupted the last attempt has been dealt with above.
        shared.interrupt.store(false, Ordering::Relaxed);
        let index = checkpoint.done.len();
        shared.set_running_phase(job.id, JobPhase::Transcribing);
        let (start, end) = checkpoint.chunks[index];
        let chunk_samples = pcm.read_range(start, end)?;
        let control = Control {
            cancel: shared.interrupt.clone(),
            on_progress: {
                let progress_of = progress_of.clone();
                let report = report_progress(shared.clone(), job.id, total, resumed, started);
                Arc::new(move |p| report(progress_of(index, p)))
            },
        };
        match engine.transcribe(&chunk_samples, &control) {
            Ok(mut segments) => {
                let offset = (start * 1000 / SAMPLE_RATE) as u64;
                for s in &mut segments {
                    s.start_ms += offset;
                    s.end_ms += offset;
                }
                checkpoint.done.push(segments);
                save_atomic(
                    &checkpoint_path,
                    &serde_json::to_vec(&checkpoint).map_err(|e| e.to_string())?,
                )
                .map_err(|e| format!("không lưu được tiến độ: {e}"))?;
                report_progress(shared.clone(), job.id, total, resumed, started)(progress_of(
                    index, 100,
                ));
            }
            // Pause or cancel: go round again, the checks at the top decide which.
            Err(TranscribeError::Cancelled) => continue,
            Err(e) => return Err(e.to_string()),
        }
    }

    let segments: Vec<Segment> = checkpoint.done.into_iter().flatten().collect();
    write_job_outputs(shared, job, segments)
}

fn load_live_preview(
    work: &Path,
    source_fingerprint: &str,
    job: &Job,
    job_model: &str,
) -> Option<LivePreviewCache> {
    let cache: LivePreviewCache =
        serde_json::from_slice(&fs::read(work.join("live-preview.json")).ok()?).ok()?;
    if cache.fingerprint != source_fingerprint
        || cache.model != job_model
        || cache.language != job.language
        || cache.transcription_style != job.transcription_style
        || !preview_covers_duration(&cache.chunks, cache.duration_ms)
    {
        return None;
    }
    Some(cache)
}

fn preview_covers_duration(chunks: &[LiveTranscriptChunk], duration_ms: u64) -> bool {
    let mut end = 0;
    for chunk in chunks {
        if chunk.start_ms != end || chunk.end_ms <= chunk.start_ms {
            return false;
        }
        end = chunk.end_ms;
    }
    !chunks.is_empty() && end >= duration_ms
}

fn process_live_preview(
    shared: &Arc<Shared>,
    engine: &dyn Transcriber,
    job: &Job,
    mut cache: LivePreviewCache,
) -> Result<JobState, String> {
    if cache.chunks.iter().any(|chunk| chunk.segments.is_none()) {
        shared.set_running_phase(job.id, JobPhase::PreparingAudio);
        let work = shared.work_dir(job.id);
        let pcm_path = work.join("live-retry-audio_16k.pcm");
        let pcm = audio::decode_to_pcm16(&job.source, &pcm_path)?;
        let missing_samples: usize = cache
            .chunks
            .iter()
            .filter(|chunk| chunk.segments.is_none())
            .map(|chunk| {
                let start = chunk.start_ms as usize * SAMPLE_RATE / 1000;
                let end = chunk.end_ms as usize * SAMPLE_RATE / 1000;
                end.saturating_sub(start)
            })
            .sum::<usize>()
            .max(1);
        let started = Instant::now();
        let progress = Arc::new(report_progress(
            shared.clone(),
            job.id,
            missing_samples,
            0,
            started,
        ));
        let mut processed = 0usize;
        for index in 0..cache.chunks.len() {
            if cache.chunks[index].segments.is_some() {
                continue;
            }
            if is_cancelled(shared, job.id) {
                return Ok(JobState::Cancelled);
            }
            wait_while_paused(shared);
            shared.interrupt.store(false, Ordering::Relaxed);
            let start_ms = cache.chunks[index].start_ms;
            let end_ms = cache.chunks[index].end_ms;
            let start = start_ms as usize * SAMPLE_RATE / 1000;
            let end = (end_ms as usize * SAMPLE_RATE / 1000).min(pcm.len());
            if start >= end {
                cache.chunks[index].segments = Some(Vec::new());
                continue;
            }
            let samples = pcm.read_range(start, end)?;
            shared.set_running_phase(job.id, JobPhase::Transcribing);
            let control = Control {
                cancel: shared.interrupt.clone(),
                on_progress: {
                    let progress = progress.clone();
                    let base = processed;
                    let span = end - start;
                    Arc::new(move |percent| progress(base + span * usize::from(percent) / 100))
                },
            };
            let mut segments = match engine.transcribe(&samples, &control) {
                Ok(segments) => segments,
                Err(TranscribeError::Cancelled) => continue,
                Err(error) => return Err(error.to_string()),
            };
            for segment in &mut segments {
                segment.start_ms += start_ms;
                segment.end_ms += start_ms;
            }
            processed += end - start;
            cache.chunks[index].segments = Some(segments);
            save_atomic(
                &work.join("live-preview.json"),
                &serde_json::to_vec(&cache).map_err(|e| e.to_string())?,
            )
            .map_err(|e| format!("không lưu được tiến độ: {e}"))?;
            progress(processed);
        }
        fs::remove_file(pcm_path).ok();
    }
    let segments = cache
        .chunks
        .into_iter()
        .flat_map(|chunk| chunk.segments.unwrap_or_default())
        .collect();
    write_job_outputs(shared, job, segments)
}

fn write_job_outputs(
    shared: &Arc<Shared>,
    job: &Job,
    mut segments: Vec<Segment>,
) -> Result<JobState, String> {
    let speaker_path = job.source.with_extension("speakers.json");
    if speaker_path.exists() {
        let bytes =
            fs::read(&speaker_path).map_err(|e| format!("không đọc được nhãn người nói: {e}"))?;
        let ranges: Vec<crate::speaker::SpeakerRange> = serde_json::from_slice(&bytes)
            .map_err(|e| format!("dữ liệu nhãn người nói không hợp lệ: {e}"))?;
        apply_speaker_ranges(&mut segments, &ranges);
    }
    let out_dir = match &job.group {
        Some(g) => {
            let dir = shared.paths.output.join(g);
            fs::create_dir_all(&dir).map_err(|e| format!("không tạo được thư mục nhóm: {e}"))?;
            dir
        }
        None => shared.paths.output.clone(),
    };
    let latest_title = shared
        .lock()
        .jobs
        .iter()
        .find(|current| current.id == job.id)
        .and_then(|current| current.title.clone());
    let mut output_job = job.clone();
    if latest_title.is_some() {
        output_job.title = latest_title;
    }
    let (txt, srt) = write_outputs(&out_dir, &output_name(&output_job), &segments)
        .map_err(|e| format!("không ghi được file kết quả: {e}"))?;
    fs::remove_dir_all(shared.work_dir(job.id)).ok();
    Ok(JobState::Done { txt, srt })
}

fn apply_speaker_ranges(segments: &mut [Segment], ranges: &[crate::speaker::SpeakerRange]) {
    for segment in segments {
        let speaker = ranges
            .iter()
            .map(|range| {
                let overlap = segment
                    .end_ms
                    .min(range.end_ms)
                    .saturating_sub(segment.start_ms.max(range.start_ms));
                (range.speaker, overlap)
            })
            .filter(|(_, overlap)| *overlap > 0)
            .max_by_key(|(_, overlap)| *overlap)
            .map(|(speaker, _)| speaker);
        if let Some(speaker) = speaker {
            segment.text = format!("Người nói {}: {}", speaker + 1, segment.text);
        }
    }
}

fn wait_while_paused(shared: &Shared) {
    let mut state = shared.lock();
    while state.paused {
        state = shared.wake.wait(state).unwrap_or_else(|e| e.into_inner());
    }
}

/// Reports only on whole-percent changes, so the UI isn't flooded.
fn report_progress(
    shared: Arc<Shared>,
    id: u64,
    total: usize,
    resumed: usize,
    started: Instant,
) -> impl Fn(usize) + Send + Sync + 'static {
    move |done: usize| {
        let done_now = done.saturating_sub(resumed);
        let eta_s = (done_now > 0).then(|| {
            let rate = done_now as f64 / started.elapsed().as_secs_f64().max(0.001);
            ((total - done.min(total)) as f64 / rate) as u64
        });
        let percent = if done > 0 {
            (done.saturating_mul(100) / total).max(1).min(100) as u8
        } else {
            0
        };
        let mut state = shared.lock();
        if let Some(job) = state.jobs.iter_mut().find(|j| j.id == id)
            && let JobState::Running {
                percent: old,
                eta_s: old_eta,
                ..
            } = &mut job.state
            && *old != percent
        {
            *old = percent;
            *old_eta = eta_s;
            shared.notify(&state);
        }
    }
}

fn fingerprint(path: &Path) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    Ok(format!("{}:{modified}", meta.len()))
}

/// A title like "Họp 09/11/2026" is user text, so it can't be used as a file name as it is.
fn discover_external_outputs(
    output_root: &Path,
    jobs: &mut Vec<Job>,
    groups: &mut Vec<String>,
    next_id: &mut u64,
) {
    let mut known: std::collections::HashSet<PathBuf> = jobs
        .iter()
        .filter_map(|j| match &j.state {
            JobState::Done { txt, .. } => Some(fs::canonicalize(txt).unwrap_or_else(|_| txt.clone())),
            _ => None,
        })
        .collect();

    let mut scan_dir = |dir: &Path, group: Option<String>| {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for txt in paths {
            if !txt.is_file() {
                continue;
            }
            let Some(name) = txt.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !name.ends_with(".txt")
                || name.ends_with("_ai_fixed.txt")
                || name.ends_with("_fixed.txt")
            {
                continue;
            }
            let srt = txt.with_extension("srt");
            if !srt.is_file() {
                continue;
            }
            let canon = fs::canonicalize(&txt).unwrap_or_else(|_| txt.clone());
            if !known.insert(canon) {
                continue;
            }
            let stem = txt
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("transcript")
                .to_owned();
            if let Some(ref g) = group
                && !groups.contains(g)
            {
                groups.push(g.clone());
            }
            let id = *next_id;
            *next_id += 1;
            jobs.push(Job {
                id,
                source: txt.clone(),
                title: Some(stem),
                title_customized: false,
                model: Some("external-import".into()),
                group: group.clone(),
                recording_type: None,
                language: None,
                speaker_count: None,
                transcription_style: TranscriptionStyle::default(),
                merged_sources: Vec::new(),
                state: JobState::Done { txt, srt },
            });
        }
    };

    scan_dir(output_root, None);
    if let Ok(entries) = fs::read_dir(output_root) {
        let mut subdirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        subdirs.sort();
        for sub in subdirs {
            if !sub.is_dir() {
                continue;
            }
            let Some(name) = sub.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name.starts_with('.')
                || matches!(name, "goodnotes-exports" | "mcp-server" | "__pycache__")
            {
                continue;
            }
            scan_dir(&sub, Some(name.to_owned()));
        }
    }
}

pub fn is_text_import(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "txt" | "md" | "srt" | "vtt"))
}

fn parse_subtitle_ts_ms(raw: &str) -> Option<u64> {
    let cleaned = raw.trim().replace(',', ".");
    let (hms, ms_str) = match cleaned.split_once('.') {
        Some((a, b)) => (a, b),
        None => (cleaned.as_str(), "0"),
    };
    let parts: Vec<u64> = hms.split(':').filter_map(|p| p.trim().parse::<u64>().ok()).collect();
    let secs = match parts.as_slice() {
        [h, m, s] => h * 3600 + m * 60 + s,
        [m, s] => m * 60 + s,
        _ => return None,
    };
    let ms_digits: String = ms_str.chars().take(3).collect();
    let ms = match ms_digits.len() {
        0 => 0,
        1 => ms_digits.parse::<u64>().unwrap_or(0) * 100,
        2 => ms_digits.parse::<u64>().unwrap_or(0) * 10,
        _ => ms_digits.parse::<u64>().unwrap_or(0),
    };
    Some(secs * 1000 + ms)
}

fn text_to_segments(raw: &str) -> Vec<Segment> {
    // 1. Detect SRT / WebVTT cues (`HH:MM:SS,mmm --> HH:MM:SS,mmm` or `MM:SS.mmm --> MM:SS.mmm`)
    let mut sub_segments = Vec::new();
    let lines_vec: Vec<&str> = raw.lines().collect();
    let mut i = 0;
    while i < lines_vec.len() {
        let trimmed = lines_vec[i].trim();
        if let Some((left, right)) = trimmed.split_once("-->")
            && !trimmed.starts_with('[')
            && let (Some(start_ms), Some(end_ms)) = (
                parse_subtitle_ts_ms(left),
                parse_subtitle_ts_ms(right.split_whitespace().next().unwrap_or(right)),
            )
        {
            i += 1;
            let mut body_parts = Vec::new();
            while i < lines_vec.len() {
                let l = lines_vec[i].trim();
                if l.is_empty() {
                    break;
                }
                if l.contains("-->") {
                    break;
                }
                body_parts.push(l);
                i += 1;
            }
            let text = body_parts.join(" ").trim().to_owned();
            if !text.is_empty() {
                sub_segments.push(Segment {
                    start_ms,
                    end_ms: end_ms.max(start_ms + 500),
                    text,
                });
            }
            continue;
        }
        i += 1;
    }
    if !sub_segments.is_empty() {
        return sub_segments;
    }

    // 2. Plain text / Markdown / `[HH:MM:SS --> HH:MM:SS] text` lines
    let mut segments = Vec::new();
    let mut cursor_ms: u64 = 0;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed == "WEBVTT" {
            continue;
        }
        let (ts, body) = crate::transcript::split_line(trimmed);
        let clean = body.trim();
        if clean.is_empty() {
            continue;
        }
        let (start_ms, end_ms) = if let Some((s_str, e_str)) = ts
            && let (Some(s), Some(e)) = (parse_subtitle_ts_ms(s_str), parse_subtitle_ts_ms(e_str))
        {
            cursor_ms = e.max(s + 500);
            (s, cursor_ms)
        } else {
            let s = cursor_ms;
            let e = s + 5_000;
            cursor_ms = e;
            (s, e)
        };
        segments.push(Segment {
            start_ms,
            end_ms,
            text: clean.to_owned(),
        });
    }
    segments
}

fn output_name(job: &Job) -> String {
    let name = match &job.title {
        Some(title) => title
            .chars()
            .map(|c| {
                if matches!(c, '/' | ':' | '\\') || c.is_control() {
                    '-'
                } else {
                    c
                }
            })
            .collect::<String>()
            .trim()
            .trim_start_matches('.')
            .to_owned(),
        None => job
            .source
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned()),
    };
    if name.is_empty() {
        "transcript".into()
    } else {
        name
    }
}

/// Sanitizes a user group name so it is safe as a single folder name under `paths.output`.
fn sanitize_group_name(raw: &str) -> Result<String, String> {
    let clean: String = raw
        .chars()
        .map(|c| {
            if matches!(c, '/' | ':' | '\\') || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .trim_start_matches('.')
        .to_owned();
    if clean.is_empty() {
        Err("tên nhóm không hợp lệ".into())
    } else {
        Ok(clean)
    }
}

/// Moves a finished job's transcript and any sibling notes/exports into `target_dir`.
fn move_done_outputs(
    txt: &Path,
    srt: &Path,
    target_dir: &Path,
) -> Result<(PathBuf, PathBuf), String> {
    let old_stem = txt
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "transcript".into());
    'candidate: for mut paths in candidates(target_dir, &old_stem, &["txt", "srt"]) {
        let new_srt = paths.pop().expect("one path per extension");
        let new_txt = paths.pop().expect("one path per extension");
        let destinations: Vec<_> = [new_txt.clone(), new_srt.clone()]
            .into_iter()
            .chain(companion_paths(&new_txt))
            .collect();
        for dest in &destinations {
            if dest
                .try_exists()
                .map_err(|e| format!("không kiểm tra được {}: {e}", dest.display()))?
            {
                continue 'candidate;
            }
        }
        let mut moves = Vec::new();
        for (from, to) in [txt.to_owned(), srt.to_owned()]
            .into_iter()
            .chain(companion_paths(txt))
            .zip(destinations)
        {
            match fs::metadata(&from) {
                Ok(info) if info.is_file() => moves.push((from, to)),
                Ok(_) => {
                    return Err(format!(
                        "không thể chuyển {} vì đường dẫn không phải tệp",
                        from.display()
                    ));
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("không đọc được {}: {e}", from.display())),
            }
        }

        for (index, (from, to)) in moves.iter().enumerate() {
            if let Err(error) = fs::rename(from, to) {
                let mut message = format!("không chuyển được {}: {error}", from.display());
                for (old, new) in moves[..index].iter().rev() {
                    if let Err(rollback) = fs::rename(new, old) {
                        message.push_str(&format!(
                            ". Không đưa được {} về chỗ cũ: {rollback}",
                            new.display()
                        ));
                    }
                }
                return Err(message);
            }
        }
        return Ok((new_txt, new_srt));
    }
    Err("không tìm được tên tệp trống trong thư mục nhóm".into())
}

/// Never overwrites: a second "meeting" becomes "meeting (2).txt".
fn write_outputs(
    dir: &Path,
    stem: &str,
    segments: &[Segment],
) -> std::io::Result<(PathBuf, PathBuf)> {
    let (txt, srt) = candidates(dir, stem, &["txt", "srt"])
        .find(|paths| paths.iter().all(|p| !p.exists()))
        .map(|mut paths| (paths.remove(0), paths.remove(0)))
        .expect("candidates never run out");
    save_atomic(&txt, output::to_txt(segments).as_bytes())?;
    save_atomic(&srt, output::to_srt(segments).as_bytes())?;
    Ok((txt, srt))
}

/// Sample index where each silence of at least 0.5 s below −35 dB ends.
#[cfg(test)]
fn silence_ends(samples: &[f32]) -> Vec<usize> {
    const FRAME: usize = SAMPLE_RATE / 50;
    const MIN_FRAMES: usize = 25;
    let threshold = 10f32.powf(-35.0 / 20.0);
    let mut ends = Vec::new();
    let mut quiet = 0;
    for (i, frame) in samples.chunks(FRAME).enumerate() {
        let rms = (frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32).sqrt();
        if rms < threshold {
            quiet += 1;
        } else {
            if quiet >= MIN_FRAMES {
                ends.push(i * FRAME);
            }
            quiet = 0;
        }
    }
    ends
}

/// About 15-minute pieces, cut at the silence nearest each target when there is one.
fn plan_chunks(silences: &[usize], len: usize) -> Vec<(usize, usize)> {
    let mut chunks = Vec::new();
    let mut start = 0;
    while len - start > MAX_LAST_CHUNK_S * SAMPLE_RATE {
        let target = start + CHUNK_S * SAMPLE_RATE;
        let cut = silences
            .iter()
            .copied()
            .filter(|&s| {
                s.abs_diff(target) <= SEARCH_S * SAMPLE_RATE
                    && s > start + MIN_CHUNK_S * SAMPLE_RATE
            })
            .min_by_key(|&s| s.abs_diff(target))
            .unwrap_or(target);
        chunks.push((start, cut));
        start = cut;
    }
    chunks.push((start, len));
    chunks
}

#[cfg(test)]
mod tests;
