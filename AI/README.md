# Ngữ cảnh dự án ASR Studio

ASR Studio chép lời tiếng Việt tại máy trên macOS và Windows. App dùng Rust cho giao diện desktop egui/eframe và xử lý nghiệp vụ trong `asr-core`. Không dùng Tauri, WebView hoặc Chromium. Người dùng có thể chọn nhà cung cấp AI để làm sạch bản chép lời, tạo biên bản hoặc vẽ sơ đồ.

| Khi cần | Đọc |
| --- | --- |
| Định vị mô-đun và luồng dữ liệu | [Bản đồ mã nguồn](docs/STRUCTURE.md) |
| Sửa mã, kiểm tra hoặc đánh giá model chép lời | [Quy trình kiểm tra](rules/WORKFLOW.md) |
| Sửa hàng đợi, tích hợp AI hoặc luồng xuất kết quả | [Quy tắc nghiệp vụ và dữ liệu](rules/PLATFORM.md) |
| Thiết kế giao diện native | [Kiến trúc Rust + egui](../Speech-to-Text-Rust-egui-Architecture.md), [DESIGN.md](../DESIGN.md), [PRODUCT.md](../PRODUCT.md) |
| Lọc AI slop (UI, copywriting, accessibility, code) | [Anti-Slop Core](skills/antislop/SKILL.md) và các skill liên quan trong `skills/` |
| Dùng thuật ngữ hoặc ghi quyết định kiến trúc | [Tài liệu miền nghiệp vụ](docs/domain.md) |
| Mở hoặc phân loại issue | [Issue cục bộ](docs/issue-tracker.md), [nhãn triage](docs/triage-labels.md) |
| Xem backlog và lịch sử | [Backlog](BACKLOG.md), [Changelog](../CHANGELOG.md) |
| Cài phụ thuộc hoặc build app | [README của repo](../README.md#tự-build-từ-mã-nguồn) |
