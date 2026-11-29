# Ngữ cảnh dự án ASR Studio

ASR Studio chép lời tiếng Việt tại máy trên macOS và Windows. App dùng Rust và Tauri 2, với giao diện TypeScript thuần chạy qua Vite. Người dùng có thể chọn nhà cung cấp AI để làm sạch bản chép lời, tạo biên bản hoặc vẽ sơ đồ.

| Khi cần | Đọc |
| --- | --- |
| Định vị mô-đun, lệnh Tauri hoặc luồng dữ liệu | [Bản đồ mã nguồn](docs/STRUCTURE.md) |
| Sửa mã, kiểm tra hoặc đánh giá model chép lời | [Quy trình kiểm tra](rules/WORKFLOW.md) |
| Sửa hàng đợi, tích hợp AI hoặc luồng xuất kết quả | [Quy tắc nghiệp vụ và dữ liệu](rules/PLATFORM.md) |
| Thêm, sửa hoặc review phần tử giao diện UI | [Sổ luật UI](rules/DESIGN-DECISIONS.md), [DESIGN.md](../DESIGN.md), [PRODUCT.md](../PRODUCT.md) |
| Lọc AI slop (UI, copywriting, accessibility, mobile, code) | [Anti-Slop Core](skills/antislop/SKILL.md) và bộ skill trong `skills/` (`antislop-ui`, `antislop-copywriting`, `antislop-human`, `antislop-layoutmobile`, `antislop-code`) |
| Dùng thuật ngữ hoặc ghi quyết định kiến trúc | [Tài liệu miền nghiệp vụ](docs/domain.md) |
| Mở hoặc phân loại issue | [Issue cục bộ](docs/issue-tracker.md), [nhãn triage](docs/triage-labels.md) |
| Xem việc đang cân nhắc và lịch sử bộ tài liệu | [Backlog](BACKLOG.md), [Changelog](Changelog/001-2026-11-25-cap-nhat-ngu-canh-asr-studio.md) |
| Cài phụ thuộc hoặc build app | [README của repo](../README.md#tự-build-từ-mã-nguồn) |
