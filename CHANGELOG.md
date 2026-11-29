# Lịch sử cập nhật A-Sir

## v0.6.0 (2026-11-29)

- Thay giao diện desktop bằng ứng dụng Rust native. App không còn dùng Tauri, WebView hay Chromium.
- Phát và tua ghi âm trực tiếp trong app, gồm mở theo mốc thời gian trên bản chép.
- Chuyển hàng đợi, quản lý model, cấu hình AI, ngữ cảnh cuộc họp, biên bản, sơ đồ và từ điển thuật ngữ sang giao diện Rust.
- Đồng bộ prompt sơ đồ theo workflow sáu bước của drawing-excalidraw-figures; lưu người đọc, kiến thức nền, caption và giả định, rà lỗi ở hai theme và tự sửa tối đa ba vòng.
- Xuất SVG sáng/tối để người dùng kiểm tra bố cục bằng mắt; các cảnh báo hình còn lại được hiển thị trong app.
- Đóng gói bản Windows dạng `.exe` portable và bản macOS dạng `.dmg`.

## v0.5.7 (2026-11-29)

- Làm gọn màn Bản chép, Bản làm sạch, Biên bản và Sơ đồ. Nút Thêm file nằm ở đầu danh sách bản ghi.
- Chuyển nhóm bằng bàn phím hoặc thao tác chạm. Bản chép, biên bản và sơ đồ đi cùng bản ghi khi chuyển nhóm.
- Hiển thị dữ liệu sẽ gửi cho nhà cung cấp AI trước khi làm sạch, tạo biên bản hoặc tạo sơ đồ. Khi chưa có sơ đồ, bạn có thể chọn kiểu trước rồi bấm Tạo sơ đồ để gửi yêu cầu.
- Cải thiện độ tương phản, nhãn ô nhập, thao tác đóng hộp thoại bằng Escape và bố cục khi thu hẹp cửa sổ.

## v0.5.1 (2026-11-27)

### Tính năng mới
- A-Sir lưu các kiểu sơ đồ đã vẽ cho từng bản ghi. Mục có nhãn `Đã có` trong menu chọn kiểu sẽ mở lại ngay mà không cần gọi AI.
- Trong mục `Cần xác nhận`, bấm `Xem trên biểu đồ` để cuộn tới nút tương ứng. Khung nét đứt xanh và hai nhịp rung nhẹ giúp định vị nút, kể cả khi phóng to.
- Bản ghi mới mặc định dùng `Không vẽ trên sơ đồ` cho mục `Cần xác nhận`. Bạn có thể bật nhánh nét đứt khi cần.

### Cải thiện & sửa lỗi
- Tóm tắt tiếp tục chạy khi bạn chuyển tab hoặc mở bản ghi khác. Cả ba tab xử lý bằng AI giữ bộ đếm, hiển thị tiến độ và thời gian còn lại, rồi tự lưu kết quả.
- Khi mở `2. Bản làm sạch` lần đầu, màn hình hiển thị nút `Chạy làm sạch`.
- Khung xem trước báo đang tải khi bạn đổi kiểu hoặc tạo lại sơ đồ.
- Sơ đồ Swimlane tách điểm xuất phát và độ cao của các nhánh rời cùng một hộp. Khoảng cách giữa các hàng tối thiểu 52 px. Nhãn của mũi tên dọc ngắn nằm bên cạnh để tránh che đầu mũi tên.
- Đồng bộ nhãn điều hướng `1. Bản chép`, `2. Bản làm sạch`, `3. Tóm tắt`, `4. Sơ đồ` và `Tài liệu kèm`. Nút dẫn tới tài liệu kèm cũng dùng tên mới.

## v0.5.0 (2026-11-27)

### Tính năng mới
- Màn hình chào gồm ba bước. Hướng dẫn nhanh giới thiệu năm thao tác từ thêm bản ghi đến xuất biên bản và vẽ sơ đồ. Bấm `?` ở cuối thanh bên để xem lại.
- Chuyển trực tiếp giữa `1. Bản chép`, `2. Làm sạch`, `3. Tóm tắt`, `4. Sơ đồ` và `Tài liệu kèm` trên cùng một màn hình.
- Bấm mốc giờ, chẳng hạn `00:54`, để nghe lại đúng đoạn. Bấm vào chữ để sửa. A-Sir tự lưu nội dung và giữ nguyên mốc giờ.
- Bộ vẽ có 16 mẫu minh họa, gồm Swimlane, Sequence, vòng đời trạng thái, Trước – Sau, phễu, ma trận 2×2, biểu đồ KPI, vòng lặp nhân quả và bản đồ khái niệm. Có bốn cách hiển thị mục `Cần xác nhận`. Xuất tệp `.drawio` để chỉnh sửa tiếp trong draw.io.

### Cải thiện & sửa lỗi
- Chép lời nhanh hơn và dùng ít RAM hơn với tệp dài. A-Sir bật Flash Attention cho Whisper, ưu tiên Metal trên macOS hoặc Vulkan trên Windows và dùng CPU khi máy không có GPU. Các đoạn 15 phút dùng chung trạng thái model và Silero VAD. Âm thanh được giải mã từng phần vào bộ đệm trên đĩa.
- `Tạo lại tóm tắt` là nút chính trên màn hình Tóm tắt. `Chép email` nằm cạnh `Excel` và `Word`.
- Khung xem sơ đồ cao 70% màn hình và tô vàng các nút có dấu `?`. Mục `Cần xác nhận` có thể thu gọn, kể cả khi phóng to. Đã bỏ nút `Chỉ lọc tại máy`.
- Sửa lỗi chữ dài tràn khỏi cột trong sơ đồ Swimlane. Chữ trong hộp và hình thoi tự xuống dòng.
- Chú thích nút hiện ngay trên macOS và không che menu đang mở.
- Bỏ ô nhập trống phía trên bảng biên bản và rút gọn phần giải thích trong Cài đặt.

## v0.4.8 (2026-11-27)

- Bộ vẽ sơ đồ chạy bằng Rust, hỗ trợ nét vẽ tay Excalidraw, 188 biểu tượng hạ tầng và kiểm tra bố cục tự động.
- Xem sơ đồ phóng to và điều chỉnh mức thu phóng ngay trên khung xem.
