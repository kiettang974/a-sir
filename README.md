# A-Sir

A-Sir chép lời tiếng Việt ngay trên máy bạn. Từ bản chép lời, app nhờ AI tạo biên bản cuộc họp và xuất ra Word hoặc Excel. Chạy trên macOS và Windows.

## Cài đặt

Vào trang [Releases](../../releases) và tải bản phù hợp:

| Hệ điều hành | File cần tải |
| --- | --- |
| macOS 13 trở lên | `A-Sir-Rune-macOS.dmg` |
| Windows 10/11 (64-bit) | `A-Sir-Rune-Windows.exe` |

**macOS:** mở DMG, kéo `A-Sir-Rune.app` vào Applications. Mở Terminal và dán lệnh sau:

```bash
xattr -dr com.apple.quarantine "/Applications/A-Sir-Rune.app"
```

Sau đó mở A-Sir từ Applications. Bản tải về chưa được Apple notarize.

**Windows:** tải và chạy `A-Sir-Rune-Windows.exe`.

Lần đầu mở, A-Sir hướng dẫn tải model chép lời và cho phép bỏ qua bước nhập API key. Sau đó, bạn có thể thêm key của Gemini, ChatGPT hoặc Claude trong **Cấu hình → Tài khoản AI**. Để kiểm tra phiên bản mới, mở **Cấu hình → Cập nhật**.

## Tự build từ mã nguồn

Bạn cần Rust, Node.js 20.19 trở lên trong nhánh 20 hoặc 22.12 trở lên, pnpm và CMake.

```bash
git clone https://github.com/kiettang974/a-sir.git
cd a-sir/ui && pnpm install && cd ../app
../ui/node_modules/.bin/tauri build
```

- **macOS:** cài Xcode Command Line Tools trước (`xcode-select --install`).
- Trên Windows, cài Visual Studio Build Tools với workload C++, LLVM và Vulkan SDK. Đặt `LIBCLANG_PATH` trỏ tới thư mục `bin` của LLVM.

Bộ cài nằm trong `target/release/bundle/`. Chạy thử khi đang phát triển: `../ui/node_modules/.bin/tauri dev`.

## Dữ liệu lưu ở đâu

| Dữ liệu | macOS | Windows |
| --- | --- | --- |
| Model chép lời | `~/Library/Application Support/asr-studio/models/` | `%APPDATA%\asr-studio\models\` |
| Cài đặt và hàng đợi | `~/Library/Application Support/com.asir.app/` | `%APPDATA%\com.asir.app\` |
| Bản chép lời và biên bản | `~/Documents/ASR Studio/` | `%USERPROFILE%\Documents\ASR Studio\` |

Gỡ app không xóa các thư mục này. Muốn dọn sạch, hãy xóa chúng bằng tay.

## Xem biên bản trong ứng dụng trò chuyện

[Cài ASR Studio MCP](tools/asr-studio-mcp/README.md) để tra cứu bản ghi, xem biên bản, lọc công việc và đọc sơ đồ. Máy chủ này được cài riêng.
