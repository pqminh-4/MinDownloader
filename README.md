<div align="center">
  <img src="./public/logo-192.png" alt="Min Downloader — MinLogo v2.0" width="96" height="96" />
  <h1>Min Downloader v4.2.0</h1>
  <p><strong>Trình tăng tốc tải xuống đa luồng thế hệ mới cho Windows — Tauri v2 + React 19 + Rust Core</strong></p>

  <p>
    <img src="https://img.shields.io/badge/Tauri-v2%20%2B%20React%2019-2574DB?style=flat-square" alt="Tauri v2 + React 19" />
    <img src="https://img.shields.io/badge/Rust-min--core-F74C00?style=flat-square&logo=rust&logoColor=white" alt="Rust Core" />
    <img src="https://img.shields.io/badge/Extension-Chrome%20%7C%20Edge%20%7C%20Firefox%20MV3-5D6FD4?style=flat-square" alt="Extension MV3" />
    <img src="https://img.shields.io/badge/Platform-Windows%20x64-0078D4?style=flat-square&logo=windows&logoColor=white" alt="Windows x64" />
  </p>

  <p>
    <a href="https://github.com/pqminh-4/MinDownloader/releases/latest"><strong>⬇️ Tải bản cài đặt Windows mới nhất (Releases)</strong></a>
  </p>
</div>

---

**Min Downloader** là ứng dụng tăng tốc tải xuống đa luồng mã nguồn mở thay thế **Internet Download Manager (IDM)** trên Windows. Phiên bản **v4.2.0** kết hợp kiến trúc **Tauri v2 + React 19 (Ocean Cobalt Studio)** với động cơ tải thuần **Rust (`crates/min-core`)**, tích hợp **Native Messaging & ghép nối 1 chạm** cho tiện ích **Chrome / Edge / Brave / Firefox MV3**, trình cài đặt **GlassSetup.exe**, bản **Portable ZIP** và cập nhật tự động **OTA xác thực Ed25519 chống downgrade**.

## Tính năng nổi bật

- **Động cơ 32-Luồng Dynamic Split + Zero-Merge `.minpart` IO**: Tải song song 8–32 kết nối HTTP `Range`, chẻ luồng động theo tốc độ (*Speed-Aware Dynamic Split*), tự động gom về đơn luồng khi máy chủ giới hạn kết nối (`429`/`503`), ghi đĩa đường ống kép `512 KiB` (`seek_write`) kèm bộ điều tốc FIFO công bằng.
- **Bảo mật & Toàn vẹn cấp Production**: Hỗ trợ **Proxy (HTTP/HTTPS/SOCKS5)**, mã hóa mật khẩu/cookies/headers bằng **Windows DPAPI**, **6 thuật toán Checksum** (`CRC32`, `MD5`, `SHA-1`, `SHA-256`, `SHA-512`, `BLAKE3`), **Windows Defender Scan**, **Auto-Extract ZIP chống Zip-Slip**, và cập nhật OTA xác thực chữ ký **Ed25519** chống downgrade.
- **Media & HLS Studio (`yt-dlp` + `FFmpeg` + Native AES-128 HLS)**: Tải video 4K/8K, giải mã HLS AES-128-CBC & `#EXT-X-BYTERANGE`, đo tốc độ live 60s thực cho luồng HLS/đơn luồng, **Playlist selector**, chọn nhiều luồng thuyết minh / phụ đề song ngữ `.SRT`, cài đặt **1-Click `yt-dlp` & `FFmpeg`**.
- **Giao diện Ocean Cobalt Studio (*Sequoia Tactile Craft*)**: Tương phản **WCAG AA ≥ 4.5:1** trên cả Dark Slate và Warm Ocean Porcelain Light, font `.woff2` nội bộ hoàn toàn offline, **Native Folder Picker**, **Command Palette (`Ctrl+K`)**, cửa sổ tiến độ riêng kiểu IDM, **Import/Export `.txt`/`.ef2`/`.json`** và **SQLite Backup/Vacuum**.
- **Tiện ích Mở rộng Chrome / Edge / Brave / Firefox (Manifest V3)**: Tự ghép nối an toàn qua **Native Messaging (`com.minstudio.mindownloader`)** hoặc xác nhận **1 chạm trên Desktop**, đồng bộ ngưỡng `minSizeBytes`, `Alt+Click` bỏ qua tức thì ở `document_start`, bắt video HLS/DASH/MP4 trong Shadow DOM (Dark & Light) và **Selective Batch Link Picker**.

---

## Kiến trúc dự án

```text
MinDownloader/
├── crates/min-core/        # Lõi Rust (Engine, HLS/yt-dlp, SQLite WAL + DPAPI, Scheduler, RPC, Native Messaging, Updater)
├── src/                    # Giao diện React 19 + Tailwind v4 (Ocean Cobalt Studio, offline .woff2 fonts, ảo hóa danh sách)
├── src-tauri/              # Vỏ Desktop Tauri v2 (IPC commands, Native Dialog, Tray, Window Manager, NSIS/MSI)
├── browser-extension/      # Tiện ích trình duyệt Chrome / Edge / Brave & Firefox Manifest V3 + Vitest
├── installer-ui/           # Trình cài đặt độc lập GlassSetup.exe (Tauri v2 + single-UAC Win32 Registry)
└── scripts/                # Kịch bản đóng gói GlassSetup, Portable ZIP, latest.json, WinGet & bộ kiểm thử unittest
```

---

## Hướng dẫn cho Nhà phát triển

### Yêu cầu môi trường
- **Rust** stable toolchain + MSVC Build Tools
- **Node.js** `>= 22` & **pnpm** `>= 10`
- **Python 3.12+**

### 1. Chạy kiểm thử toàn bộ hệ thống
```powershell
pnpm install --frozen-lockfile
pnpm run typecheck
pnpm test
pnpm run build
pnpm --dir browser-extension run typecheck
pnpm run ext:build:firefox
pnpm run ext:zip
pnpm --dir installer-ui run typecheck
pnpm --dir installer-ui run build
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo clippy --manifest-path installer-ui/src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path installer-ui/src-tauri/Cargo.toml
python scripts/prepare-installer-payload.py --verify-only
python scripts/generate-updater-manifest.py --self-test
python -m unittest discover -s scripts/tests -v
```

### 2. Chạy ứng dụng ở chế độ phát triển
```powershell
pnpm tauri dev
```

### 3. Đóng gói bản phát hành Windows (NSIS + MSI + GlassSetup + Portable ZIP + MV3 Extensions + `latest.json`)
```powershell
pnpm run package:all
python scripts/generate-updater-manifest.py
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
