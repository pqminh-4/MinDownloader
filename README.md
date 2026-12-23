<div align="center">
  <img src="./assets/icons/logo-192.png" alt="Min Downloader — Velocity Azure Logo" width="96" height="96" />
  <h1>Min Downloader v2.0.0</h1>
  <p><strong>Trình tăng tốc tải xuống đa luồng thế hệ mới — 100% Pure Rust Native Iced 0.14 (VisionOS Glass)</strong></p>

  <p>
    <img src="https://img.shields.io/badge/UI-Pure%20Rust%20Iced%200.14%20DX12-0EA5E9?style=flat-square&logo=rust&logoColor=white" alt="Pure Rust Iced 0.14" />
    <img src="https://img.shields.io/badge/Core-min--core%20Zero--FFI-F74C00?style=flat-square&logo=rust&logoColor=white" alt="Rust Core" />
    <img src="https://img.shields.io/badge/Extension-Chrome%20%7C%20Edge%20%7C%20Firefox%20MV3-38BDF8?style=flat-square" alt="Extension MV3" />
    <img src="https://img.shields.io/badge/Platform-Windows%2011%20x64-0078D4?style=flat-square&logo=windows&logoColor=white" alt="Windows 11 x64" />
  </p>

  <p>
    <a href="https://github.com/pqminh-4/MinDownloader/releases/latest"><strong>⬇️ Tải bản cài đặt Windows mới nhất (Releases)</strong></a>
  </p>
</div>

---

**Min Downloader v2.0** là ứng dụng tăng tốc tải xuống đa luồng mã nguồn mở thay thế **Internet Download Manager (IDM)** trên Windows. Phiên bản **v2.0.0** được hợp nhất hoàn toàn sang **100% Pure Rust** (`Iced 0.14` + `DX12 DirectComposition` + `min-core` liên kết tĩnh không-FFI, **0 WebView2, 0 .NET**), tích hợp đầy đủ trình cài đặt **GlassSetup Pure Rust**, bộ ký **Ed25519 `min-signer`**, tiện ích trình duyệt **Chrome / Edge / Firefox MV3**, bản **Portable `.zip`** và **WinGet**.

## Tính năng nổi bật

- **Động cơ 32-Luồng Dynamic Split + Zero-Merge `.minpart` IO**: Tải song song 4–32 kết nối HTTP `Range` với bộ đệm ống dẫn kép `512 KiB`, chẻ luồng động thông minh theo tốc độ (*Speed-Aware Work-Stealing*), tự động gộp đơn luồng khi máy chủ giới hạn kết nối (`429`/`503`) và bộ điều tốc FIFO công bằng (*Fair GCRA Speed Limiter*).
- **Kiến trúc Đa cửa sổ `iced::daemon` kiểu IDM trên Kính mờ VisionOS (Win11 DX12)**:
  - **Pro Workstation 3 cột**: Bảng tải mật độ cao hỗ trợ lọc trạng thái, sắp xếp 6 cột, chọn nhiều tác vụ hàng loạt, kéo-thả tệp `.txt`/`.ef2`/`.json`/`.url`, dải **32-Segment Byte Map** thích ứng & **Right Telemetry Inspector** kèm biểu đồ tốc độ **60 giây thực** và tab **Nhật ký kết nối trực tiếp**.
  - **Cửa sổ Capture riêng (`Direct | Media 4K`)**, **Cửa sổ Tiến độ riêng (`Transfer Popup`)** gắn thanh tiến độ **Windows Taskbar (`ITaskbarList3`)**, **Mini Dropzone Pill luôn trên cùng**, **System Tray Win32** (`--autostart`, thu gọn xuống khay) và **Single-Instance Mutex**.
- **Media & 4K Stream Studio (`yt-dlp` + `FFmpeg` + Native AES-128 HLS)**: Tải video 4K/8K, chọn hàng loạt **Playlist**, giải mã HLS AES-128-CBC & `#EXT-X-BYTERANGE`, chọn nhiều luồng thuyết minh / phụ đề song ngữ `.SRT`, cài đặt **1-Click `yt-dlp` & `FFmpeg`** (có kiểm tra SHA-256).
- **Bảo mật & Toàn vẹn cấp Production**: Proxy (`HTTP`/`HTTPS`/`SOCKS5`) & **Site Rules Vault** mã hóa bằng **Windows DPAPI**, **6 thuật toán Checksum** (`CRC32`, `MD5`, `SHA-1`, `SHA-256`, `SHA-512`, `BLAKE3`), **Windows Defender Scan**, **Auto-Extract ZIP chống Zip-Slip & Zip-Bomb**, **SQLite WAL Backup/Vacuum**, và **Auto-Updater xác thực chữ ký Ed25519** chống hạ cấp.
- **Tiện ích Mở rộng Chrome / Edge / Firefox (Manifest V3)**: Đồng bộ tự động ngưỡng kích thước `minSizeBytes`, `Alt+Click` bỏ qua tức thì, bắt video HLS/DASH/MP4 (hỗ trợ Shadow DOM), điều khiển từng tác vụ trực tiếp trên Popup và **Selective Batch Link Picker**.

---

## Kiến trúc dự án (100% Pure Rust + MV3 Extension)

```text
MinDownloader/
├── crates/
│   ├── min-core/                  # Lõi tải Rust (Engine 32-stream, HLS/yt-dlp, SQLite WAL + DPAPI, Scheduler, RPC, Ed25519 Updater)
│   ├── mindownloader-iced/        # Ứng dụng Desktop đa cửa sổ Pure Rust Iced 0.14 (MinDesign v3.2 VisionOS Glass)
│   ├── mindownloader-setup/       # Trình cài đặt độc lập GlassSetup.exe Pure Rust Iced (0 WebView2, 0 PowerShell)
│   └── min-signer/                # Bộ ký phát hành Ed25519 Minisign Pure Rust (tương thích v1.1.x & v2.0+)
├── vendor/mindesign/              # Hệ thống giao diện MinDesign v3.2 + DX12 Glass patches (iced_wgpu / iced_winit)
├── assets/icons/                  # Bộ biểu tượng chuẩn duy nhất (Single Source of Truth)
├── browser-extension/             # Tiện ích trình duyệt Chrome / Edge & Firefox Manifest V3 (+ Vitest)
├── installer/mindownloader.nsi    # Kịch bản NSIS sạch (hỗ trợ nâng cấp từ v1.1.x & gỡ cài đặt an toàn theo manifest)
└── scripts/                       # Đóng gói NSIS, GlassSetup, Portable .zip, latest.json, WinGet (+ unittest)
```

---

## Hướng dẫn cho Nhà phát triển

### Yêu cầu môi trường
- **Rust** stable toolchain + MSVC Build Tools (`cargo --version`)
- **Node.js** `>= 20` & **pnpm** `>= 9` *(cho `browser-extension`)*
- **Python 3.10+** & **NSIS (`makensis`)** *(khi đóng gói bộ cài Windows)*

### 1. Chạy toàn bộ bộ kiểm thử & chất lượng (CI Quality Gates)
```powershell
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --no-fail-fast
cargo run -p mindownloader-iced -- --smoke-test
cargo run -p mindownloader-setup -- --smoke-test
pnpm --dir browser-extension run typecheck
pnpm --dir browser-extension run test
pnpm --dir browser-extension run build:firefox
python -B scripts/prepare-installer-payload.py --check-parity
python -B -m unittest discover -s scripts/tests -v
```

### 2. Chạy ứng dụng ở chế độ phát triển
```powershell
cargo run -p mindownloader-iced
```

### 3. Đóng gói bản phát hành Windows (NSIS + Ed25519 `.sig` + GlassSetup + Portable)
```powershell
pnpm run package:all
# Hoặc chỉ tạo bản Portable .zip (có sẵn portable.flag):
pnpm run package:portable
```

---

## Phím tắt nhanh
| Phím tắt | Chức năng |
|---|---|
| `Ctrl + K` | Mở Command Palette (tìm lệnh & nhảy nhanh tới tác vụ) |
| `Ctrl + N` | Thêm URL tải xuống mới (Hộp thoại đầy đủ) |
| `Ctrl + M` | Mở Media & 4K Stream Studio (`yt-dlp` / HLS / Playlist) |
| `Ctrl + B` | Mở tải hàng loạt Batch Wildcard / Nhập-Xuất `.txt`/`.ef2`/`.json` |
| `Ctrl + Q` | Quản lý Hàng đợi & Lập lịch hẹn giờ |
| `Ctrl + F` | Lọc nhanh danh sách tải |
| `Ctrl + ,` | Mở Cài đặt Hệ thống & VisionOS Glass |
| `Ctrl + A` | Chọn tất cả tác vụ đang hiển thị |
| `Space` / `Enter` / `Delete` | Tạm dừng-Tiếp tục / Mở tệp / Xóa tác vụ đang chọn |
| `Alt + Click` *(trình duyệt)* | Tạm bỏ qua bắt link tự động của Extension |
