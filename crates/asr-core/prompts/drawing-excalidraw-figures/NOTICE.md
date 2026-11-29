# Nguồn và phạm vi port

Bộ quy tắc vẽ và renderer Rust trong `crates/asr-core` được xây dựng dựa trên `nv-minh/drawing-excalidraw-figures`, một dự án MIT: https://github.com/nv-minh/drawing-excalidraw-figures

`ve_engine.rs` là bản port Rust native của engine upstream; prompt tại `crates/asr-core/src/diagram.rs` diễn đạt lại workflow sáu bước để chạy với renderer Rust, không gọi Playwright/Chromium. Repo upstream được clone riêng tại `~/.claude/skills/drawing-excalidraw-figures` và không bị chỉnh sửa.

Giữ thông báo bản quyền/điều khoản MIT đi kèm khi phân phối phần port này.
