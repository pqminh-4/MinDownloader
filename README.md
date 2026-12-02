<div align="center">
  <img src="./public/logo-192.png" alt="Min Downloader — Aurora Prism Logo" width="96" height="96" />
  <h1>Min Downloader</h1>
  <p><strong>Trình tăng tốc tải xuống đa luồng thế hệ mới cho Windows — Kính mờ Futuristic Glassmorphism (Raycast / Linear)</strong></p>

  <p>
    <img src="https://img.shields.io/badge/Tauri-v2-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri v2" />
    <img src="https://img.shields.io/badge/Rust-Engine-F74C00?style=flat-square&logo=rust&logoColor=white" alt="Rust" />
    <img src="https://img.shields.io/badge/React-19%20%2B%20TypeScript-61DAFB?style=flat-square&logo=react&logoColor=black" alt="React 19" />
    <img src="https://img.shields.io/badge/Tailwind%20CSS-v4-38BDF8?style=flat-square&logo=tailwindcss&logoColor=white" alt="Tailwind CSS v4" />
    <img src="https://img.shields.io/badge/Platform-Windows%20x64-0078D4?style=flat-square&logo=windows&logoColor=white" alt="Windows x64" />
  </p>

  <p>
    <a href="https://github.com/pqminh-4/MinDownloader/releases/latest"><strong>⬇️ Tải bản cài đặt Windows mới nhất (Releases)</strong></a>
  </p>
</div>

---

**Min Downloader** là ứng dụng tăng tốc tải xuống đa luồng mã nguồn mở thay thế **Internet Download Manager (IDM)** trên Windows. Ứng dụng kết hợp lõi tải đa phân đoạn viết bằng **Rust**, giao diện kính mờ **Obsidian Aurora (Dark) & Frosted Mica Pearl (Light)** chuẩn Windows 11 Mica / Windows 10 Acrylic, **Command Palette (`Ctrl+K`)**, tiện ích trình duyệt **Chrome / Edge MV3** và **Trình cài đặt Full-Glassmorphism (`GlassSetup.exe`)**.

## Tính năng nổi bật

- **Động cơ 32-Luồng Dynamic Split + Zero-Merge `.minpart` IO**: Tải song song 8–32 kết nối HTTP `Range`, tự động chẻ đôi phân đoạn đang tải chậm giữa chừng (*Mid-Flight Work-Stealing Split*) và ghi trực tiếp đúng vị trí byte (`FileExt::seek_write`) giúp hoàn tất tệp hàng chục GB tức thì (`0ms` ghép tệp, không tốn gấp đôi dung lượng ổ đĩa).
- **Giao diện Futuristic Glassmorphism (Raycast / Linear)**: Cửa sổ không viền (*Frameless*) tích hợp vật liệu kính mờ **Windows Mica / Acrylic** thật, viền sáng hairline cực quang, đồ thị tốc độ Bezier phát sáng, chuyển đổi tức thì giữa **Obsidian Aurora (Tối)** và **Frosted Mica Pearl (Sáng)** cùng song ngữ **Tiếng Việt / Tiếng Anh**.
- **Raycast Command Palette (`Ctrl+K`)**: Tìm kiếm và thực thi mọi lệnh hoặc chuyển nhanh đến bất kỳ tác vụ tải nào chỉ bằng bàn phím.
- **Pause / Resume An toàn & Làm mới Link hết hạn**: Lưu trạng thái phân đoạn theo thời gian thực vào **SQLite WAL**, tự động phục hồi sau sự cố mất điện/tắt máy và cho phép cập nhật URL mới khi link tải hết hạn (`HTTP 403/410`).
- **Tiện ích Mở rộng Chrome / Microsoft Edge / Brave / Cốc Cốc (Manifest V3)**: Tự động bắt liên kết kèm `Cookie`, `Referer`, `User-Agent` (nhấn giữ `Alt` khi click để tạm bỏ qua), menu chuột phải và nút nổi **Shadow-DOM "Tải Video · Min Downloader"** tự bắt luồng HLS (`.m3u8`), DASH (`.mpd`), MP4.
- **Media & Streaming Grabber (`yt-dlp` + `FFmpeg`)**: Tải video 4K/8K, tách âm thanh MP3/FLAC, nhúng phụ đề và ghép luồng tự động (có sẵn nút tải `yt-dlp.exe` 1-Click).
- **Hàng đợi, Lập lịch Khung giờ Đêm, Batch Wildcard & Checksum**: Hỗ trợ mẫu `[01-50]` / `[a-z]`, xác thực mã băm `SHA-256` / `BLAKE3` / `MD5`, giới hạn tốc độ *Token Bucket*, chạy nền **System Tray**, theo dõi **Clipboard** và cửa sổ nổi **Mini Dropzone**.
- **Trình Cài đặt Full-Glassmorphism (`GlassSetup.exe`)**: Cửa sổ cài đặt kính mờ `780×540` song ngữ Việt–Anh, cho phép chọn cài *Chỉ cho tôi* (không cần Admin UAC) hoặc *Tất cả người dùng* (`Program Files`), tự động giải nén và hướng dẫn cài nhanh tiện ích trình duyệt chỉ với 1 chạm.

---

## Cài đặt nhanh cho người dùng Windows

1. Tải về tệp **`Min Downloader_1.0.1_x64-GlassSetup.exe`** từ mục [**Releases**](https://github.com/pqminh-4/MinDownloader/releases/latest) (hoặc bản dự phòng NSIS `-setup.exe` / WiX `.msi`).
2. Mở file cài đặt, chọn **Chỉ cho tôi** *(khuyên dùng, cài nhanh không cần UAC)* hoặc **Tất cả người dùng**, sau đó nhấn **Cài đặt ngay**.
3. Ở màn hình **Hoàn tất**, nhấn **Mở thư mục** trong thẻ *Tiện ích Trình duyệt* → mở `chrome://extensions` hoặc `edge://extensions` → bật **Developer mode** → chọn **Load unpacked** vào thư mục `browser-extension` vừa được giải nén sẵn.
4. *(Ghép đôi bảo mật lần đầu)* Mở **Min Downloader Desktop → Cài đặt → Extension Hub** → **Chép Token**, rồi mở **Popup tiện ích** trên trình duyệt để dán mã `X-Min-Token` và nhấn **Lưu & Kiểm tra kết nối**.

---

## Kiến trúc dự án

```text
MinDownloader/
├── src/                  # Giao diện React 19 + TypeScript + Tailwind CSS v4 + Motion
├── src-tauri/            # Lõi Rust Tauri v2 (Dynamic Multi-Segment Engine, SQLite WAL, RPC, Tray, NSIS/WiX)
├── browser-extension/    # Tiện ích trình duyệt Chrome / Edge Manifest V3
├── installer-ui/         # Trình cài đặt độc lập Full-Glassmorphism (Tauri v2 + React)
├── design/               # Tài nguyên vector thương hiệu (Aurora Prism Logo) & đồ họa NSIS/WiX
└── scripts/              # Script tự động sinh icon đa tầng, tài nguyên bộ cài và đóng gói payload
```

---

## Hướng dẫn cho Nhà phát triển

### Yêu cầu môi trường
- **Node.js** `>= 20` & **pnpm** `>= 9`
- **Rust** (stable toolchain + MSVC Build Tools trên Windows)
- **Python 3.10+** với `Pillow` *(chỉ cần khi tái sinh icon / đóng gói `GlassSetup.exe`)*

### 1. Chạy chế độ phát triển (Desktop Live Reload)
```powershell
pnpm install
pnpm tauri dev
```

Xem trước riêng giao diện Trình cài đặt (`http://localhost:1425`):
```powershell
pnpm run installer:dev
```

### 2. Chạy bộ kiểm thử tự động
```powershell
# Kiểm thử lõi Rust (18 unit tests: Dynamic Split, Zero-Merge IO, Resume, Checksum, Scheduler, RPC...)
cargo test --manifest-path src-tauri/Cargo.toml

# Kiểm thử kiểu TypeScript, Vitest, Build Frontend & Extension
pnpm run typecheck
pnpm run test
pnpm run build
pnpm run ext:build
```

### 3. Đóng gói toàn bộ bộ cài đặt Windows (1 lệnh duy nhất)
```powershell
pnpm run package:all
```
Lệnh trên sẽ tự động build Browser Extension → ứng dụng chính + bộ cài NSIS/WiX → nhúng payload → biên dịch và xuất bản toàn bộ tệp phát hành tại `src-tauri/target/release/bundle/`:
- `Min Downloader_<version>_x64-GlassSetup.exe` *(Full-Glassmorphism Standalone Installer)*
- `nsis/Min Downloader_<version>_x64-setup.exe` *(Branded NSIS Installer)*
- `msi/Min Downloader_<version>_x64_en-US.msi` *(Branded WiX MSI Installer)*

---

## Phím tắt nhanh
| Phím tắt | Chức năng |
|---|---|
| `Ctrl + K` | Mở Raycast Command Palette (tìm lệnh & nhảy nhanh tới tác vụ) |
| `Ctrl + N` | Thêm URL tải xuống mới |
| `Ctrl + M` | Mở Media & 4K Stream Grabber (`yt-dlp`) |
| `Ctrl + B` | Mở tải hàng loạt Batch Wildcard |
| `Ctrl + Q` | Quản lý Hàng đợi & Lập lịch |
| `Alt + Click` *(trên trình duyệt)* | Tạm bỏ qua bắt link tự động của Extension |
