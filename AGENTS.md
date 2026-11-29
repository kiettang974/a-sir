# ASR Studio

Ứng dụng desktop chép lời tiếng Việt tại máy bằng Rust, `whisper.cpp` qua `whisper-rs`. Giao diện dùng egui/eframe native, không có WebView hoặc Chromium. Model hiện tại gồm Whisper và Silero VAD.

## Bắt đầu

1. Đọc [mục lục AI](AI/README.md) và [bản đồ mã nguồn](AI/docs/STRUCTURE.md). Khi có ticket, đọc spec và tiêu chí nghiệm thu liên quan trong `.scratch/<feature>/`.
2. Khi repo có `.codegraph/`, dùng `codegraph_explore` hoặc `codegraph explore` trước khi dùng grep, find hoặc đọc source để định vị code. Khi chưa có index, dùng công cụ tìm kiếm của repo.
3. Kiểm chứng thay đổi theo [quy trình kiểm tra](AI/rules/WORKFLOW.md). Cập nhật bản đồ khi thêm, đổi tên hoặc xoá mô-đun hay điểm vào được mô tả tại đó.

## Ranh giới và dữ liệu

- `crates/asr-core/` sở hữu nghiệp vụ chép lời, hàng đợi, model và biên bản, không phụ thuộc UI.
- `app/` là executable egui/eframe, nối giao diện native trực tiếp với `asr-core` và API hệ điều hành.
- Audio được xử lý tại máy. Khi người dùng yêu cầu tạo/làm sạch nội dung bằng AI, app gửi bản chép lời và ngữ cảnh đã chọn đến nhà cung cấp đã cấu hình. Xem [quy tắc nghiệp vụ và dữ liệu](AI/rules/PLATFORM.md).
- Khi đánh giá model chép lời, dùng cùng audio, cấu hình VAD và máy. Dùng bản chép đã đối chiếu với audio để tính WER. Xem [quy trình benchmark](AI/rules/WORKFLOW.md#khi-đánh-giá-model-chép-lời).

## Tài liệu theo công việc

- **Issue và triage.** Lưu issue Markdown trong `.scratch/<feature>/` theo [quy ước issue cục bộ](AI/docs/issue-tracker.md) và [nhãn triage](AI/docs/triage-labels.md).
- **Thiết lập model.** Đọc spec `.scratch/settings-and-models/spec.md` nếu có trước khi sửa quản lý model.
- **Biên bản.** Đọc spec `.scratch/meeting-deliverables/spec.md` nếu có trước khi sửa tóm tắt hoặc xuất Word/Excel.
- **Kiến trúc.** Dùng [thuật ngữ và ADR](AI/docs/domain.md) khi đổi ranh giới mô-đun. Đọc [định hướng Rust + egui](Speech-to-Text-Rust-egui-Architecture.md) để hiểu quyết định và các giới hạn cần theo dõi.