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
