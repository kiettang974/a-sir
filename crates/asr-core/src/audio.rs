//! Any common audio or video file → 16 kHz mono f32, the only form the engine accepts.

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rubato::{FftFixedIn, Resampler};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::transcriber::SAMPLE_RATE;

/// File extensions `decode` is meant for: what Symphonia reads here, plus the QuickTime
/// containers macOS's own converter handles. The file picker and drop zone offer these.
pub const EXTENSIONS: [&str; 9] = [
    "wav", "m4a", "qta", "mp3", "mp4", "mov", "aac", "flac", "ogg",
];

pub fn is_supported(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

pub fn duration_seconds(path: &Path) -> Option<u64> {
    let file = File::open(path).ok()?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    hint.with_extension(path.extension()?.to_str()?);
    let format = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .ok()?
        .format;
    let params = &format.default_track()?.codec_params;
    Some(params.n_frames? / u64::from(params.sample_rate?))
}

/// Disk-backed 16 kHz mono signed 16-bit little-endian PCM stream.
/// Lets long recordings (3–6+ hours) transcribe one 15-minute chunk at a time without
/// holding the full decoded audio in RAM.
#[derive(Debug, Clone)]
pub struct Pcm16File {
    path: PathBuf,
    len: usize,
    /// Precomputed silence-end sample indices captured during single-pass decode so
    /// `silence_ends()` avoids re-reading multi-hour PCM files from disk.
    cached_silences: Option<Vec<usize>>,
}

impl Pcm16File {
    /// Opens an already-decoded PCM16 file if present and non-empty.
    pub fn open_existing(path: &Path) -> Option<Self> {
        let bytes = std::fs::metadata(path).ok()?.len() as usize;
        if bytes >= 2 && bytes.is_multiple_of(2) {
            Some(Self {
                path: path.to_owned(),
                len: bytes / 2,
                cached_silences: None,
            })
        } else {
            None
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Reads `[start..end)` samples as f32 in `[-1.0, 1.0]`.
    pub fn read_range(&self, start: usize, end: usize) -> Result<Vec<f32>, String> {
        let end = end.min(self.len);
        let start = start.min(end);
        let count = end - start;
        if count == 0 {
            return Ok(Vec::new());
        }
        let mut file =
            File::open(&self.path).map_err(|e| format!("không đọc được bộ đệm audio: {e}"))?;
        file.seek(SeekFrom::Start((start * 2) as u64))
            .map_err(|e| format!("lỗi tua bộ đệm audio: {e}"))?;
        let mut out = Vec::with_capacity(count);
        let mut raw = [0u8; 64 * 1024];
        let mut remaining = count * 2;
        while remaining > 0 {
            let bytes = remaining.min(raw.len());
            file.read_exact(&mut raw[..bytes])
                .map_err(|e| format!("lỗi đọc đoạn audio: {e}"))?;
            for &pair in raw[..bytes].as_chunks::<2>().0 {
                out.push(f32::from(i16::from_le_bytes(pair)) / 32768.0);
            }
            remaining -= bytes;
        }
        Ok(out)
    }

    /// Sample indices where each silence of at least 0.5 s below −35 dB ends, computed in O(1) RAM.
    /// Reuses indices captured during single-pass decode when available (zero extra disk I/O).
    pub fn silence_ends(&self) -> Result<Vec<usize>, String> {
        if let Some(ref cached) = self.cached_silences {
            return Ok(cached.clone());
        }
        const FRAME: usize = SAMPLE_RATE / 50; // 320 samples (20 ms)
        const MIN_FRAMES: usize = 25;
        let threshold = 10f32.powf(-35.0 / 20.0);
        let file =
            File::open(&self.path).map_err(|e| format!("không đọc được bộ đệm audio: {e}"))?;
        let mut reader = BufReader::with_capacity(64 * 1024, file);
        let mut buf = [0u8; FRAME * 2];
        let mut ends = Vec::new();
        let mut quiet = 0usize;
        let mut frame_idx = 0usize;
        loop {
            let mut filled = 0;
            while filled < buf.len() {
                let n = reader
                    .read(&mut buf[filled..])
                    .map_err(|e| format!("lỗi quét im lặng: {e}"))?;
                if n == 0 {
                    break;
                }
                filled += n;
            }
            let sample_count = filled / 2;
            if sample_count == 0 {
                break;
            }
            let sum_sq: f32 = buf[..sample_count * 2]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&p| {
                    let s = f32::from(i16::from_le_bytes(p)) / 32768.0;
                    s * s
                })
                .sum();
            let rms = (sum_sq / sample_count as f32).sqrt();
            if rms < threshold {
                quiet += 1;
            } else {
                if quiet >= MIN_FRAMES {
                    ends.push(frame_idx * FRAME);
                }
                quiet = 0;
            }
            frame_idx += 1;
            if filled < buf.len() {
                break;
            }
        }
        Ok(ends)
    }
}

/// Streams any supported audio/video file directly into a 16 kHz mono PCM16 file on disk
/// with bounded RAM usage (~a few MB regardless of recording length).
/// Falls back automatically through:
///   0. Symphonia native audio-track selection
///   1. OS built-in converter (macOS `/usr/bin/afconvert`)
///   2. External `ffmpeg` (auto-discovered in PATH / Homebrew)
pub fn decode_to_pcm16(source: &Path, dest: &Path) -> Result<Pcm16File, String> {
    decode_native_to_pcm16(source, dest).or_else(|error| {
        decode_with_fallback_to_pcm16(source, dest).ok_or(error)
    })
}

/// Decodes two to five source files to a single 16 kHz mono PCM WAV, preserving their order.
/// Returns each decoded source duration in milliseconds. The destination is written atomically
/// and must not already exist.
pub fn merge_to_wav(sources: &[PathBuf], dest: &Path) -> Result<Vec<u64>, String> {
    if !(2..=5).contains(&sources.len()) {
        return Err("chọn từ 2 đến 5 file để ghép".into());
    }
    if dest.exists() {
        return Err("file audio ghép đã tồn tại".into());
    }
    let parent = dest.parent().ok_or("đường dẫn file ghép không hợp lệ")?;
    std::fs::create_dir_all(parent)
        .map_err(|e| format!("không tạo được thư mục audio ghép: {e}"))?;
    let scratch =
        tempfile::tempdir().map_err(|e| format!("không tạo được vùng giải mã tạm: {e}"))?;
    let mut decoded = Vec::with_capacity(sources.len());
    let mut durations_ms = Vec::with_capacity(sources.len());
    let mut samples = 0u64;
    for (index, source) in sources.iter().enumerate() {
        let path = scratch.path().join(format!("part-{index}.pcm"));
        let pcm = decode_to_pcm16(source, &path)?;
        durations_ms.push((pcm.len() as u64).saturating_mul(1000) / SAMPLE_RATE as u64);
        samples = samples.saturating_add(pcm.len() as u64);
        decoded.push(pcm);
    }
    let data_bytes = samples.saturating_mul(2);
    if data_bytes > u64::from(u32::MAX) - 36 {
        return Err("các file ghép vượt giới hạn dung lượng WAV tiêu chuẩn".into());
    }

    let output = tempfile::NamedTempFile::new_in(parent)
        .map_err(|e| format!("không tạo được file audio ghép: {e}"))?;
    let mut writer = BufWriter::new(output.as_file());
    writer.write_all(b"RIFF").map_err(|e| e.to_string())?;
    writer
        .write_all(&((data_bytes as u32) + 36).to_le_bytes())
        .map_err(|e| e.to_string())?;
    writer.write_all(b"WAVEfmt ").map_err(|e| e.to_string())?;
    writer
        .write_all(&16u32.to_le_bytes())
        .map_err(|e| e.to_string())?;
    writer
        .write_all(&1u16.to_le_bytes())
        .map_err(|e| e.to_string())?;
    writer
        .write_all(&1u16.to_le_bytes())
        .map_err(|e| e.to_string())?;
    writer
        .write_all(&(SAMPLE_RATE as u32).to_le_bytes())
        .map_err(|e| e.to_string())?;
    writer
        .write_all(&((SAMPLE_RATE as u32) * 2).to_le_bytes())
        .map_err(|e| e.to_string())?;
    writer
        .write_all(&2u16.to_le_bytes())
        .map_err(|e| e.to_string())?;
    writer
        .write_all(&16u16.to_le_bytes())
        .map_err(|e| e.to_string())?;
    writer.write_all(b"data").map_err(|e| e.to_string())?;
    writer
        .write_all(&(data_bytes as u32).to_le_bytes())
        .map_err(|e| e.to_string())?;
    for pcm in &decoded {
        let mut input =
            File::open(&pcm.path).map_err(|e| format!("không đọc được phần audio tạm: {e}"))?;
        std::io::copy(&mut input, &mut writer)
            .map_err(|e| format!("không ghi được audio ghép: {e}"))?;
    }
    writer
        .flush()
        .map_err(|e| format!("không hoàn tất được audio ghép: {e}"))?;
    drop(writer);
    output
        .persist_noclobber(dest)
        .map_err(|e| format!("không lưu được audio ghép: {}", e.error))?;
    Ok(durations_ms)
}

fn find_ffmpeg_binary() -> Option<PathBuf> {
    let candidates: &[&str] = if cfg!(target_os = "windows") {
        &["ffmpeg.exe", "ffmpeg"]
    } else {
        &[
            "/opt/homebrew/bin/ffmpeg",
            "/usr/local/bin/ffmpeg",
            "/usr/bin/ffmpeg",
            "ffmpeg",
        ]
    };
    for cand in candidates {
        let p = Path::new(cand);
        if p.is_absolute() {
            if p.is_file() {
                return Some(p.to_path_buf());
            }
        } else if Command::new(cand)
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
        {
            return Some(PathBuf::from(cand));
        }
    }
    None
}

/// Layer 1 (OS built-in) + Layer 2 (external ffmpeg) auto-conversion to 16 kHz mono PCM WAV.
fn convert_fallback_to_wav(source: &Path, wav_dest: &Path) -> bool {
    // Layer 1: macOS CoreAudio built-in converter (`/usr/bin/afconvert`)
    if cfg!(target_os = "macos") {
        let afconvert = if Path::new("/usr/bin/afconvert").is_file() {
            "/usr/bin/afconvert"
        } else {
            "afconvert"
        };
        let ok = Command::new(afconvert)
            .args(["-f", "WAVE", "-d", "LEI16@16000", "-c", "1"])
            .arg(source)
            .arg(wav_dest)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if ok && wav_dest.metadata().is_ok_and(|m| m.len() > 44) {
            return true;
        }
        let _ = std::fs::remove_file(wav_dest);
    }

    // Layer 2: External ffmpeg fallback (handles .webm, .mkv, Opus, .amr, .wma, etc.)
    if let Some(ffmpeg) = find_ffmpeg_binary() {
        let ok = Command::new(ffmpeg)
            .args(["-y", "-v", "error", "-i"])
            .arg(source)
            .args(["-vn", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le", "-f", "wav"])
            .arg(wav_dest)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if ok && wav_dest.metadata().is_ok_and(|m| m.len() > 44) {
            return true;
        }
        let _ = std::fs::remove_file(wav_dest);
    }

    false
}

fn decode_with_fallback_to_pcm16(source: &Path, dest: &Path) -> Option<Pcm16File> {
    let dir = tempfile::tempdir().ok()?;
    let wav = dir.path().join("converted.wav");
    if convert_fallback_to_wav(source, &wav) {
        decode_native_to_pcm16(&wav, dest).ok()
    } else {
        None
    }
}

/// Layer 0: Pick an actual decodable audio track instead of blindly taking track #0
/// (which on .mp4/.mov files is often the H.264/HEVC video track).
fn select_audio_track(
    format: &dyn symphonia::core::formats::FormatReader,
) -> Result<(symphonia::core::formats::Track, Box<dyn symphonia::core::codecs::Decoder>), String> {
    let unsupported = |e: SymphoniaError| format!("không đọc được định dạng này: {e}");
    let codecs = symphonia::default::get_codecs();
    let opts = DecoderOptions::default();

    // First pass: tracks that explicitly declare an audio sample rate.
    let mut last_err: Option<String> = None;
    for tr in format.tracks() {
        if tr.codec_params.codec == symphonia::core::codecs::CODEC_TYPE_NULL {
            continue;
        }
        if tr.codec_params.sample_rate.is_some() {
            match codecs.make(&tr.codec_params, &opts) {
                Ok(dec) => return Ok((tr.clone(), dec)),
                Err(e) => last_err = Some(unsupported(e)),
            }
        }
    }

    // Second pass: any track with a supported decoder (even if sample_rate wasn't probed upfront).
    for tr in format.tracks() {
        if tr.codec_params.codec == symphonia::core::codecs::CODEC_TYPE_NULL {
            continue;
        }
        if let Ok(dec) = codecs.make(&tr.codec_params, &opts) {
            return Ok((tr.clone(), dec));
        }
    }

    if let Some(err) = last_err {
        return Err(err);
    }
    let tr = format
        .default_track()
        .ok_or_else(|| "file không có luồng âm thanh".to_owned())?
        .clone();
    let dec = codecs.make(&tr.codec_params, &opts).map_err(unsupported)?;
    Ok((tr, dec))
}

/// Online 1-pass tracker for silence-end positions (>= 0.5 s below -35 dB) during PCM16 write.
struct SilenceTracker {
    threshold: f32,
    frame_sum_sq: f32,
    frame_count: usize,
    frame_idx: usize,
    quiet: usize,
    ends: Vec<usize>,
}

impl SilenceTracker {
    const FRAME: usize = SAMPLE_RATE / 50; // 320 samples (20 ms)
    const MIN_FRAMES: usize = 25;

    fn new() -> Self {
        Self {
            threshold: 10f32.powf(-35.0 / 20.0),
            frame_sum_sq: 0.0,
            frame_count: 0,
            frame_idx: 0,
            quiet: 0,
            ends: Vec::new(),
        }
    }

    #[inline]
    fn push_pcm16(&mut self, sample: i16) {
        let s = f32::from(sample) / 32768.0;
        self.frame_sum_sq += s * s;
        self.frame_count += 1;
        if self.frame_count == Self::FRAME {
            self.finish_frame();
        }
    }

    fn finish_frame(&mut self) {
        if self.frame_count == 0 {
            return;
        }
        let rms = (self.frame_sum_sq / self.frame_count as f32).sqrt();
        if rms < self.threshold {
            self.quiet += 1;
        } else {
            if self.quiet >= Self::MIN_FRAMES {
                self.ends.push(self.frame_idx * Self::FRAME);
            }
            self.quiet = 0;
        }
        self.frame_sum_sq = 0.0;
        self.frame_count = 0;
        self.frame_idx += 1;
    }

    fn finish(mut self) -> Vec<usize> {
        self.finish_frame();
        self.ends
    }
}

fn write_pcm16_samples(
    writer: &mut BufWriter<File>,
    samples: &[f32],
    skip_delay: &mut usize,
    written: &mut usize,
    limit: Option<usize>,
    silences: &mut SilenceTracker,
) -> Result<(), String> {
    for &s in samples {
        if *skip_delay > 0 {
            *skip_delay -= 1;
            continue;
        }
        if let Some(max) = limit
            && *written >= max
        {
            break;
        }
        let clamped = (s * 32767.0).clamp(-32768.0, 32767.0) as i16;
        silences.push_pcm16(clamped);
        writer
            .write_all(&clamped.to_le_bytes())
            .map_err(|e| format!("lỗi ghi bộ đệm audio: {e}"))?;
        *written += 1;
    }
    Ok(())
}

fn decode_native_to_pcm16(source: &Path, dest: &Path) -> Result<Pcm16File, String> {
    let file = File::open(source).map_err(|e| format!("không mở được file: {e}"))?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = source.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let unsupported = |e: SymphoniaError| format!("không đọc được định dạng này: {e}");
    let mut format = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(unsupported)?
        .format;
    let (track, mut decoder) = select_audio_track(format.as_ref())?;

    let out_file = File::create(dest).map_err(|e| format!("không tạo được bộ đệm audio: {e}"))?;
    let mut writer = BufWriter::with_capacity(128 * 1024, out_file);
    let fail_rs = |e: &dyn std::fmt::Display| format!("lỗi đổi tần số mẫu: {e}");

    let mut rate = track.codec_params.sample_rate.unwrap_or(0) as usize;
    let mut resampler: Option<FftFixedIn<f32>> = None;
    let mut pending: Vec<f32> = Vec::with_capacity(16_384);
    let mut pending_pos = 0usize;
    let mut skip_delay = 0usize;
    let mut total_in = 0usize;
    let mut written = 0usize;
    let mut silences = SilenceTracker::new();
    let mut buffer: Option<SampleBuffer<f32>> = None;

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                break;
            }
            Err(e) => return Err(format!("lỗi đọc file: {e}")),
        };
        if packet.track_id() != track.id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(e) => return Err(format!("lỗi giải mã: {e}")),
        };
        let spec = *decoded.spec();
        rate = spec.rate as usize;
        let channels = spec.channels.count().max(1);
        let buf = buffer.get_or_insert_with(|| SampleBuffer::new(decoded.capacity() as u64, spec));
        buf.copy_interleaved_ref(decoded);
        let chunk_start = pending.len();
        pending.extend(
            buf.samples()
                .chunks_exact(channels)
                .map(|f| f.iter().sum::<f32>() / channels as f32),
        );
        total_in += pending.len() - chunk_start;

        if rate == SAMPLE_RATE {
            write_pcm16_samples(
                &mut writer,
                &pending[pending_pos..],
                &mut skip_delay,
                &mut written,
                None,
                &mut silences,
            )?;
            pending.clear();
            pending_pos = 0;
        } else {
            let rs = match resampler.as_mut() {
                Some(r) => r,
                None => {
                    let r = FftFixedIn::<f32>::new(rate, SAMPLE_RATE, 4096, 2, 1)
                        .map_err(|e| fail_rs(&e))?;
                    skip_delay = r.output_delay();
                    resampler.insert(r)
                }
            };
            while pending.len() - pending_pos >= rs.input_frames_next() {
                let need = rs.input_frames_next();
                let resampled = rs
                    .process(&[&pending[pending_pos..pending_pos + need]], None)
                    .map_err(|e| fail_rs(&e))?;
                write_pcm16_samples(
                    &mut writer,
                    &resampled[0],
                    &mut skip_delay,
                    &mut written,
                    None,
                    &mut silences,
                )?;
                pending_pos += need;
            }
            if pending_pos == pending.len() {
                pending.clear();
                pending_pos = 0;
            } else if pending_pos >= 16_384 {
                pending.drain(..pending_pos);
                pending_pos = 0;
            }
        }
    }

    if total_in == 0 {
        let _ = std::fs::remove_file(dest);
        return Err("file không có âm thanh".into());
    }

    if let Some(rs) = resampler.as_mut() {
        let expected = total_in * SAMPLE_RATE / rate;
        if pending_pos < pending.len() {
            let tail = rs
                .process_partial(Some(&[&pending[pending_pos..]]), None)
                .map_err(|e| fail_rs(&e))?;
            write_pcm16_samples(
                &mut writer,
                &tail[0],
                &mut skip_delay,
                &mut written,
                Some(expected),
                &mut silences,
            )?;
        }
        let flushed = rs
            .process_partial::<&[f32]>(None, None)
            .map_err(|e| fail_rs(&e))?;
        write_pcm16_samples(
            &mut writer,
            &flushed[0],
            &mut skip_delay,
            &mut written,
            Some(expected),
            &mut silences,
        )?;
    }

    writer
        .flush()
        .map_err(|e| format!("lỗi ghi bộ đệm audio: {e}"))?;
    Ok(Pcm16File {
        path: dest.to_owned(),
        len: written,
        cached_silences: Some(silences.finish()),
    })
}

pub fn decode(path: &Path) -> Result<Vec<f32>, String> {
    decode_native(path).or_else(|error| decode_with_fallback(path).ok_or(error))
}

fn decode_with_fallback(path: &Path) -> Option<Vec<f32>> {
    let dir = tempfile::tempdir().ok()?;
    let wav = dir.path().join("converted.wav");
    if convert_fallback_to_wav(path, &wav) {
        decode_native(&wav).ok()
    } else {
        None
    }
}

fn decode_native(path: &Path) -> Result<Vec<f32>, String> {
    let file = File::open(path).map_err(|e| format!("không mở được file: {e}"))?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let unsupported = |e: SymphoniaError| format!("không đọc được định dạng này: {e}");
    let mut format = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(unsupported)?
        .format;
    let (track, mut decoder) = select_audio_track(format.as_ref())?;

    let mut rate = track.codec_params.sample_rate.unwrap_or(0) as usize;
    let mut mono = Vec::new();
    let mut buffer: Option<SampleBuffer<f32>> = None;
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            // Symphonia reports the end of a stream as an unexpected EOF.
            Err(SymphoniaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                break;
            }
            Err(e) => return Err(format!("lỗi đọc file: {e}")),
        };
        if packet.track_id() != track.id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            // One damaged packet should not lose an hour-long recording.
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(e) => return Err(format!("lỗi giải mã: {e}")),
        };
        let spec = *decoded.spec();
        rate = spec.rate as usize;
        let channels = spec.channels.count();
        let buf = buffer.get_or_insert_with(|| SampleBuffer::new(decoded.capacity() as u64, spec));
        buf.copy_interleaved_ref(decoded);
        mono.extend(
            buf.samples()
                .chunks_exact(channels)
                .map(|f| f.iter().sum::<f32>() / channels as f32),
        );
    }
    if mono.is_empty() {
        return Err("file không có âm thanh".into());
    }
    resample(mono, rate)
}

pub(crate) fn resample(input: Vec<f32>, rate: usize) -> Result<Vec<f32>, String> {
    if rate == SAMPLE_RATE {
        return Ok(input);
    }
    let fail = |e: &dyn std::fmt::Display| format!("lỗi đổi tần số mẫu: {e}");
    let mut resampler =
        FftFixedIn::<f32>::new(rate, SAMPLE_RATE, 4096, 2, 1).map_err(|e| fail(&e))?;
    let expected = input.len() * SAMPLE_RATE / rate;
    let mut out = Vec::with_capacity(expected + 8192);
    let mut rest = &input[..];
    while rest.len() >= resampler.input_frames_next() {
        let (head, tail) = rest.split_at(resampler.input_frames_next());
        out.extend_from_slice(&resampler.process(&[head], None).map_err(|e| fail(&e))?[0]);
        rest = tail;
    }
    // An empty tail (length an exact multiple of the chunk) makes rubato reject the buffer.
    if !rest.is_empty() {
        out.extend_from_slice(
            &resampler
                .process_partial(Some(&[rest]), None)
                .map_err(|e| fail(&e))?[0],
        );
    }
    // Flush what the filter still holds; its delay is dropped so timestamps stay right.
    out.extend_from_slice(
        &resampler
            .process_partial::<&[f32]>(None, None)
            .map_err(|e| fail(&e))?[0],
    );
    let delay = resampler.output_delay();
    Ok(out.into_iter().skip(delay).take(expected).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_tone(path: &Path, rate: u32, channels: u16, seconds: f32) {
        let spec = hound::WavSpec {
            channels,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        for i in 0..(rate as f32 * seconds) as u32 {
            let v = (i as f32 / rate as f32 * 440.0 * std::f32::consts::TAU).sin() * 0.5;
            for _ in 0..channels {
                w.write_sample((v * 32767.0) as i16).unwrap();
            }
        }
        w.finalize().unwrap();
    }

    fn peak_hz(samples: &[f32]) -> f32 {
        let crossings = samples
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count();
        crossings as f32 / (samples.len() as f32 / SAMPLE_RATE as f32)
    }

    #[test]
    fn stereo_44k_becomes_16k_mono_with_same_pitch_and_length() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tone.wav");
        write_tone(&path, 44_100, 2, 3.0);
        let out = decode(&path).unwrap();
        assert_eq!(out.len(), 48_000);
        assert!((peak_hz(&out) - 440.0).abs() < 3.0, "{}", peak_hz(&out));
    }

    #[test]
    fn input_length_that_is_a_multiple_of_the_chunk_resamples() {
        let out = resample(vec![0.0; 4096 * 43], 44_100).unwrap();
        assert_eq!(out.len(), 4096 * 43 * SAMPLE_RATE / 44_100);
    }

    #[test]
    fn already_16k_mono_keeps_every_sample() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tone.wav");
        write_tone(&path, 16_000, 1, 1.0);
        assert_eq!(decode(&path).unwrap().len(), 16_000);
    }

    #[test]
    fn a_file_that_is_not_audio_gives_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.wav");
        std::fs::write(&path, "chỉ là chữ, không phải âm thanh").unwrap();
        assert!(decode(&path).is_err());
    }

    #[test]
    fn streaming_pcm16_decode_matches_in_memory_length_pitch_and_ranges() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("tone.wav");
        let pcm_path = dir.path().join("audio_16k.pcm");
        write_tone(&src, 44_100, 2, 3.0);
        let pcm = decode_to_pcm16(&src, &pcm_path).unwrap();
        assert_eq!(pcm.len(), 48_000);
        let slice = pcm.read_range(8_000, 40_000).unwrap();
        assert_eq!(slice.len(), 32_000);
        assert!((peak_hz(&slice) - 440.0).abs() < 3.0, "{}", peak_hz(&slice));
        assert_eq!(Pcm16File::open_existing(&pcm_path).unwrap().len(), 48_000);
    }

    #[test]
    fn merge_wav_preserves_source_order_and_original_files() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first.wav");
        let second = dir.path().join("second.wav");
        for (path, sample) in [(&first, 1000i16), (&second, -2000i16)] {
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate: 16_000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            };
            let mut writer = hound::WavWriter::create(path, spec).unwrap();
            for _ in 0..16_000 {
                writer.write_sample(sample).unwrap();
            }
            writer.finalize().unwrap();
        }
        let merged = dir.path().join("merged.wav");
        merge_to_wav(&[first.clone(), second.clone()], &merged).unwrap();
        let result = decode(&merged).unwrap();
        assert_eq!(result.len(), 32_000);
        assert!(
            result[..16_000]
                .iter()
                .all(|sample| (*sample - 1000.0 / 32768.0).abs() < 0.001)
        );
        assert!(
            result[16_000..]
                .iter()
                .all(|sample| (*sample + 2000.0 / 32768.0).abs() < 0.001)
        );
        assert!(first.exists() && second.exists());
    }

    #[test]
    fn merge_requires_exactly_two_sources() {
        let dir = tempfile::tempdir().unwrap();
        assert!(merge_to_wav(&[], &dir.path().join("merged.wav")).is_err());
    }
}
