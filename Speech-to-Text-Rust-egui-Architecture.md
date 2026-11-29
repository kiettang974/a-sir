# Kiến trúc hiện tại của A-Sir

Trạng thái: ứng dụng desktop Rust native, hỗ trợ macOS và Windows.

## Ranh giới

- `app/` là executable eframe/egui. UI gọi trực tiếp `asr-core`, mở hộp thoại hệ thống bằng `rfd`, phát audio bằng `rodio`, và đưa tác vụ dài sang worker/channel để không chặn luồng vẽ.
- `crates/asr-core/` sở hữu hàng đợi, audio, nhận dạng, model, dữ liệu cuộc họp, AI và định dạng xuất. Crate này không phụ thuộc giao diện.
- App không có Tauri, IPC, WebView, WebKit, Chromium, frontend TypeScript hay bước build Node.js. Tài liệu HTML được tạo để người dùng xuất/lưu không phải giao diện nhúng.

```mermaid
flowchart LR
  UI[egui / eframe] --> CORE[asr-core]
  UI --> OS[Hộp thoại và API hệ điều hành]
  CORE --> AUDIO[Giải mã audio / VAD]
  AUDIO --> ASR[whisper-rs / whisper.cpp]
  CORE --> STORE[Workspace / tệp kết quả]
  CORE --> AI[Nhà cung cấp AI khi người dùng yêu cầu]
```

## Runtime và dữ liệu

- Audio được xử lý tại máy. Chỉ nội dung được người dùng gửi cho tính năng AI mới được chuyển tới provider đã chọn.
- UI không chạy inference, tải model hay gọi mạng đồng bộ. Kết quả worker quay lại qua channel và được lưu bằng workspace hiện có.
- Phát, tạm dừng và tua dùng `rodio`; chọn tệp dùng hộp thoại native. Trên macOS, danh sách Ghi âm dùng API hệ thống phù hợp.
- Giữ nguyên thư mục dữ liệu và định dạng sidecar của phiên bản trước để nâng cấp không làm mất hàng đợi, model, cấu hình và kết quả.

## Build và phân phối

- Workspace gồm `app` và `crates/asr-core`; build bằng Cargo.
- Bản phát hành tạo app bundle macOS và executable Windows. Các target runtime của app là macOS và Windows; không bật backend Linux hoặc browser-link không được dùng.
- Kiểm tra thay đổi bằng `cargo fmt --all -- --check`, `cargo check --workspace --all-targets`, và `cargo clippy --workspace --all-targets -- -D warnings`. Kiểm tra giao diện thực tế trên cả macOS lẫn Windows trước khi phát hành.

## Giới hạn cần giữ rõ

- Không suy ra app nhanh hơn chỉ vì UI dùng Rust; so sánh hiệu năng phải đo trên cùng máy và cùng audio.
- Kiểm tra AccessKit, IME tiếng Việt, phát audio và hộp thoại trên từng nền tảng. Build chéo không thay cho smoke test native.
- Chỉ thêm runtime nhận dạng hoặc thư viện desktop khi có nhu cầu đã xác nhận và có tiêu chí kiểm chứng.
