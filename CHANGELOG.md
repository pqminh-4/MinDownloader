# Changelog

## [1.1.1] - 2026-12-13

### Highlights
- **Thiết kế lại toàn bộ 5 hộp thoại & cửa sổ tải riêng theo ngôn ngữ Crystal Frost (Sáng & Tối)**:
  - **Thêm URL (`AddDownloadDialog`)**: Thanh nhập URL liền khối `url-capsule` (Dán / Phân tích), thẻ nhận diện tệp tin 3D nổi khối kèm nhãn trạng thái (`Accept-Ranges`, dung lượng, ổ đĩa trống), bộ chọn nhanh số luồng `4 / 8 / 16 / 32`, thẻ **Tùy chọn Nâng cao** thu gọn gọn gàng và phím tắt `Enter` / `Esc`.
  - **Bắt Video Studio (`MediaGrabberDialog`)**: Giao diện **Cinema Violet**, hiển thị trạng thái `yt-dlp` & `FFmpeg` ngay trên tiêu đề, ngăn kéo Cookies/Referer thu gọn, thẻ Media Hero với khung xem trước & thời lượng, danh sách chất lượng dạng thẻ (`2160p` / `1080p` / `AUDIO`), bộ chọn Playlist hàng loạt, 2 cột chọn Thuyết minh & Phụ đề Song ngữ `.SRT`, cùng thanh chọn nhanh chế độ xuất & container (`MKV / MP4 / M4A / MP3`).
  - **Cài đặt 2 cột Preferences (`SettingsDialog`)**: Sidebar điều hướng 5 mục (`Động cơ & Mạng`, `Danh mục tự động`, `Media & Công cụ`, `Extension Hub`, `Giao diện & Hệ thống`), 3 thẻ xem trước chủ đề (**Crystal Frost Sáng / Obsidian Frost Tối / Theo Windows**), chuyển ngôn ngữ `VI | EN` 0ms và hệ thống công tắc `ToggleSwitch` mượt mà.
  - **Cửa sổ Bắt liên kết (`CaptureWindow`) & Cửa sổ Tiến độ riêng kiểu IDM (`TransferPopupWindow`)**: Chuyển nhanh `Tải Tệp | Bắt Video` ngay trên header, thẻ tiến độ Hero kết hợp ánh nền quét tiến độ + dải phân đoạn mảnh + 4 ô KPI, biểu đồ tốc độ Bezier trực tiếp kèm đỉnh phiên, ma trận 4 cột phân đoạn và khung nhật ký console chuyên biệt.
- **Tối ưu ổn định CI/CD & Đóng gói**:
  - Sửa thứ tự build tiện ích mở rộng trước khi chạy kiểm thử workspace Rust và bổ sung chuẩn bị payload an toàn trong GitHub Actions CI/Release.
  - Tăng cường an toàn đọc biến môi trường khóa ký Ed25519 trên Windows trong `scripts/build-avalonia-installer.py`.

## [1.1.0] - 2026-12-13

### Highlights
- **Native Desktop Studio (Avalonia .NET 10 + Rust `min-core` FFI)**: Chuyển sang giao diện native GPU Skia tốc độ cao (ZERO WebView2), đồng bộ single-instance mutex, hỗ trợ DPI PerMonitorV2, theo dõi Dark/Light hệ điều hành trực tiếp và ảo hóa danh sách tải.
- **Động cơ tải Rust `min-core` hardened toàn diện**:
  - Sửa triệt để các lỗi Critical/High: FFI `catch_unwind` + callback teardown an toàn, chống downgrade chữ ký Ed25519 + UAC auto-updater, fallback `GET Range: bytes=0-0` cho link presigned HEAD 403/404, dọn credential khi đổi tên miền (`refresh_download_url` & redirect), chống vòng lặp retry vô hạn cho server không hỗ trợ Range, FIFO công bằng cho SpeedLimiter, giải mã AES-128-CBC & `#EXT-X-BYTERANGE` cho HLS, hủy tức thì tiến trình FFmpeg/HLS, và không tự chạy lại tác vụ đã bấm Tạm dừng thủ công.
  - Hỗ trợ đầy đủ **Proxy (HTTP / HTTPS / SOCKS5)** kèm mã hóa mật khẩu/cookies/headers bằng **Windows DPAPI**, **6 thuật toán Checksum** (`CRC32`, `MD5`, `SHA-1`, `SHA-256`, `SHA-512`, `BLAKE3`), **Windows Toast Notifications + âm thanh hoàn tất**, **Auto-Extract ZIP an toàn chống Zip-Slip**, **Windows Defender Scan**, **Bandwidth Schedule theo khung giờ**, **Import/Export `.txt`/`.ef2`/`.json`**, **SQLite Backup/Vacuum**, và **Chế độ Portable (`portable.flag`)**.
- **Media Grabber nâng cấp**: Hỗ trợ **1-Click cài FFmpeg**, **Cập nhật yt-dlp**, **Playlist selector** (`--flat-playlist`), chọn nhiều luồng thuyết minh / phụ đề song ngữ `.SRT`.
- **Browser Extension MV3 (Chrome / Edge & Firefox)**: Đồng bộ tự động `minSizeBytes` theo quy tắc `AND`, sửa race `safetyTimer` / cookie popup / iframe Referer, bổ sung `Alt+Click` ở `document_start`, điều khiển từng tác vụ (Pause/Resume/Cancel/Open Folder), **Selective Batch Link Picker** và hỗ trợ **Firefox MV3**.
- **GlassSetup & Đóng gói**: Sửa lỗi đường dẫn `\\?\` khi mở Explorer, truy vấn Registry Win32 UTF-16, chế độ **Gỡ cài đặt / Bảo trì**, đóng gói đồng bộ `browser-extension` trong All Users / NSIS / Portable `.zip`, và hỗ trợ sinh manifest **WinGet v1.6**.

## [1.0.6] - 2026-12-01
- Modern Native Minimalist v3 UI, GPU LiquidProgressBar, SegmentCanvas, và Ed25519 Auto-Updater.
