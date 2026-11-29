# A-Sir

A-Sir chép lời tiếng Việt ngay trên máy. Từ bản chép lời, app nhờ AI tạo biên bản cuộc họp và xuất ra Word hoặc Excel. Giao diện desktop viết bằng Rust với egui/eframe; app không dùng WebView hoặc nhúng Chromium. Hỗ trợ macOS và Windows.

## Cài đặt

Vào trang [Releases](../../releases) và tải bản phù hợp:

| Hệ điều hành | File cần tải |
| --- | --- |
| macOS 13.3 trở lên | `A-Sir_*.dmg` |
| Windows 10/11 (64-bit) | `A-Sir_*_Windows.exe` hoặc file `.zip` portable |

**macOS:** mở file `.dmg`, kéo A-Sir vào Applications. Nếu macOS chặn app chưa ký, mở Terminal và chạy:

```bash
xattr -cr "/Applications/A-Sir.app"
```

**Windows:** chạy file `.exe`. File `.zip` chứa cùng ứng dụng portable.

Lần đầu mở, tải model chép lời trong mục **Model**. Sau đó, bạn có thể thêm API key Gemini, ChatGPT hoặc Claude trong **Cấu hình**. Để kiểm tra phiên bản mới, mở **Cấu hình → Kiểm tra bản cập nhật**.

## Tự build từ mã nguồn

Cần Rust stable, CMake, và công cụ build C/C++ của nền tảng. Giao diện không cần Node.js hoặc pnpm.

```bash
git clone https://github.com/kiettang974/a-sir.git
cd a-sir
cargo build --release -p asr-studio
```

- **macOS:** cài Xcode Command Line Tools trước (`xcode-select --install`).
- **Windows:** cài Visual Studio Build Tools với workload C++, LLVM và Vulkan SDK; đặt `LIBCLANG_PATH` trỏ tới thư mục `bin` của LLVM.

Binary nằm ở `target/release/asr-studio` (macOS) hoặc `target/release/asr-studio.exe` (Windows).

## Dữ liệu lưu ở đâu

| Dữ liệu | macOS | Windows |
| --- | --- | --- |
| Model chép lời | `~/Library/Application Support/asr-studio/models/` | `%APPDATA%\asr-studio\models\` |
| Cài đặt và hàng đợi | `~/Library/Application Support/com.asir.app/` | `%APPDATA%\com.asir.app\` |
| Bản chép lời và biên bản | `~/Documents/ASR Studio/` | `%USERPROFILE%\Documents\ASR Studio\` |

Gỡ app không xóa các thư mục này. Muốn dọn sạch, hãy xóa chúng bằng tay.