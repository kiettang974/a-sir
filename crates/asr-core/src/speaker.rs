//! Offline speaker diarization for finished microphone recordings.

use std::path::Path;

use serde::{Deserialize, Serialize};
use sherpa_onnx::{
    FastClusteringConfig, OfflineSpeakerDiarization, OfflineSpeakerDiarizationConfig,
    OfflineSpeakerSegmentationModelConfig, OfflineSpeakerSegmentationPyannoteModelConfig,
    SpeakerEmbeddingExtractorConfig,
};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerRange {
    pub start_ms: u64,
    pub end_ms: u64,
    /// Zero-based speaker index returned by the diarizer.
    pub speaker: u8,
}

pub fn separate(
    samples: &[f32],
    segmentation_model: &Path,
    embedding_model: &Path,
    speaker_count: Option<u8>,
) -> Result<Vec<SpeakerRange>, String> {
    let config = OfflineSpeakerDiarizationConfig {
        segmentation: OfflineSpeakerSegmentationModelConfig {
            pyannote: OfflineSpeakerSegmentationPyannoteModelConfig {
                model: Some(segmentation_model.to_string_lossy().into_owned()),
                window_shift_ratio: 0.1,
            },
            num_threads: 2,
            ..Default::default()
        },
        embedding: SpeakerEmbeddingExtractorConfig {
            model: Some(embedding_model.to_string_lossy().into_owned()),
            num_threads: 2,
            ..Default::default()
        },
        clustering: FastClusteringConfig {
            num_clusters: speaker_count.map_or(-1, i32::from),
            ..Default::default()
        },
        ..Default::default()
    };
    let diarizer = OfflineSpeakerDiarization::create(&config)
        .ok_or_else(|| "không khởi tạo được model tách người nói".to_owned())?;
    if diarizer.sample_rate() != 16_000 {
        return Err(format!(
            "model tách người nói yêu cầu {} Hz, audio hiện tại là 16000 Hz",
            diarizer.sample_rate()
        ));
    }
    let result = diarizer
        .process(samples)
        .ok_or_else(|| "model tách người nói không xử lý được audio".to_owned())?;
    let ranges = result
        .sort_by_start_time()
        .into_iter()
        .filter(|segment| segment.speaker >= 0 && segment.end > segment.start)
        .map(|segment| SpeakerRange {
            start_ms: (segment.start.max(0.0) * 1000.0) as u64,
            end_ms: (segment.end.max(0.0) * 1000.0) as u64,
            speaker: segment.speaker.min(u8::MAX as i32) as u8,
        })
        .collect::<Vec<_>>();
    if ranges.is_empty() {
        return Err("không tìm thấy đoạn hội thoại đủ rõ để gắn nhãn người nói".into());
    }
    Ok(ranges)
}
