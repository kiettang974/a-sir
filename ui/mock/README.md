# Bản xem trước giao diện trên trình duyệt
Thư mục này giả lập các API của Tauri (`@tauri-apps/...`) để xem và chụp màn hình giao diện trong trình duyệt thường, không cần chạy app.
Chạy: `pnpm --dir ui preview:mock` rồi mở http://localhost:5180/ (cấu hình ở `ui/vite.preview.config.ts`).
Các tham số URL gồm `?state=first-run`, `?state=empty`, `?keys=none`, `?note=saved`, `?paused=1`, `?tick=0` và `?open=reader|note|settings`. Với trình duyệt chạy hoặc giả lập macOS, dùng `?open=memos` và `memos=denied|failed|empty` để thử màn Ghi âm.

Dữ liệu trong `fixtures.ts` là dữ liệu giả lập.
