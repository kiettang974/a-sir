# Giao diện MCP Apps của ASR Studio

Ba công cụ đọc dùng chung tài nguyên `ui://asr-studio/meeting-v2.html`.
Server nạp `meeting.html` khi khởi động. Máy chạy server cần Python SDK MCP từ 2.3.0 và không cần Node khi đã có tệp này.

- `get_meeting_note` mở các mục thảo luận, nội dung đã chốt, công việc và quyết định còn chờ. Mở Trích dẫn để xem bằng chứng nếu có.
- `list_action_items` cho phép tìm kiếm, lọc theo người phụ trách và thời hạn trong kết quả đã trả về. Muốn có cả mục chờ quyết định, gọi với `only_unassigned=false`.
- `get_diagram` dùng SVG trong `_meta.diagramSvg`. Phóng to rồi kéo hoặc cuộn để di chuyển. Chọn phiên bản bằng đối số `variant` khi gọi công cụ.

Nếu client hỗ trợ gọi công cụ từ MCP Apps (`serverTools`), mỗi cửa sổ đang hiển thị kiểm tra thay đổi sau mỗi 10 giây. Chọn **Tải lại** để đọc ngay. Khi lỗi, dùng **Tải lại** hoặc mở lại giao diện. Trong lúc chọn bản khôi phục, cập nhật tự động tạm dừng. Thao tác ghi cần quyền của client.

- Chọn **Hoàn thành** hoặc **Mở lại** để cập nhật một việc trong biên bản.
- Chọn **Lịch sử** trên biên bản hoặc sơ đồ, chọn phiên bản rồi xác nhận khôi phục. Bản hiện tại được lưu vào lịch sử trước khi thay thế.
- Nếu có xung đột, tải lại và đối chiếu trước khi sửa tiếp.

Client chỉ hiển thị kết quả vẫn có thể đọc và ghi qua lệnh MCP trong chat. Các tin nhắn và bản xem tĩnh đã gửi không tự thay đổi.

## Phát triển

Trong thư mục views, chạy `npm ci`, `npm run build`, rồi `npm test`. Test dùng Python tại ../.venv/bin/python và Google Chrome. Đặt biến PYTHON hoặc CHROMIUM nếu dùng đường dẫn khác. Test tạo bản ghi giả trong thư mục tạm và dùng iframe mô phỏng host. Sau khi build, kết nối lại server trong client để nạp giao diện mới.
