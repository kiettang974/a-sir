# Quy tắc nghiệp vụ và dữ liệu

## Chép lời và lưu kết quả

- Giải mã và nhận dạng âm thanh tại máy. `JobRunner` xử lý mỗi lần một việc và lưu các khúc đã hoàn thành vào checkpoint để chạy tiếp.
- Phiên ghi âm trực tiếp chỉ bắt đầu sau thao tác của người dùng, lưu WAV gốc trong thư mục dữ liệu ứng dụng và gắn ngôn ngữ, loại nội dung, tuỳ chọn số người nói vào Job. Bản preview được chép theo cửa sổ 12 giây, xếp hàng không bỏ đoạn và giữ kết quả đã xong để dùng lại. Khi dừng, chỉ cửa sổ còn thiếu hoặc lỗi mới được chép lại; WAV gốc vẫn là nguồn chuẩn.
- Khi bật tách người nói, model segmentation và embedding được tải từ nguồn đã ghim revision, kiểm tra SHA-256 rồi chạy offline. Bản đồ thời gian/người nói được lưu cạnh WAV để Job gắn nhãn vào từng đoạn chép lời.
- Dùng quy tắc đặt tên của `output` và `transcript` để giữ các tệp chép lời đã có khi xuất thêm bản mới.
- Khi thay model chép lời, kiểm tra hành vi resume. Checkpoint hiện nhận diện file nguồn bằng kích thước và thời điểm sửa. Một job tiếp tục sau khi đổi model cần giữ cùng model từ đầu hoặc chạy lại các khúc đã chép bằng model khác.
- Mốc giờ trong bản chép lời và bảng biên bản phục vụ nghe lại. Cấu hình mặc định lấy mốc đoạn từ vùng tiếng nói do VAD phát hiện.
- Kiểu chép lời mặc định gồm Standard, Verbatim, Clean & Readable, Unclear Audio, Interview / Q&A, Customer Support Call, Technical, Legal, Medical, Financial và Bilingual. Cấu hình lưu trong `asr.json` và được snapshot vào mỗi job mới; prompt context chạy cùng engine local, không gửi audio ra mạng. Retry và rerun giữ kiểu của job.

## Tóm tắt và tích hợp AI

- Khi người dùng chạy làm sạch bằng AI, tạo tóm tắt hoặc tạo sơ đồ, yêu cầu có thể gửi bản chép lời và thuật ngữ. Làm sạch bằng AI dùng ghi chú và tệp đính kèm nếu có. Khi tóm tắt, tài liệu kèm được gửi theo lựa chọn trên form và cấu hình mẫu quyết định các cột cung cấp cho AI. Khi bật tự chuyển, yêu cầu có thể được thử lại qua nhà cung cấp khác đã cài key. Dùng dữ liệu giả lập khi kiểm thử API, UI hoặc phát lại fixture.
- API key do `Workspace` quản lý qua `ApiKeys`. Payload cấu hình lên UI chỉ chứa gợi ý đã che key.
- Glossary được đưa vào prompt tóm tắt. Bản chép lời gốc là đầu vào riêng cho thao tác làm sạch và đối chiếu.
- Bảng sao chép để gửi đi chứa các mục đã chốt. Mục cần xác nhận ở lại trong bản nháp để người dùng xử lý.
- Bốn profile tích hợp cho Họp, Phỏng vấn, Ghi chú cá nhân và Bài giảng cung cấp hướng dẫn và tiêu đề phần riêng. Lựa chọn profile được lưu trong bản nháp; file profile Markdown riêng vẫn được giữ như profile tùy chỉnh.
- Cấp quyền phát audio cho từng file nguồn của job qua `allow_job_audio` và giữ quyền plugin trong `app/capabilities/default.json`.

Xem [bản đồ mã nguồn](../docs/STRUCTURE.md) để định vị các mô-đun và lệnh.
