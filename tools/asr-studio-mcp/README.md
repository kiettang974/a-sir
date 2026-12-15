# ASR Studio MCP

Máy chủ Python chạy riêng với ứng dụng desktop. Cần Python 3.11 trở lên, uv, Node.js và npm. Từ thư mục này, chạy

```sh
uv sync --frozen
npm --prefix views ci
npm --prefix views run build
```

Trong client MCP, chọn stdio, dùng đường dẫn tuyệt đối tới `.venv/bin/python` (Windows dùng `.venv/Scripts/python.exe`) làm lệnh và đường dẫn tuyệt đối tới `server.py` làm đối số. Kết nối lại sau mỗi lần cập nhật. Nếu cài theo đường dẫn mặc định mà ứng dụng kiểm tra, đặt thư mục này ở `~/tools/asr-studio-mcp`.

Mặc định server đọc `~/Documents/ASR Studio`. Đặt biến môi trường `ASR_STUDIO_DIR` nếu muốn chọn thư mục khác. Client có thể nhận nội dung bản ghi qua kết quả công cụ. Chỉ kết nối client tin cậy và xem lại quyền gọi công cụ vì server còn hỗ trợ nhập văn bản, lưu kết quả và xuất tệp. Dùng stdio trên máy cá nhân, không công khai cổng HTTP.

Thử yêu cầu “Hiển thị biên bản gần nhất”. Ba công cụ đọc có giao diện tương tác khi client hỗ trợ MCP Apps. Nếu chưa build giao diện, server vẫn trả dữ liệu văn bản. Xem [hướng dẫn kiểm thử](views/README.md).

## Đồng bộ trên cùng máy

Desktop và MCP cần trỏ đến cùng thư mục đầu ra. Với bản ghi đã có trong hàng đợi, Desktop kiểm tra biên bản và sơ đồ đang mở khoảng 2 giây một lần. Khi đang sửa, Desktop giữ bản nháp. Sao chép phần cần giữ trước khi huỷ để tải bản mới. Tệp văn bản nhập riêng từ MCP không tự tạo mục mới trong hàng đợi Desktop.

1. Đọc bằng `get_meeting_note` hoặc `get_diagram`. Lấy `revision` của bản vừa đọc.
2. Khi thay thế toàn bộ bằng `save_meeting_note` hoặc `save_diagram`, truyền `expected_revision`. Chỉ bỏ qua khi tạo mới. Để sửa riêng một việc, dùng `update_action` với chỉ số bắt đầu từ 0 và phiên bản vừa đọc. Không tự thử lại với phiên bản mới khi có xung đột.
3. Gọi `document_history` với `recording_id` và `kind` là `note` hoặc `diagram`. Gọi `restore_document` với cùng thông tin, `version` đã chọn và `expected_revision` của bản hiện tại.

Bản cũ nằm trong thư mục ẩn `.asr-history` cạnh tệp, theo tên tệp JSON. Lịch sử có nội dung cuộc họp, tồn tại sau khi xóa hoặc đổi tên tệp gốc và chưa tự dọn. Khi chuyển hoặc xóa dữ liệu, xử lý cả lịch sử tương ứng. Tệp JSON là nguồn chính. Mỗi tệp được thay thế riêng, nếu máy tắt đột ngột giữa hai lần ghi thì trang HTML có thể lệch với JSON.
