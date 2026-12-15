# Giao diện MCP Apps của ASR Studio

Ba công cụ đọc dùng chung tài nguyên `ui://asr-studio/meeting-v1.html`.
Server nạp `meeting.html` khi khởi động. Máy chạy server cần Python SDK MCP từ 2.3.0 và không cần Node khi đã có tệp này.

- `get_meeting_note` mở các mục thảo luận, nội dung đã chốt, công việc và quyết định còn chờ. Mở Trích dẫn để xem bằng chứng nếu có.
- `list_action_items` cho phép tìm kiếm, lọc theo người phụ trách và thời hạn trong kết quả đã trả về. Muốn có cả mục chờ quyết định, gọi với `only_unassigned=false`.
- `get_diagram` dùng SVG trong `_meta.diagramSvg`. Phóng to rồi kéo hoặc cuộn để di chuyển. Chọn phiên bản bằng đối số `variant` khi gọi công cụ.

Giao diện chỉ đọc dữ liệu từ kết quả công cụ. Giao diện không gửi yêu cầu mạng hay gọi thêm công cụ. Client không hỗ trợ MCP Apps vẫn nhận văn bản JSON và structuredContent.

## Phát triển

Trong thư mục views, chạy `npm ci`, `npm run build`, rồi `npm test`. Test dùng Python tại ../.venv/bin/python và Google Chrome. Đặt biến PYTHON hoặc CHROMIUM nếu dùng đường dẫn khác. Test tạo bản ghi giả trong thư mục tạm và dùng iframe mô phỏng host. Sau khi build, kết nối lại server trong client để nạp giao diện mới.
