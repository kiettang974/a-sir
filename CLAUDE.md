@AGENTS.md

## Làm việc với Claude Code

- Khi cần viết yêu cầu hoặc tiêu chí nghiệm thu, dùng `ba-requirements` hoặc `ba-kit-ac` nếu có trong phiên.
- Khi thay đổi giao diện Rust native, kiểm tra bằng `cargo check -p asr-studio` và smoke test trên macOS/Windows. Không còn frontend web hoặc Tauri IPC.
- Khi báo kết quả, ghi lệnh đã chạy và phần còn cần kiểm chứng theo [quy trình kiểm tra](AI/rules/WORKFLOW.md).
