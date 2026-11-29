# Làm việc và kiểm tra ASR Studio

1. Đọc [bản đồ mã nguồn](../docs/STRUCTURE.md) và đối chiếu lớp sở hữu hành vi. Đọc [quy tắc dữ liệu](PLATFORM.md) khi sửa luồng audio, bản chép lời, cấu hình AI hoặc tệp đầu ra.
2. Đặt nghiệp vụ trong `asr-core`; đặt giao diện desktop và thao tác hệ điều hành trong `app`.
3. Kiểm tra theo vùng thay đổi và cập nhật bản đồ khi mô-đun hoặc điểm vào thay đổi.

| Vùng thay đổi | Kiểm tra |
|---|---|
| Hàng đợi, tệp đầu ra, model, AI, glossary | `cargo test -p asr-core` |
| Giao diện Rust, lệnh hệ điều hành, phát audio | `cargo check --workspace --all-targets`; smoke test trên macOS và Windows |
| Tài liệu | Kiểm tra liên kết, đường dẫn đúng chữ hoa/thường và lệnh có trong repo |

## Khi đánh giá model chép lời

- Đo bằng `crates/asr-core/examples/bench.rs` trên cùng máy, cùng audio, cùng cấu hình VAD và bản tham chiếu.
- Dùng bản chép đã đối chiếu với audio để tính WER. Benchmark sẵn có báo độ lệch từ với bản do engine cũ tạo và dùng cách chuẩn hoá riêng. Khi cần so với VietAudio, dùng cùng định nghĩa O-WER và N-WER với bảng xếp hạng.
- Chạy ít nhất một file họp dài qua `examples/run_job.rs` hoặc app. Kiểm tra thời gian xử lý, tên riêng, thuật ngữ, số liệu, TXT/SRT và khả năng nghe lại từ mốc trích dẫn.

## Quy ước đánh version và ghi bản mô tả cập nhật

Cập nhật `app/Cargo.toml`, package `asr-studio` trong `Cargo.lock` và `CHANGELOG.md` trước khi tạo bản phát hành:

- **Bản cập nhật nhỏ:** tăng patch `0.Y.X` (tối đa `.10`; vượt thì chuyển `0.(Y+1).0`).
- **Bản cập nhật lớn:** tăng minor `0.Y.0` (tối đa `Y=10`; vượt thì chuyển `1.0.0`).
- Viết changelog bằng tiếng Việt tự nhiên, nêu tính năng và lỗi đã sửa theo góc nhìn người dùng.