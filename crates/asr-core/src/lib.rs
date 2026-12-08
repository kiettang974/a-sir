//! Speech-to-text jobs. `JobRunner` is the module a UI talks to.

pub mod ai;
pub mod audio;
#[cfg(target_os = "macos")]
pub mod live_capture;
#[cfg(target_os = "macos")]
pub mod speaker;
#[cfg(not(target_os = "macos"))]
pub mod speaker {
    use serde::{Deserialize, Serialize};
    use std::path::Path;

    #[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct SpeakerRange {
        pub start_ms: u64,
        pub end_ms: u64,
        pub speaker: u8,
    }

    pub fn separate(
        _: &[f32],
        _: &Path,
        _: &Path,
        _: Option<u8>,
    ) -> Result<Vec<SpeakerRange>, String> {
        Err("tách người nói hiện chỉ hỗ trợ macOS".into())
    }
}
#[cfg(not(target_os = "macos"))]
pub mod live_capture {
    use crate::transcriber::{LiveTranscriptChunk, Transcriber};
    use std::path::PathBuf;
    pub struct LiveRecorder;
    pub struct CapturedAudio {
        pub path: PathBuf,
        pub duration_ms: u64,
        pub preview_chunks: Vec<LiveTranscriptChunk>,
    }
    impl LiveRecorder {
        pub fn start(
            _: PathBuf,
            _: impl FnOnce() -> Result<Box<dyn Transcriber>, String> + Send + 'static,
            _: impl Fn(String) + Send + 'static,
        ) -> Result<Self, String> {
            Err("ghi âm trực tiếp hiện chỉ hỗ trợ macOS".into())
        }
        pub fn stop(self) -> Result<CapturedAudio, String> {
            Err("ghi âm trực tiếp hiện chỉ hỗ trợ macOS".into())
        }
    }
}
pub mod clean;
pub mod context;
pub mod deliverable;
pub mod diagram;
pub mod diagram_examples;
pub mod diagram_render;
pub mod docx;
pub mod excel;
pub mod glossary;
pub mod goodnotes_pdf;
mod jobs;
pub mod models;
pub mod output;
pub mod summary;
pub mod transcriber;
pub use transcriber::TranscriptionStyle;
pub mod transcript;
pub mod ve_engine;
mod ve_font_metrics;
pub mod voice_memos;
pub mod workspace;

pub use jobs::{is_text_import, Job, JobRunner, JobState, Paths, Queue, RecordingType, Rejected};
