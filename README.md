<div align="center">
  <img src="./public/logo-192.png" alt="Min Downloader — Aurora Prism Logo" width="96" height="96" />
  <h1>Min Downloader v1.1.0</h1>
  <p><strong>Trình tăng tốc tải xuống đa luồng thế hệ mới cho Windows — Native Avalonia (.NET 10) + Rust Core</strong></p>

  <p>
    <img src="https://img.shields.io/badge/Avalonia-11%20%2B%20.NET%2010-6366F1?style=flat-square" alt="Avalonia .NET 10" />
    <img src="https://img.shields.io/badge/Rust-min--core%20FFI-F74C00?style=flat-square&logo=rust&logoColor=white" alt="Rust Core" />
    <img src="https://img.shields.io/badge/Extension-Chrome%20%7C%20Edge%20%7C%20Firefox%20MV3-38BDF8?style=flat-square" alt="Extension MV3" />
    <img src="https://img.shields.io/badge/Platform-Windows%20x64-0078D4?style=flat-square&logo=windows&logoColor=white" alt="Windows x64" />
  </p>

  <p>
    <a href="https://github.com/pqminh-4/MinDownloader/releases/latest"><strong>⬇️ Tải bản cài đặt Windows mới nhất (Releases)</strong></a>
  </p>
</div>

---

**Min Downloader** là ứng dụng tăng tốc tải xuống đa luồng mã nguồn mở thay thế **Internet Download Manager (IDM)** trên Windows. Phiên bản **v1.1.0** sử dụng kiến trúc **Native Avalonia (.NET 10 + Skia GPU)** kết nối trực tiếp qua FFI không-IPC tới động cơ tải **Rust (`crates/min-core`)**, kèm tiện ích trình duyệt **Chrome / Edge / Firefox MV3**, trình cài đặt **GlassSetup.exe**, bản **Portable `.zip`** và hỗ trợ **WinGet**.

## Tính năng nổi bật

- **Động cơ 32-Luồng Dynamic Split + Zero-Merge `.minpart` IO**: Tải song song 8–32 kết nối HTTP `Range`, chẻ luồng động giữa chừng (*Mid-Flight Work-Stealing*), ghi đĩa trực tiếp (`seek_write`) với bộ điều tốc FIFO công bằng (*Fair GCRA Speed Limiter*).
- **Bảo mật & Toàn vẹn cấp Production**: Hỗ trợ **Proxy (HTTP/HTTPS/SOCKS5)**, mã hóa mật khẩu/cookies/headers bằng **Windows DPAPI**, **6 thuật toán Checksum** (`CRC32`, `MD5`, `SHA-1`, `SHA-256`, `SHA-512`, `BLAKE3`), **Windows Defender Scan**, **Auto-Extract ZIP chống Zip-Slip**, và cập nhật tự động xác thực chữ ký **Ed25519** chống downgrade.
- **Media & HLS Studio (`yt-dlp` + `FFmpeg` + Native AES-128 HLS)**: Tải video 4K/8K, giải mã HLS AES-128-CBC & `#EXT-X-BYTERANGE`, hỗ trợ **Playlist selector**, chọn nhiều luồng thuyết minh / phụ đề song ngữ `.SRT`, cài đặt **1-Click `yt-dlp` & `FFmpeg`**.
- **Giao diện Native Crystal Studio**: Danh sách tải ảo hóa, sắp xếp/lọc trạng thái, menu chuột phải đầy đủ, **Command Palette sống (`Ctrl+K`)**, cửa sổ tiến độ riêng kiểu IDM với Windows Taskbar Progress, **Windows Toast + âm thanh hoàn tất**, **Import/Export `.txt`/`.ef2`/`.json`**, **SQLite Backup/Vacuum**, và **Chế độ Portable (`portable.flag`)**.
- **Tiện ích Mở rộng Chrome / Edge / Firefox (Manifest V3)**: Đồng bộ tự động ngưỡng kích thước `minSizeBytes`, `Alt+Click` bỏ qua tức thì ở `document_start`, bắt video HLS/DASH/MP4 (hỗ trợ Shadow DOM), điều khiển từng tác vụ trực tiếp trên Popup và **Selective Batch Link Picker**.

---

## Kiến trúc dự án

```text
MinDownloader/
├── crates/min-core/               # Lõi Rust FFI (Engine, HLS/yt-dlp, SQLite WAL + DPAPI, Scheduler, RPC, Updater)
├── apps/min-downloader-avalonia/  # Ứng dụng Desktop chính (Avalonia 11 + .NET 10 + xUnit Tests)
├── browser-extension/             # Tiện ích trình duyệt Chrome / Edge & Firefox Manifest V3
├── installer-ui/                  # Trình cài đặt độc lập GlassSetup.exe (Tauri v2 + Win32 Registry)
├── installer/                     # Kịch bản NSIS Avalonia (`avalonia.nsi`)
├── scripts/                       # Đóng gói Avalonia NSIS, Portable .zip, GlassSetup, latest.json & WinGet
└── src/ & src-tauri/              # Shell Tauri/React legacy (giữ tương thích biên dịch trong workspace)
```

---

## Hướng dẫn cho Nhà phát triển

### Yêu cầu môi trường
- **.NET 10 SDK** (`dotnet --version`)
- **Rust** stable toolchain + MSVC Build Tools
- **Node.js** `>= 20` & **pnpm** `>= 9`
- **Python 3.10+** & **NSIS (`makensis`)** *(khi đóng gói bộ cài Windows)*

### 1. Chạy kiểm thử toàn bộ hệ thống
```powershell
cargo test --workspace
cargo build -p min-core
dotnet test apps/min-downloader-avalonia/MinDownloader.Avalonia.slnx
pnpm run ext:build:firefox
pnpm --dir installer-ui run build
python scripts/generate-updater-manifest.py --self-test
```

### 2. Chạy ứng dụng Avalonia ở chế độ phát triển
```powershell
cargo build -p min-core
dotnet run --project apps/min-downloader-avalonia/MinDownloader.App/MinDownloader.App.csproj
```

### 3. Đóng gói bản phát hành Windows (Avalonia NSIS + GlassSetup + Portable)
```powershell
pnpm run package:avalonia
# Hoặc chỉ tạo bản Portable .zip (có sẵn portable.flag):
pnpm run package:portable
```

---

## Phím tắt nhanh
| Phím tắt | Chức năng |
|---|---|
| `Ctrl + K` | Mở Command Palette (tìm lệnh & nhảy nhanh tới tác vụ) |
| `Ctrl + N` | Thêm URL tải xuống mới |
| `Ctrl + M` | Mở Media & 4K Stream Grabber (`yt-dlp` / HLS / Playlist) |
| `Ctrl + B` | Mở tải hàng loạt Batch Wildcard / Nhập danh sách |
| `Ctrl + Q` | Quản lý Hàng đợi & Lập lịch |
| `Ctrl + ,` | Mở Cài đặt Hệ thống |
| `Space` / `Enter` / `Delete` | Tạm dừng-Tiếp tục / Mở tệp / Xóa tác vụ đang chọn |
| `Alt + Click` *(trình duyệt)* | Tạm bỏ qua bắt link tự động của Extension |
