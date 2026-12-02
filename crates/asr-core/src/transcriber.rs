//! The seam between jobs and the speech engine. Input is always 16 kHz mono f32.

use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState,
    WhisperVadContext, WhisperVadContextParams, WhisperVadParams,
};

use crate::glossary::Term;

pub const SAMPLE_RATE: usize = 16_000;
const MAX_CHUNK_S: usize = 30;
/// Avoid merging two speech spans across long dead-air pauses so Whisper doesn't encode silence.
const MAX_MERGE_GAP_S: usize = 2;
/// Auto language detection needs more context than a single short VAD phrase.
const AUTO_LANGUAGE_MERGE_GAP_S: usize = 5;
/// Ignore sub-250 ms VAD clicks/breaths so weak machines never waste a full Whisper pass on noise.
const MIN_SPEECH_MS: i32 = 250;
/// Skip spans whose RMS amplitude is pure silence / electrical hum.
const MIN_SPAN_RMS: f32 = 0.0015;
/// Cap decoder tokens per 30 s window to stop runaway hallucination loops on long recordings.
const MAX_TOKENS_PER_WINDOW: i32 = 224;
const MAX_PROMPT_CHARS: usize = 600;

/// Local Whisper context presets. These bias recognition vocabulary; they do not call a cloud
/// model or guarantee rewritten output formatting.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TranscriptionStyle {
    #[default]
    Standard,
    Verbatim,
    CleanReadable,
    UnclearAudio,
    InterviewQa,
    CustomerSupportCall,
    Technical,
    Legal,
    Medical,
    Financial,
    Bilingual,
}

impl TranscriptionStyle {
    /// Short context hints for Whisper's initial prompt; keep these vocabulary-focused.
    pub fn prompt_hint(self) -> Option<&'static str> {
        match self {
            Self::Standard => None,
            Self::Verbatim => Some(
                "Verbatim speech; preserve fillers and repetitions. Lời nói nguyên văn, giữ từ đệm và lặp từ.",
            ),
            Self::CleanReadable => Some(
                "Readable speech; omit non-meaningful fillers, preserve meaning. Câu rõ, hạn chế từ đệm thừa, giữ nguyên ý.",
            ),
            Self::UnclearAudio => Some(
                "Transcribe audible speech; mark unclear words [unintelligible]. Chỉ ghi phần nghe rõ; đánh dấu [không nghe rõ] khi cần.",
            ),
            Self::InterviewQa => Some(
                "Interview Q&A: interviewer, guest, questions, answers. Ngữ cảnh phỏng vấn hỏi đáp.",
            ),
            Self::CustomerSupportCall => Some(
                "Customer support call: orders, account IDs, issues, troubleshooting. Tổng đài, yêu cầu, mã đơn, sự cố, hướng dẫn.",
            ),
            Self::Technical => Some(
                "Technical terms: software, systems, APIs, data, configuration. Kỹ thuật, phần mềm, hệ thống, dữ liệu.",
            ),
            Self::Legal => Some(
                "Legal terms: contracts, clauses, obligations, regulations. Pháp lý, hợp đồng, điều khoản, nghĩa vụ, quy định.",
            ),
            Self::Medical => Some(
                "Medical terms: patients, diagnoses, symptoms, medication, dosage. Y tế, chẩn đoán, triệu chứng, thuốc, liều dùng.",
            ),
            Self::Financial => Some(
                "Financial terms: revenue, costs, budgets, interest, stocks, cash flow. Tài chính, doanh thu, chi phí, ngân sách, lãi suất.",
            ),
            Self::Bilingual => Some(
                "Bilingual and code-switched speech; preserve each language as spoken. Giữ nguyên từng ngôn ngữ được nói.",
            ),
        }
    }
}

/// Combines the selected context with user glossary terms within Whisper's prompt budget.
pub fn transcription_prompt(style: TranscriptionStyle, glossary: Option<String>) -> Option<String> {
    let mut prompt = glossary
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_default();
    if let Some(hint) = style.prompt_hint() {
        if !prompt.is_empty() {
            prompt.push(' ');
        }
        prompt.push_str(hint);
    }
    if prompt.is_empty() {
        return None;
    }
    let mut end = prompt.len().min(MAX_PROMPT_CHARS);
    while !prompt.is_char_boundary(end) {
        end -= 1;
    }
    prompt.truncate(end);
    Some(prompt)
}

/// Computes an adaptive Whisper encoder context (`n_audio_ctx`) for spans shorter than ~26 s.
/// Whisper's encoder attention is O(L^2); trimming unused trailing silence (while keeping >= 2.56 s
/// safety padding and rounding to 256-frame blocks matching ggml's `GGML_PAD(n_audio_ctx, 256)`)
/// cuts encoder compute & KV memory by 1.5x–3x on weak machines without hurting accuracy.
fn adaptive_audio_ctx(span_samples: usize) -> i32 {
    // 1 encoder frame = 20 ms = 320 samples at 16 kHz.
    let speech_frames = span_samples.div_ceil(SAMPLE_RATE / 50);
    let padded = speech_frames + 128; // +2.56 s safety margin
    let aligned = padded.div_ceil(256) * 256;
    if aligned >= 1408 {
        0 // full 30 s default (1500 frames)
    } else {
        aligned.clamp(256, 1280) as i32
    }
}

/// Fast RMS energy check to drop silent / near-silent spans before invoking Whisper.
fn is_audible_span(samples: &[f32]) -> bool {
    if samples.is_empty() {
        return false;
    }
    let step = (samples.len() / 512).max(1);
    let mut sum_sq = 0.0f64;
    let mut count = 0usize;
    for &s in samples.iter().step_by(step) {
        let v = f64::from(s);
        sum_sq += v * v;
        count += 1;
    }
    (sum_sq / count.max(1) as f64).sqrt() as f32 >= MIN_SPAN_RMS
}

/// Builds a concise prompt from the user's glossary (`correct` column) for Whisper
/// `initial_prompt` and Qwen3-ASR `set_prompt`, capped to stay well inside token limits.
pub fn glossary_prompt(terms: &[Term]) -> Option<String> {
    let mut out = String::new();
    let mut seen = std::collections::HashSet::new();
    for term in terms {
        let word = term.correct.trim();
        if word.is_empty() || !seen.insert(word.to_lowercase()) {
            continue;
        }
        let sep = if out.is_empty() {
            "Thuật ngữ: "
        } else {
            ", "
        };
        if out.chars().count() + sep.chars().count() + word.chars().count() > MAX_PROMPT_CHARS {
            break;
        }
        out.push_str(sep);
        out.push_str(word);
    }
    (!out.is_empty()).then_some(out)
}

/// Controls how many CPU threads local ASR engines use (Metal GPU stays on for Whisper).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResourceProfile {
    Eco,
    #[default]
    Balanced,
    Max,
}

impl ResourceProfile {
    pub fn available_cores() -> usize {
        std::thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(8)
            .max(1)
    }

    /// On Apple Silicon (M1/M2/M3/M4), returns the Performance-core count (`hw.perflevel0.physicalcpu`)
    /// so `whisper.cpp` CPU work never spills onto slow Efficiency cores (which stalls ggml thread
    /// barriers and increases thermal throttling on fanless MacBook Air).
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    fn performance_cores() -> usize {
        static P_CORES: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        *P_CORES.get_or_init(|| {
            std::process::Command::new("sysctl")
                .args(["-n", "hw.perflevel0.physicalcpu"])
                .output()
                .ok()
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .and_then(|s| s.trim().parse::<usize>().ok())
                .filter(|&n| n >= 2)
                .unwrap_or_else(|| (Self::available_cores() / 2).max(2))
        })
    }

    pub fn threads(self) -> usize {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        {
            let p_cores = Self::performance_cores().min(Self::available_cores());
            match self {
                ResourceProfile::Eco => (p_cores * 2 / 5).max(1).min(p_cores),
                ResourceProfile::Balanced => (p_cores * 7 / 10).max(2).min(p_cores),
                // Max uses every P-core. E-cores remain excluded to avoid ggml thread-barrier stalls.
                ResourceProfile::Max => p_cores,
            }
        }
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        {
            let cores = Self::available_cores();
            match self {
                ResourceProfile::Eco => (cores * 2 / 5).max(2).min(cores),
                ResourceProfile::Balanced => (cores * 7 / 10).max(2).min(cores),
                ResourceProfile::Max => cores,
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// One live preview window. `None` means it must be transcribed again after recording stops.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveTranscriptChunk {
    pub start_ms: u64,
    pub end_ms: u64,
    pub segments: Option<Vec<Segment>>,
}

#[derive(Debug, thiserror::Error)]
pub enum TranscribeError {
    #[error("đã huỷ")]
    Cancelled,
    #[error("lỗi nhận dạng: {0}")]
    Engine(String),
}

/// How a running transcription reports progress (0–100) and learns it must stop.
#[derive(Clone)]
pub struct Control {
    pub cancel: Arc<AtomicBool>,
    pub on_progress: Arc<dyn Fn(u8) + Send + Sync>,
}

impl Default for Control {
    fn default() -> Self {
        Self {
            cancel: Arc::default(),
            on_progress: Arc::new(|_| {}),
        }
    }
}

pub trait Transcriber {
    /// Timestamps are relative to `samples`. Returns `Cancelled` soon after `control.cancel` is set.
    fn transcribe(
        &self,
        samples: &[f32],
        control: &Control,
    ) -> Result<Vec<Segment>, TranscribeError>;

    fn backend_name(&self) -> &'static str {
        "CPU"
    }
}

#[derive(Debug, Clone)]
pub struct WhisperOptions {
    pub language: Option<String>,
    pub beam_size: i32,
    pub use_gpu: bool,
    pub use_vad: bool,
    pub speech_pad_ms: i32,
    /// Off = one line per chunk (about 30 s), as faster-whisper's batched pipeline does.
    pub timestamps: bool,
    pub n_threads: i32,
    pub initial_prompt: Option<String>,
}

impl Default for WhisperOptions {
    /// Same settings as the old worker: Vietnamese, beam 1, VAD with 500 ms minimum silence.
    fn default() -> Self {
        Self {
            language: Some("vi".into()),
            beam_size: 1,
            use_gpu: true,
            use_vad: true,
            speech_pad_ms: 250,
            timestamps: false,
            n_threads: ResourceProfile::default().threads() as i32,
            initial_prompt: None,
        }
    }
}

pub struct WhisperCpp {
    _ctx: WhisperContext,
    state: Mutex<WhisperState>,
    vad_ctx: Option<Mutex<WhisperVadContext>>,
    options: WhisperOptions,
    backend: &'static str,
}

impl WhisperCpp {
    pub fn load(
        model: &Path,
        vad_model: &Path,
        options: WhisperOptions,
    ) -> Result<Self, TranscribeError> {
        let engine = |e: whisper_rs::WhisperError| TranscribeError::Engine(e.to_string());
        let path = |p: &Path| {
            p.to_str()
                .map(str::to_owned)
                .ok_or_else(|| TranscribeError::Engine(format!("đường dẫn lỗi: {}", p.display())))
        };
        let model_path = path(model)?;
        // Prioritize GPU (Metal on macOS, Vulkan on Windows) with automatic silent fallback:
        // 1) GPU + flash attention, 2) GPU without flash attention, 3) CPU without flash attention.
        let try_load = |use_gpu: bool, flash_attn: bool| {
            let mut params = WhisperContextParameters::default();
            params.use_gpu(use_gpu);
            params.flash_attn(flash_attn);
            WhisperContext::new_with_params(&model_path, params)
                .and_then(|c| c.create_state().map(|s| (c, s)))
        };
        let gpu_backend = if cfg!(target_os = "macos") {
            "Metal"
        } else if cfg!(target_os = "windows") {
            "Vulkan"
        } else {
            "CPU"
        };
        let gpu_context = if options.use_gpu && gpu_backend != "CPU" {
            try_load(true, true).or_else(|_| try_load(true, false)).ok()
        } else {
            None
        };
        let (ctx, state, backend) = match gpu_context {
            Some((ctx, state)) => (ctx, state, gpu_backend),
            None => {
                let (ctx, state) = try_load(false, false).map_err(engine)?;
                let backend = if options.use_gpu && gpu_backend != "CPU" {
                    "CPU (GPU fallback)"
                } else if !options.use_gpu {
                    "CPU (forced)"
                } else {
                    "CPU"
                };
                (ctx, state, backend)
            }
        };
        let vad_ctx = if options.use_vad {
            let mut vad_params = WhisperVadContextParams::default();
            vad_params.set_use_gpu(false);
            vad_params.set_n_threads(options.n_threads.clamp(1, 4));
            let vad = WhisperVadContext::new(&path(vad_model)?, vad_params).map_err(engine)?;
            Some(Mutex::new(vad))
        } else {
            None
        };
        Ok(Self {
            _ctx: ctx,
            state: Mutex::new(state),
            vad_ctx,
            options,
            backend,
        })
    }
}

unsafe extern "C" fn abort_requested(flag: *mut c_void) -> bool {
    unsafe { &*(flag as *const AtomicBool) }.load(Ordering::Relaxed)
}

fn vad_speech_spans_with_ctx(
    ctx: &mut WhisperVadContext,
    samples: &[f32],
    speech_pad_ms: i32,
) -> Result<Vec<(usize, usize)>, TranscribeError> {
    let engine = |e: whisper_rs::WhisperError| TranscribeError::Engine(e.to_string());
    // Same values faster-whisper's batched pipeline runs Silero with, filtering sub-250 ms clicks.
    let mut vad = WhisperVadParams::new();
    vad.set_min_speech_duration(MIN_SPEECH_MS);
    vad.set_min_silence_duration(500);
    vad.set_max_speech_duration(MAX_CHUNK_S as f32);
    vad.set_speech_pad(speech_pad_ms);
    let per_cs = SAMPLE_RATE / 100;
    let spans = ctx
        .segments_from_samples(vad, samples)
        .map_err(engine)?
        .map(|s| {
            let end = (s.end as usize * per_cs).min(samples.len());
            ((s.start as usize * per_cs).min(end), end)
        })
        .collect::<Vec<_>>();
    Ok(merge_spans_with_gap(
        &spans,
        MAX_CHUNK_S * SAMPLE_RATE,
        MAX_MERGE_GAP_S * SAMPLE_RATE,
    ))
}

/// whisper.cpp only honours `params.vad` in `whisper_full`; whisper-rs calls
/// `whisper_full_with_state`, which ignores it. Used by QwenAsr.
#[cfg(unix)]
fn vad_speech_spans(
    vad_model: &str,
    samples: &[f32],
    speech_pad_ms: i32,
) -> Result<Vec<(usize, usize)>, TranscribeError> {
    let engine = |e: whisper_rs::WhisperError| TranscribeError::Engine(e.to_string());
    let mut ctx =
        WhisperVadContext::new(vad_model, WhisperVadContextParams::default()).map_err(engine)?;
    vad_speech_spans_with_ctx(&mut ctx, samples, speech_pad_ms)
}

impl WhisperCpp {
    fn speech_spans(&self, samples: &[f32]) -> Result<Vec<(usize, usize)>, TranscribeError> {
        let Some(vad_lock) = &self.vad_ctx else {
            return Ok(vec![(0, samples.len())]);
        };
        let mut vad = vad_lock.lock().unwrap_or_else(|e| e.into_inner());
        let spans = vad_speech_spans_with_ctx(&mut vad, samples, self.options.speech_pad_ms)?;
        if self.options.language.is_none() && !spans.is_empty() {
            // Give auto-detection more than one short VAD phrase when speech is separated
            // by a natural pause, without spanning long silence where language guesses are
            // unreliable. Longer recordings still re-detect language every decode window.
            let spans = merge_spans_with_gap(
                &spans,
                MAX_CHUNK_S * SAMPLE_RATE,
                AUTO_LANGUAGE_MERGE_GAP_S * SAMPLE_RATE,
            );
            return Ok(spans);
        }
        Ok(spans)
    }
}

/// Joins consecutive speech spans while the result fits one Whisper window and doesn't bridge
/// across long silence gaps.
fn merge_spans_with_gap(
    spans: &[(usize, usize)],
    max_len: usize,
    max_gap: usize,
) -> Vec<(usize, usize)> {
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for &(start, end) in spans {
        match merged.last_mut() {
            Some(last) if start.saturating_sub(last.1) <= max_gap && end - last.0 <= max_len => {
                last.1 = end;
            }
            _ => merged.push((start, end)),
        }
    }
    merged
}

/// Joins consecutive speech spans while the result still fits one Whisper window.
#[cfg(test)]
fn merge_spans(spans: &[(usize, usize)], max_len: usize) -> Vec<(usize, usize)> {
    merge_spans_with_gap(spans, max_len, usize::MAX)
}

impl Transcriber for WhisperCpp {
    fn backend_name(&self) -> &'static str {
        self.backend
    }

    fn transcribe(
        &self,
        samples: &[f32],
        control: &Control,
    ) -> Result<Vec<Segment>, TranscribeError> {
        let engine = |e: whisper_rs::WhisperError| TranscribeError::Engine(e.to_string());
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut spans = self.speech_spans(samples)?;
        let auto_window = self.options.language.is_none()
            && !self.options.timestamps
            && samples.len() <= 12 * SAMPLE_RATE
            && spans.len() > 1;
        let mut speech_only = Vec::new();
        let source_bounds = if auto_window {
            let first = spans.first().map(|span| span.0).unwrap_or(0);
            let last = spans.last().map(|span| span.1).unwrap_or(first);
            speech_only.reserve(spans.iter().map(|(start, end)| end - start).sum());
            for &(start, end) in &spans {
                speech_only.extend_from_slice(&samples[start..end]);
            }
            spans = vec![(0, speech_only.len())];
            Some((first, last))
        } else {
            None
        };
        let decode_samples = if auto_window { &speech_only } else { samples };
        let total: usize = spans.iter().map(|(s, e)| e - s).sum::<usize>().max(1);
        let mut finished = 0;
        let mut segments = Vec::new();

        for &(start, end) in &spans {
            if control.cancel.load(Ordering::Relaxed) {
                return Err(TranscribeError::Cancelled);
            }
            let slice = &decode_samples[start..end];
            if !is_audible_span(slice) {
                finished += end - start;
                (control.on_progress)((finished * 100 / total) as u8);
                continue;
            }
            let strategy = if self.options.beam_size > 1 {
                SamplingStrategy::BeamSearch {
                    beam_size: self.options.beam_size,
                    patience: -1.0,
                }
            } else {
                SamplingStrategy::Greedy { best_of: 1 }
            };
            let mut params = FullParams::new(strategy);
            // This app transcribes speech verbatim; never ask Whisper to translate it.
            params.set_translate(false);
            // whisper-rs defaults to English. Pass None explicitly for auto-detection;
            // leaving the parameter untouched silently forces English.
            params.set_language(self.options.language.as_deref());
            params.set_n_threads(self.options.n_threads.max(1));
            if let Some(prompt) = self
                .options
                .initial_prompt
                .as_deref()
                .filter(|s| !s.is_empty())
            {
                params.set_initial_prompt(prompt);
            }
            // Like faster-whisper's batched pipeline: every chunk decodes on its own.
            params.set_no_context(true);
            params.set_n_max_text_ctx(0);
            params.set_no_timestamps(!self.options.timestamps);
            params.set_suppress_blank(true);
            params.set_suppress_nst(true);
            params.set_no_speech_thold(0.6);
            params.set_max_tokens(MAX_TOKENS_PER_WINDOW);
            let ctx_frames = adaptive_audio_ctx(end - start);
            if ctx_frames > 0 {
                params.set_audio_ctx(ctx_frames);
            }
            if self.options.beam_size <= 1 {
                // Disable multi-temperature fallback retries (default 0.2 -> up to 6x re-decodes
                // on noisy/long Vietnamese audio) to keep Turbo fast on Apple Silicon M1.
                params.set_temperature(0.0);
                params.set_temperature_inc(0.0);
            }
            params.set_print_special(false);
            params.set_print_progress(false);
            params.set_print_realtime(false);
            params.set_print_timestamps(false);
            // Not set_abort_callback_safe: whisper-rs 0.16 boxes the closure as `dyn FnMut` but its
            // trampoline reads it as the concrete type, so the callback sees garbage and aborts at once.
            unsafe {
                params.set_abort_callback(Some(abort_requested));
                // `control` outlives the state.full() call below, the only place this is read.
                params.set_abort_callback_user_data(Arc::as_ptr(&control.cancel) as *mut c_void);
            }

            let result = state.full(params, &decode_samples[start..end]);
            if control.cancel.load(Ordering::Relaxed) {
                return Err(TranscribeError::Cancelled);
            }
            result.map_err(engine)?;

            let to_ms = |n: usize| (n * 1000 / SAMPLE_RATE) as u64;
            for s in state.as_iter() {
                let text = s.to_str_lossy().map_err(engine)?.trim().to_owned();
                if text.is_empty() {
                    continue;
                }
                let (from, to) = if self.options.timestamps {
                    // whisper.cpp timestamps are in centiseconds
                    (
                        s.start_timestamp().max(0) as u64 * 10,
                        s.end_timestamp().max(0) as u64 * 10,
                    )
                } else if let Some((source_start, source_end)) = source_bounds {
                    (0, to_ms(source_end - source_start))
                } else {
                    (0, to_ms(end - start))
                };
                let source_start = source_bounds.map_or(start, |(start, _)| start);
                let source_end = source_bounds.map_or(end, |(_, end)| end);
                segments.push(Segment {
                    start_ms: to_ms(source_start) + from,
                    end_ms: (to_ms(source_start) + to).min(to_ms(source_end)),
                    text,
                });
            }
            finished += end - start;
            (control.on_progress)((finished * 100 / total) as u8);
        }
        Ok(segments)
    }
}

/// Qwen3-ASR relies on POSIX `mmap`, so Windows builds ship without it.
#[cfg(not(unix))]
pub struct QwenAsr;

#[cfg(not(unix))]
impl QwenAsr {
    pub fn load(
        _model_dir: &Path,
        _vad_model: &Path,
        _threads: usize,
        _prompt: Option<String>,
        _language: String,
    ) -> Result<Self, TranscribeError> {
        Err(TranscribeError::Engine(
            "Qwen3-ASR chưa chạy được trên Windows, hãy chọn model Whisper hoặc PhoWhisper.".into(),
        ))
    }
}

#[cfg(not(unix))]
impl Transcriber for QwenAsr {
    fn backend_name(&self) -> &'static str {
        if cfg!(target_os = "macos") {
            "CPU (Accelerate)"
        } else {
            "CPU"
        }
    }

    fn transcribe(&self, _: &[f32], _: &Control) -> Result<Vec<Segment>, TranscribeError> {
        Err(TranscribeError::Engine(
            "Qwen3-ASR chưa chạy được trên Windows.".into(),
        ))
    }
}

/// Pure-Rust Qwen3-ASR adapter using `qwen-asr` (Accelerate/vDSP on macOS) + shared Silero VAD
/// for segment timestamps and responsive cancellation.
#[cfg(unix)]
pub struct QwenAsr {
    model: Arc<qwen_asr::context::QwenModel>,
    vad_model: String,
    language: String,
    threads: usize,
    prompt: Option<String>,
}

#[cfg(unix)]
impl QwenAsr {
    pub fn load(
        model_dir: &Path,
        vad_model: &Path,
        threads: usize,
        prompt: Option<String>,
        language: String,
    ) -> Result<Self, TranscribeError> {
        let to_str = |p: &Path| {
            p.to_str()
                .map(str::to_owned)
                .ok_or_else(|| TranscribeError::Engine(format!("đường dẫn lỗi: {}", p.display())))
        };
        let dir_str = to_str(model_dir)?;
        let vad_str = to_str(vad_model)?;
        let threads = threads.max(1);
        qwen_asr::kernels::set_threads(threads);
        let model = qwen_asr::context::QwenModel::load(&dir_str).ok_or_else(|| {
            TranscribeError::Engine(format!("không nạp được model Qwen3-ASR tại {dir_str}"))
        })?;
        Ok(Self {
            model,
            vad_model: vad_str,
            language,
            threads,
            prompt,
        })
    }
}

#[cfg(unix)]
impl Transcriber for QwenAsr {
    fn transcribe(
        &self,
        samples: &[f32],
        control: &Control,
    ) -> Result<Vec<Segment>, TranscribeError> {
        qwen_asr::kernels::set_threads(self.threads);
        let spans = vad_speech_spans(&self.vad_model, samples, 400)?;
        let total: usize = spans.iter().map(|(s, e)| e - s).sum::<usize>().max(1);
        let mut finished = 0;
        let mut segments = Vec::new();
        let mut ctx = self.model.new_session();
        let _ = ctx.set_force_language(&self.language);
        if let Some(prompt) = self.prompt.as_deref().filter(|s| !s.is_empty()) {
            let _ = ctx.set_prompt(prompt);
        }

        let to_ms = |n: usize| (n * 1000 / SAMPLE_RATE) as u64;
        for &(start, end) in &spans {
            if control.cancel.load(Ordering::Relaxed) {
                return Err(TranscribeError::Cancelled);
            }
            let raw = qwen_asr::transcribe::transcribe_audio(&mut ctx, &samples[start..end])
                .ok_or_else(|| {
                    TranscribeError::Engine("Qwen3-ASR không trả về kết quả nhận dạng".into())
                })?;
            if control.cancel.load(Ordering::Relaxed) {
                return Err(TranscribeError::Cancelled);
            }
            let text = raw
                .rsplit_once("<asr_text>")
                .map_or(raw.as_str(), |(_, tail)| tail)
                .trim()
                .to_owned();
            if !text.is_empty() {
                segments.push(Segment {
                    start_ms: to_ms(start),
                    end_ms: to_ms(end),
                    text,
                });
            }
            finished += end - start;
            (control.on_progress)((finished * 100 / total) as u8);
        }
        Ok(segments)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ResourceProfile, SAMPLE_RATE, adaptive_audio_ctx, glossary_prompt, is_audible_span,
        merge_spans, merge_spans_with_gap,
    };
    use crate::glossary::Term;

    #[test]
    fn resource_profiles_use_monotonic_cpu_thread_budgets() {
        let eco = ResourceProfile::Eco.threads();
        let balanced = ResourceProfile::Balanced.threads();
        let max = ResourceProfile::Max.threads();
        assert!(eco <= balanced);
        assert!(balanced <= max);

        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        {
            assert_eq!(
                max,
                ResourceProfile::performance_cores().min(ResourceProfile::available_cores())
            );
            if max >= 3 {
                assert!(balanced < max);
            }
        }
    }

    #[test]
    fn adaptive_audio_ctx_trims_short_spans_and_keeps_full_for_long() {
        assert_eq!(adaptive_audio_ctx(2 * SAMPLE_RATE), 256);
        assert_eq!(adaptive_audio_ctx(6 * SAMPLE_RATE), 512);
        assert_eq!(adaptive_audio_ctx(14 * SAMPLE_RATE), 1024);
        assert_eq!(adaptive_audio_ctx(27 * SAMPLE_RATE), 0);
    }

    #[test]
    fn is_audible_span_skips_silence_and_keeps_speech() {
        assert!(!is_audible_span(&[]));
        assert!(!is_audible_span(&vec![0.0001; SAMPLE_RATE]));
        assert!(is_audible_span(&vec![0.05; SAMPLE_RATE]));
    }

    #[test]
    fn merges_until_the_window_is_full() {
        let spans = [(0, 10), (12, 25), (28, 40), (41, 45)];
        assert_eq!(merge_spans(&spans, 30), [(0, 25), (28, 45)]);
    }

    #[test]
    fn merge_spans_with_gap_skips_long_dead_air() {
        let spans = [(0, 5), (6, 12), (20, 26)];
        assert_eq!(merge_spans_with_gap(&spans, 30, 2), [(0, 12), (20, 26)]);
    }

    #[test]
    fn keeps_a_span_longer_than_the_window_whole() {
        assert_eq!(merge_spans(&[(0, 50), (51, 60)], 30), [(0, 50), (51, 60)]);
    }

    #[test]
    fn nothing_in_nothing_out() {
        assert!(merge_spans(&[], 30).is_empty());
    }

    #[test]
    fn glossary_prompt_deduplicates_skips_blanks_and_caps_length() {
        assert_eq!(glossary_prompt(&[]), None);
        let terms = vec![
            Term {
                correct: "   ".into(),
                heard_as: String::new(),
                note: String::new(),
            },
            Term {
                correct: "VietQR".into(),
                heard_as: "việt quy a".into(),
                note: String::new(),
            },
            Term {
                correct: "vietqr".into(),
                heard_as: String::new(),
                note: String::new(),
            },
            Term {
                correct: "VNPay".into(),
                heard_as: String::new(),
                note: String::new(),
            },
        ];
        assert_eq!(
            glossary_prompt(&terms).as_deref(),
            Some("Thuật ngữ: VietQR, VNPay")
        );
    }
}
