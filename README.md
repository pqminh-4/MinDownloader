<div align="center">
  <img src="./assets/icons/logo-192.png" alt="Min Downloader — Velocity Azure MinLogo v2.0" width="96" height="96" />
  <h1>Min Downloader v4.0.0</h1>
  <p><strong>Trình tăng tốc tải xuống đa luồng thế hệ mới — 100% Pure Rust GPUI (`MinDesign v4.2` · Aether Studio Pro · Velocity Azure)</strong></p>

  <p>
    <img src="https://img.shields.io/badge/UI-Pure%20Rust%20GPUI%20DX11-0EA5E9?style=flat-square&logo=rust&logoColor=white" alt="Pure Rust GPUI DX11" />
    <img src="https://img.shields.io/badge/Core-min--core%20Zero--FFI-F74C00?style=flat-square&logo=rust&logoColor=white" alt="Rust Core" />
    <img src="https://img.shields.io/badge/Extension-Chrome%20%7C%20Edge%20%7C%20Firefox%20MV3-38BDF8?style=flat-square" alt="Extension MV3" />
    <img src="https://img.shields.io/badge/Platform-Windows%2011%20x64-0078D4?style=flat-square&logo=windows&logoColor=white" alt="Windows 11 x64" />
  </p>

  <p>
    <a href="https://github.com/pqminh-4/MinDownloader/releases/latest"><strong>⬇️ Tải bản cài đặt Windows mới nhất (Releases)</strong></a>
  </p>
</div>

---

**Min Downloader v4.0** là ứng dụng tăng tốc tải xuống đa luồng mã nguồn mở thay thế **Internet Download Manager (IDM)** trên Windows. Phiên bản **v4.0.0** chuyển đổi sạch hoàn toàn sang **100% Pure Rust GPUI DirectX 11** (`MinDesign v4.2` · **Aether Studio Pro** · **Velocity Azure** · **`MinLogo v2.0`** + `min-core` liên kết tĩnh không-FFI, **0 WebView2, 0 .NET, 0 Iced**), đi kèm trình cài đặt **`MinDownloaderSetup.exe` (`MinSetup v4` GPUI)**, bộ ký **Ed25519 `min-signer`**, tiện ích trình duyệt **Chrome / Edge / Firefox MV3**, bản **Portable `.zip`** và **WinGet**.

## Tính năng nổi bật (Zero Hidden Features)

- **Động cơ 32-Luồng Dynamic Split + Zero-Merge `.minpart` IO**: Tải song song 4–32 kết nối HTTP `Range` với bộ đệm ống dẫn kép `512 KiB`, chẻ luồng động thông minh theo tốc độ (*Speed-Aware Work-Stealing*), tự động gộp đơn luồng khi máy chủ giới hạn kết nối (`429`/`503`) và bộ điều tốc FIFO công bằng (*Fair GCRA Speed Limiter*).
- **Kiến trúc Đa cửa sổ GPUI DirectX 11 (120 FPS) kiểu IDM trên Kính mờ Win11 (`Acrylic` / `Mica` / `ClearGlass` · 5 `ThemeMode`)**:
  - **Pro Workstation 3 cột (7 không gian `FilterView` + 5 tab Cài đặt)**: Bảng tải mật độ cao hỗ trợ lọc trạng thái, 4 phân loại tự động, sắp xếp 6 cột, chọn nhiều tác vụ hàng loạt, dải **32-Segment Byte Ribbon** trực tiếp & **Right Telemetry Inspector** kèm **`SpeedometerArc`**, biểu đồ tốc độ **`SpeedSparkline` 60 giây thực** và tab **Nhật ký kết nối**.
  - **Đủ 4 cửa sổ IDM độc lập**: **Main Workstation**, **CaptureWindow (`Direct | Media 4K`)**, **TransferWindow** chuyên biệt, **Floating Dropzone** luôn trên cùng và **System Tray Win32** (`--autostart`, thu gọn xuống khay).
- **Media & 4K Stream Studio (`yt-dlp` + `FFmpeg` + Native AES-128 HLS)**: Tải video 4K/8K, chọn hàng loạt **Playlist**, giải mã HLS AES-128-CBC & `#EXT-X-BYTERANGE`, chọn nhiều luồng thuyết minh / phụ đề song ngữ `.SRT`, cài đặt **1-Click `yt-dlp` & `FFmpeg`** (có kiểm tra SHA-256).
- **Bảo mật & Toàn vẹn cấp Production**: Proxy (`HTTP`/`HTTPS`/`SOCKS5`) & **Site Rules Vault** mã hóa bằng **Windows DPAPI**, **6 thuật toán Checksum** (`CRC32`, `MD5`, `SHA-1`, `SHA-256`, `SHA-512`, `BLAKE3`), **Windows Defender Scan**, **Auto-Extract ZIP chống Zip-Slip & Zip-Bomb**, **SQLite WAL Backup/Vacuum**, và **Auto-Updater xác thực chữ ký Ed25519** chống hạ cấp.
- **Tiện ích Mở rộng Chrome / Edge / Firefox (Manifest V3 — RPC cổng `46890`)**: Đồng bộ tự động ngưỡng kích thước `minSizeBytes`, `Alt+Click` bỏ qua tức thì, bắt video HLS/DASH/MP4 (hỗ trợ Shadow DOM), điều khiển từng tác vụ trực tiếp trên Popup và **Selective Batch Link Picker**.
- **Trình cài đặt `MinDownloaderSetup.exe` (`MinSetup v4` GPUI)**: Giao diện Split-Hero thuần Rust GPUI (`minstudio_gpui::setup_shell`), hỗ trợ chế độ Per-User (không cần UAC) và All Users (1 lần xác nhận `ShellExecuteExW`, 0 PowerShell), tích hợp giải nén MV3 Extension an toàn và gỡ cài đặt sạch đồng bộ (`--uninstall`).

---

## Kiến trúc dự án (100% Pure Rust GPUI + MV3 Extension)

```text
MinDownloader/
├── crates/
│   ├── min-core/                  # Lõi tải Rust (Engine 32-stream, HLS/yt-dlp, SQLite WAL + DPAPI, Scheduler, RPC :46890, Ed25519 Updater)
│   ├── mindownloader-gpui/        # Ứng dụng Desktop đa cửa sổ Pure Rust GPUI (MinDownloader.exe · MinDesign v4.2 · Velocity Azure)
│   ├── mindownloader-setup/       # Trình cài đặt độc lập MinDownloaderSetup.exe Pure Rust GPUI MinSetup v4 (0 WebView2, 0 PowerShell)
│   └── min-signer/                # Bộ ký phát hành Ed25519 Minisign Pure Rust
├── vendor/mindesign/              # Hệ thống giao diện MinDesign v4.2 (minstudio-gpui + minstudio-tokens + fonts + MinLogo v2.0)
├── assets/icons/                  # Bộ biểu tượng chuẩn duy nhất MinLogo v2.0 (Single Source of Truth)
├── browser-extension/             # Tiện ích trình duyệt Chrome / Edge & Firefox Manifest V3 (+ Vitest)
├── installer/mindownloader.nsi    # Kịch bản NSIS sạch (nâng cấp từ v1.x/v2.x & gỡ cài đặt an toàn theo manifest)
└── scripts/                       # Đóng gói NSIS, MinDownloaderSetup GPUI, Portable .zip, latest.json, WinGet (+ unittest)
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
cargo test -p min-core
cargo test -p min-signer
cargo test -p mindownloader-gpui
cargo test -p mindownloader-setup
cargo run -p mindownloader-gpui -- --smoke-test
cargo run -p mindownloader-setup -- --smoke-test
pnpm --dir browser-extension run typecheck
pnpm --dir browser-extension run test
pnpm --dir browser-extension run build:firefox
python -B scripts/prepare-installer-payload.py --check-parity
python -B -m unittest discover -s scripts/tests -v
```

### 2. Chạy ứng dụng & bộ cài ở chế độ phát triển
```powershell
# Ứng dụng chính MinDownloader.exe (GPUI)
cargo run -p mindownloader-gpui

# Trình cài đặt MinDownloaderSetup.exe (MinSetup v4 GPUI)
cargo run -p mindownloader-setup
```

### 3. Đóng gói bản phát hành Windows (NSIS + Ed25519 `.sig` + MinDownloaderSetup GPUI + Portable)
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
| `Esc` | Đóng nhanh hộp thoại / Command Palette / Menu ngữ cảnh |
| `Alt + Click` *(trình duyệt)* | Tạm bỏ qua bắt link tự động của Extension |
