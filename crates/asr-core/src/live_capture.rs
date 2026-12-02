//! macOS microphone capture written incrementally to a durable PCM WAV.

use std::fs::{self, File};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

use crate::transcriber::{Control, LiveTranscriptChunk, Transcriber};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig};

pub struct LiveRecorder {
    stream: Option<Stream>,
    writer: Option<JoinHandle<Result<(u64, Vec<PreviewWindow>), String>>>,
    preview: Option<JoinHandle<Result<Vec<LiveTranscriptChunk>, String>>>,
    preview_cancel: Arc<AtomicBool>,
    raw_path: PathBuf,
    destination: PathBuf,
    sample_rate: u32,
}

pub struct CapturedAudio {
    pub path: PathBuf,
    pub duration_ms: u64,
    pub preview_chunks: Vec<LiveTranscriptChunk>,
}

#[derive(Debug, Clone, Copy)]
struct PreviewWindow {
    start_sample: u64,
    sample_count: usize,
}

impl LiveRecorder {
    pub fn start(
        destination: PathBuf,
        load_engine: impl FnOnce() -> Result<Box<dyn Transcriber>, String> + Send + 'static,
        on_preview: impl Fn(String) + Send + 'static,
    ) -> Result<Self, String> {
        if destination.exists() {
            return Err("file ghi âm đã tồn tại".into());
        }
        let parent = destination
            .parent()
            .ok_or("đường dẫn file ghi âm không hợp lệ")?;
        fs::create_dir_all(parent).map_err(|e| format!("không tạo được thư mục ghi âm: {e}"))?;
        let raw_path = destination.with_extension("pcm-partial");
        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or("không tìm thấy microphone")?;
        let supported = device
            .default_input_config()
            .map_err(|e| format!("không đọc được cấu hình microphone: {e}"))?;
        let config: StreamConfig = supported.clone().into();
        let sample_rate = config.sample_rate;
        let channels = usize::from(config.channels).max(1);
        let (sender, receiver) = mpsc::channel::<Vec<i16>>();
        let (preview_sender, preview_receiver) = mpsc::channel::<PreviewWindow>();
        let raw_file =
            File::create(&raw_path).map_err(|e| format!("không tạo được audio tạm: {e}"))?;
        let preview_path = raw_path.clone();
        let preview_rate = sample_rate;
        let writer = thread::Builder::new()
            .name("asir-audio-writer".into())
            .spawn(move || write_pcm(raw_file, receiver, preview_sender, preview_rate))
            .map_err(|e| format!("không khởi động được bộ ghi audio: {e}"))?;
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let preview_cancel = Arc::new(AtomicBool::new(false));
        let preview_thread_cancel = preview_cancel.clone();
        let preview = thread::Builder::new()
            .name("asir-live-preview".into())
            .spawn(move || match load_engine() {
                Ok(engine) => match File::open(&preview_path) {
                    Ok(raw) => {
                        let _ = ready_tx.send(Ok(()));
                        preview_loop(
                            engine,
                            preview_receiver,
                            on_preview,
                            raw,
                            preview_rate,
                            preview_thread_cancel,
                        )
                    }
                    Err(error) => {
                        let _ =
                            ready_tx.send(Err(format!("không mở được audio xem trước: {error}")));
                        Ok(Vec::new())
                    }
                },
                Err(error) => {
                    let _ = ready_tx.send(Err(error));
                    Ok(Vec::new())
                }
            })
            .map_err(|e| format!("không khởi động được xem trước bản chép: {e}"))?;
        if let Err(error) = ready_rx
            .recv()
            .map_err(|e| format!("không nạp được model chép lời: {e}"))?
        {
            drop(sender);
            let _ = writer.join();
            let _ = preview.join();
            return Err(error);
        }
        let error_sender = sender.clone();
        let on_error = move |error| {
            let _ = error_sender.send(Vec::new());
            eprintln!("lỗi microphone: {error}");
        };
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build_stream::<f32>(&device, config, channels, sender, on_error),
            SampleFormat::F64 => build_stream::<f64>(&device, config, channels, sender, on_error),
            SampleFormat::I16 => build_stream::<i16>(&device, config, channels, sender, on_error),
            SampleFormat::U16 => build_stream::<u16>(&device, config, channels, sender, on_error),
            SampleFormat::I32 => build_stream::<i32>(&device, config, channels, sender, on_error),
            SampleFormat::U32 => build_stream::<u32>(&device, config, channels, sender, on_error),
            format => return Err(format!("định dạng microphone chưa hỗ trợ: {format}")),
        }
        .map_err(|e| format!("không mở được microphone: {e}"))?;
        stream
            .play()
            .map_err(|e| format!("không bắt đầu được microphone: {e}"))?;
        Ok(Self {
            stream: Some(stream),
            writer: Some(writer),
            preview: Some(preview),
            preview_cancel,
            raw_path,
            destination,
            sample_rate,
        })
    }

    pub fn stop(mut self) -> Result<CapturedAudio, String> {
        drop(self.stream.take());
        let (samples, preview_windows) = self
            .writer
            .take()
            .expect("writer exists")
            .join()
            .map_err(|_| "luồng ghi audio bị dừng bất thường".to_owned())??;
        self.preview_cancel.store(true, Ordering::Relaxed);
        if samples == 0 {
            fs::remove_file(&self.raw_path).ok();
            return Err("không thu được âm thanh từ microphone".into());
        }
        let parent = self
            .destination
            .parent()
            .ok_or("đường dẫn file ghi âm không hợp lệ")?;
        let data_size = samples.saturating_mul(2);
        if data_size > u64::from(u32::MAX) - 36 {
            fs::remove_file(&self.raw_path).ok();
            return Err("bản ghi vượt giới hạn dung lượng WAV tiêu chuẩn".into());
        }
        let temp = tempfile::NamedTempFile::new_in(parent)
            .map_err(|e| format!("không tạo được WAV tạm: {e}"))?;
        let mut out = BufWriter::new(temp.as_file());
        write_header(&mut out, self.sample_rate, data_size as u32)?;
        let mut raw =
            File::open(&self.raw_path).map_err(|e| format!("không mở được audio vừa thu: {e}"))?;
        std::io::copy(&mut raw, &mut out).map_err(|e| format!("không hoàn tất được WAV: {e}"))?;
        out.flush()
            .map_err(|e| format!("không lưu được WAV: {e}"))?;
        drop(out);
        temp.persist_noclobber(&self.destination)
            .map_err(|e| format!("không lưu được bản ghi: {}", e.error))?;
        fs::remove_file(&self.raw_path).ok();
        let completed = self
            .preview
            .take()
            .expect("preview exists")
            .join()
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default();
        let mut preview_chunks: Vec<LiveTranscriptChunk> = preview_windows
            .into_iter()
            .map(|window| {
                let start_ms =
                    window.start_sample.saturating_mul(1000) / u64::from(self.sample_rate.max(1));
                let end_ms = start_ms.saturating_add(
                    window.sample_count as u64 * 1000 / u64::from(self.sample_rate.max(1)),
                );
                let segments = completed
                    .iter()
                    .find(|chunk| chunk.start_ms == start_ms && chunk.end_ms == end_ms)
                    .and_then(|chunk| chunk.segments.clone());
                LiveTranscriptChunk {
                    start_ms,
                    end_ms,
                    segments,
                }
            })
            .collect();
        preview_chunks.sort_by_key(|chunk| chunk.start_ms);
        Ok(CapturedAudio {
            path: self.destination.clone(),
            duration_ms: samples.saturating_mul(1000) / u64::from(self.sample_rate.max(1)),
            preview_chunks,
        })
    }
}

fn build_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    channels: usize,
    sender: Sender<Vec<i16>>,
    on_error: impl FnMut(cpal::Error) + Send + 'static,
) -> Result<Stream, cpal::Error>
where
    T: SizedSample + Copy,
    f32: FromSample<T>,
{
    device.build_input_stream::<T, _, _>(
        config,
        move |input, _| {
            let mono: Vec<i16> = input
                .chunks(channels)
                .map(|frame| {
                    let sum: f32 = frame.iter().map(|sample| f32::from_sample(*sample)).sum();
                    (sum / frame.len().max(1) as f32 * 32767.0).clamp(-32768.0, 32767.0) as i16
                })
                .collect();
            let _ = sender.send(mono);
        },
        on_error,
        None,
    )
}

fn write_pcm(
    file: File,
    receiver: Receiver<Vec<i16>>,
    preview: Sender<PreviewWindow>,
    sample_rate: u32,
) -> Result<(u64, Vec<PreviewWindow>), String> {
    let mut writer = BufWriter::new(file);
    let mut count = 0u64;
    let mut preview_count = 0usize;
    let mut preview_windows = Vec::new();
    let preview_window = sample_rate as usize * 12;
    for chunk in receiver {
        for sample in chunk {
            writer
                .write_all(&sample.to_le_bytes())
                .map_err(|e| format!("lỗi ghi audio: {e}"))?;
            count += 1;
            preview_count += 1;
            if preview_count == preview_window {
                writer
                    .flush()
                    .map_err(|e| format!("lỗi lưu audio tạm: {e}"))?;
                let start_sample = count - preview_count as u64;
                let window = PreviewWindow {
                    start_sample,
                    sample_count: preview_count,
                };
                preview_windows.push(window);
                let _ = preview.send(window);
                preview_count = 0;
            }
        }
    }
    writer
        .flush()
        .map_err(|e| format!("lỗi hoàn tất audio tạm: {e}"))?;
    if preview_count > 0 {
        let start_sample = count - preview_count as u64;
        let window = PreviewWindow {
            start_sample,
            sample_count: preview_count,
        };
        preview_windows.push(window);
        let _ = preview.send(window);
    }
    Ok((count, preview_windows))
}

fn preview_loop(
    engine: Box<dyn Transcriber>,
    receiver: Receiver<PreviewWindow>,
    on_preview: impl Fn(String),
    mut raw: File,
    sample_rate: u32,
    cancel: Arc<AtomicBool>,
) -> Result<Vec<LiveTranscriptChunk>, String> {
    let mut chunks = Vec::new();
    for window in receiver {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let byte_start = window.start_sample.saturating_mul(2);
        raw.seek(SeekFrom::Start(byte_start))
            .map_err(|e| e.to_string())?;
        let mut bytes = vec![0; window.sample_count.saturating_mul(2)];
        raw.read_exact(&mut bytes).map_err(|e| e.to_string())?;
        let input: Vec<f32> = bytes
            .chunks_exact(2)
            .map(|sample| f32::from(i16::from_le_bytes([sample[0], sample[1]])) / 32768.0)
            .collect();
        let samples = crate::audio::resample(input, sample_rate as usize)?;
        let start_ms = window.start_sample.saturating_mul(1000) / u64::from(sample_rate.max(1));
        let end_ms = start_ms
            .saturating_add(window.sample_count as u64 * 1000 / u64::from(sample_rate.max(1)));
        let control = Control {
            cancel: cancel.clone(),
            on_progress: std::sync::Arc::new(|_| {}),
        };
        match engine.transcribe(&samples, &control) {
            Ok(mut segments) => {
                for segment in &mut segments {
                    segment.start_ms += start_ms;
                    segment.end_ms += start_ms;
                }
                let text = segments
                    .iter()
                    .map(|segment| segment.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                if !text.trim().is_empty() {
                    on_preview(text);
                }
                chunks.push(LiveTranscriptChunk {
                    start_ms,
                    end_ms,
                    segments: Some(segments),
                });
            }
            Err(_) => chunks.push(LiveTranscriptChunk {
                start_ms,
                end_ms,
                segments: None,
            }),
        }
    }
    Ok(chunks)
}

fn write_header(writer: &mut impl Write, sample_rate: u32, data_size: u32) -> Result<(), String> {
    writer
        .write_all(b"RIFF")
        .and_then(|_| writer.write_all(&(data_size + 36).to_le_bytes()))
        .and_then(|_| writer.write_all(b"WAVEfmt "))
        .and_then(|_| writer.write_all(&16u32.to_le_bytes()))
        .and_then(|_| writer.write_all(&1u16.to_le_bytes()))
        .and_then(|_| writer.write_all(&1u16.to_le_bytes()))
        .and_then(|_| writer.write_all(&sample_rate.to_le_bytes()))
        .and_then(|_| writer.write_all(&(sample_rate * 2).to_le_bytes()))
        .and_then(|_| writer.write_all(&2u16.to_le_bytes()))
        .and_then(|_| writer.write_all(&16u16.to_le_bytes()))
        .and_then(|_| writer.write_all(b"data"))
        .and_then(|_| writer.write_all(&data_size.to_le_bytes()))
        .map_err(|e| format!("lỗi ghi header WAV: {e}"))
}
