# Kết quả xử lý audit 002 (2026-11-29)

Đã xử lý 19 mục High, Medium và Low trong [báo cáo ban đầu](audit-002-2026-11-29.md).

| Mục | Thay đổi và kiểm tra |
| --- | --- |
| 1–3 | Chữ phụ, lỗi và cảnh báo đạt lần lượt ít nhất 4,55:1, 4,98:1 và 5,02:1 trên các nền đã đo. Phép đo gồm nền lỗi và cảnh báo sau khi pha alpha. |
| 4 | Viền nút phụ và ô nhập dùng `--control-border`, đạt ít nhất 3,17:1. Các chấm màu nhóm đạt ít nhất 3,88:1 trên nền hàng đợi và nền nhóm đang chọn. |
| 5 | Ô ghi chú trên sơ đồ có viền focus. Trong cửa sổ phóng to, Escape đầu tiên đóng ô ghi chú và Escape tiếp theo đóng hộp thoại. |
| 6 | Tour, thư viện mẫu và cửa sổ xem phóng to dùng `dialog.showModal()`. Đã thử Tab, Escape và trả focus. Trong thư viện, đổi nhóm giữ focus trên tab đã chọn và chọn mẫu trả focus về bộ chọn kiểu. |
| 7–8 | Các điều khiển có kiểu con trỏ theo trạng thái. Đã thử trên nút bị vô hiệu hóa, danh sách chọn và nhãn liên kết. |
| 9 | Khi bật giảm chuyển động, CSS tắt animation và transition. Thao tác định vị trên sơ đồ cuộn tức thì. Đã kiểm tra bằng chế độ mô phỏng trong trình duyệt. |
| 10 | Nội dung chính và hàng đợi có landmark `main` và `aside`. Màn hình lần đầu có landmark `main`. |
| 11–12 | Đã sửa các chuỗi giao diện và tài liệu được nêu trong audit. Luật UI-06 ghi đúng hình thức kiểm tra CSS thủ công đang áp dụng. |
| 13 | Đã bổ sung viewport, dùng `dvh` và tăng vùng bấm của nút biểu tượng lên 44 px ở cửa sổ rộng tối đa 780 px. Tooltip nằm ở cuối khung nhìn khi cửa sổ hẹp. Đã thử ở 320, 780, 781 và 1024 px. |
| 14 | Viền kéo thả và nền bộ đếm nhóm dùng token hiện có. Kiểm tra toàn bộ `var()` trong CSS không phát hiện token thiếu. |
| 15 | Đã bỏ 17 cặp dòng phân cách trang trí trong hai tệp Rust. Diff chỉ chứa 34 dòng comment bị xóa. |
| 16 | Đã viết lại các mục trong changelog và giữ tiền tố `## v<version>` dùng để trích ghi chú phát hành. |
| 17–18 | `DESIGN.md` mô tả bố cục và màu sắc của A-Sir, đồng thời ghi mức Energy, Rhythm và Motion. |
| 19 | Đã kiểm tra nhãn hiển thị cho tên nhóm, tìm hàng đợi, lọc Ghi âm, tìm model và API key lần đầu. Nhãn API key hiện có trong Cấu hình được liên kết với ô nhập. |

`pnpm --dir ui build` và `git diff --check` đều qua. Linter đọc đủ 12 luật trên checkout dùng CRLF. Kiểm thử tương tác dùng Chromium và dữ liệu giả lập, gồm cả nền sáng và nền tối của sơ đồ. Tương tác trong Tauri trên macOS chưa được kiểm tra từ máy Windows này.

`cargo test -p asr-core --offline` qua đủ 153 test trên Windows với trình build Ninja. `cargo fmt --all -- --check` báo khác biệt định dạng có sẵn trong workspace.
