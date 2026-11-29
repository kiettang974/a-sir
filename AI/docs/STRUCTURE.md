# Bản đồ mã nguồn ASR Studio

Cập nhật bản đồ khi thêm, đổi tên hoặc xoá mô-đun hay điểm vào được mô tả tại đây.

## 1. Tổng quan

A-Sir chép lời tại máy trên macOS và Windows. Giao diện desktop được viết bằng Rust với egui/eframe; executable không dùng Tauri, WebView hoặc Chromium.

- `crates/asr-core`: nghiệp vụ chép lời, hàng đợi, model, AI, tệp cuộc họp và xuất kết quả; không phụ thuộc giao diện.
- `app`: giao diện native, tích hợp API hệ điều hành và gọi trực tiếp `asr-core`.

Luồng chép lời:

```text
Chọn/kéo tệp → JobRunner → giải mã và chia audio → WhisperCpp + Silero VAD
     ↓                                                   ↓
 TXT + SRT ← ghi kết quả nguyên tử ← checkpoint/resume và cập nhật trạng thái
     ↓
 UI xem/sửa, phát audio theo mốc, làm sạch, tạo biên bản hoặc sơ đồ
```

## 2. Các mô-đun chính

### `app/src/main.rs`

Điểm vào ứng dụng native. Khởi tạo thư mục dữ liệu, `Workspace`, `ModelStore`, `JobRunner` và cửa sổ eframe. `DesktopApp` sở hữu các màn hình hàng đợi, bản chép, model, ghi âm Apple, biên bản/sơ đồ và cấu hình.

- Chọn tệp và kéo thả dùng đường dẫn hệ điều hành; `rfd` mở hộp thoại native.
- Phát, tạm dừng và tua audio dùng `rodio`, không cần máy chủ loopback hay WebView.
- Công việc AI và tải model chạy ngoài UI thread; kết quả quay lại qua channel để render.
- macOS dùng `caffeinate` khi hàng đợi đang chạy.
- `app/Cargo.toml` chỉ kéo `asr-core`, eframe, rfd, rodio và serde_json. Build app không chạy frontend riêng.

### `crates/asr-core/src`

| File | Sở hữu |
|---|---|
| `jobs.rs` | Hàng đợi, nhóm, worker, tạm dừng/hủy/thử lại, checkpoint/resume và tên tệp không ghi đè |
| `audio.rs`, `transcriber.rs`, `models.rs` | Giải mã audio, Whisper/VAD, danh mục và tải model |
| `transcript.rs`, `output.rs`, `clean.rs` | Bản chép TXT/SRT, sửa nội dung, tệp đi kèm và làm sạch |
| `ai.rs`, `summary.rs`, `context.rs`, `workspace.rs` | Nhà cung cấp AI, hướng dẫn tóm tắt, ngữ cảnh cuộc họp, cấu hình và API key |
| `diagram.rs`, `diagram_render.rs`, `ve_engine.rs` | Sinh sơ đồ, bố cục, SVG, Excalidraw và Draw.io |
| `deliverable.rs`, `excel.rs`, `docx.rs` | Hợp đồng hàng biên bản và xuất Word/Excel |
| `glossary.rs`, `voice_memos.rs` | Từ điển CSV và đọc danh sách Ghi âm trên macOS |

### Tệp ở gốc repo

- `Cargo.toml` khai báo workspace Rust.
- `.cargo/config.toml` đặt các kết quả dò CPU cho build whisper.cpp trên macOS.
- `.github/workflows/ci.yml` chạy fmt, Clippy và test `asr-core`.
- `.github/workflows/release.yml` build app native cho macOS/Windows, đóng gói DMG và executable portable rồi tạo GitHub Release.

## 3. Dữ liệu và thư mục

`app/src/main.rs` giữ tương thích các thư mục dữ liệu của bản trước:

- `Workspace` và hàng đợi: `~/Library/Application Support/com.asir.app` trên macOS, `%APPDATA%\com.asir.app` trên Windows.
- Model: `~/Library/Application Support/asr-studio/models` trên macOS, `%APPDATA%\asr-studio\models` trên Windows.
- Đầu ra: `Documents/ASR Studio`.

`crates/asr-core/src/jobs.rs` sở hữu `jobs.json`, nhóm và checkpoint trong thư mục data. `transcript.rs` lưu bản làm sạch, biên bản, sơ đồ cạnh bản chép tương ứng. `workspace.rs` lưu cấu hình AI, API key, glossary, profile, template và ngữ cảnh cuộc họp.

## 4. Điểm vào theo tác vụ

| Thay đổi | Bắt đầu từ |
|---|---|
| Hàng đợi, nhóm, resume, tên tệp | `crates/asr-core/src/jobs.rs`, UI tại `app/src/main.rs` |
| Phát/sửa bản chép | `crates/asr-core/src/transcript.rs`, `app/src/main.rs` (`render_transcript`) |
| Tải/chọn model | `crates/asr-core/src/models.rs`, `app/src/main.rs` (`render_models`) |
| Provider, glossary, style, key | `crates/asr-core/src/ai.rs`, `crates/asr-core/src/workspace.rs`, `app/src/main.rs` (`render_settings`) |
| Làm sạch bằng luật hoặc AI | `crates/asr-core/src/clean.rs`, UI tại `render_transcript` |
| Ngữ cảnh và tệp đính kèm | `crates/asr-core/src/context.rs`, UI tại `render_meeting` |
| Biên bản, profile, xuất Word/Excel | `crates/asr-core/src/summary.rs`, `workspace.rs`, `docx.rs`, `excel.rs`; UI tại `render_meeting` |
| Sinh và xuất sơ đồ | `crates/asr-core/src/diagram.rs`, `diagram_render.rs`; UI tại `render_meeting` |
| Ghi âm Apple | `crates/asr-core/src/voice_memos.rs`, UI tại `render_voice_memos` |
| Dung lượng và dọn tệp | `crates/asr-core/src/workspace.rs`, UI tại `render_settings` |
| UI native/accessibility | `app/src/main.rs`; widget egui dùng cây trợ năng AccessKit |

## 5. Kiểm tra

- Rust UI, lệnh hệ điều hành, model và tích hợp app: `cargo check --workspace --all-targets`.
- Quy tắc chất lượng: `cargo fmt --all -- --check` và `cargo clippy --workspace --all-targets -- -D warnings`.
- Nghiệp vụ core: `cargo test -p asr-core`.
- Kiểm tra build desktop trên macOS và Windows; xác nhận IME tiếng Việt, screen reader, playback/seek và hộp thoại native trên từng OS.
- Benchmark model phải giữ nguyên audio, VAD và cấu hình máy; xem [quy trình kiểm tra](../rules/WORKFLOW.md).