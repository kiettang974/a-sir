# Cập nhật ứng dụng

A-Sir dùng Tauri Updater trên macOS và Windows. Ứng dụng kiểm tra GitHub Releases sau khi giao diện khởi động; khi có bản mới, người dùng chọn cập nhật và thấy tiến độ tải. macOS cài gói `.app.tar.gz` rồi khởi động lại ứng dụng. Windows dùng NSIS ở chế độ `passive` để trình cài đặt hiện tiến độ và mở lại ứng dụng.

## Khóa ký

- `app/tauri.conf.json` chứa public key. Không thay khóa này sau khi đã phát hành.
- `app/.tauri-updater.key` là private key cục bộ, đã được đưa vào `.gitignore`. Không commit hoặc chia sẻ file này.
- GitHub repository cần secret `TAURI_SIGNING_PRIVATE_KEY` chứa nội dung private key. Có thể thiết lập bằng `gh secret set TAURI_SIGNING_PRIVATE_KEY < app/.tauri-updater.key` sau khi xác thực GitHub CLI.
- Release workflow dừng trước khi tạo release nếu thiếu secret. Các gói cài đặt và `latest.json` đều cần chữ ký để updater xác minh tính toàn vẹn.
- Giữ bản sao an toàn của private key. Nếu mất khóa, các bản đã phát hành không thể nhận bản cập nhật được ký bằng khóa khác.

`v0.9.7` là bản đầu tiên có updater; người dùng bản cũ cần cài bản này một lần theo cách hiện tại. Các bản sau có thể cài qua updater trong ứng dụng.
