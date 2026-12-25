# Changelog

## [4.0.0] - 2026-12-25

### Highlights
- **Cutover sạch hoàn toàn sang Pure Rust GPUI v4 (`MinDesign v4.2` · Aether Studio Pro · Velocity Azure · `MinLogo v2.0`)**:
  - Chuyển nhị phân chính thức `MinDownloader.exe` sang `crates/mindownloader-gpui` (DirectX 11, 120 FPS, `ThemeMode::VisionGlass` mặc định + đủ 5 `ThemeMode` + 3 Win11 Backdrop `Acrylic`/`Mica`/`ClearGlass` + song ngữ `VI/EN`) và gỡ bỏ hoàn toàn crate Iced cũ (`crates/mindownloader-iced`, `iced_wgpu`, `iced_winit`, `minstudio-ui`).
  - **Zero Hidden Features (100% IDM-Grade Parity)**: Bảo toàn trọn vẹn 7 không gian (`FilterView`), 5 tab Cài đặt (`Engine`, `Categories`, `Media`, `Extension`, `System`), GPUI Canvas `SpeedometerArc` + `SpeedSparkline` 60s thực + `SegmentRibbon` đa phân đoạn, **MediaGrabber HLS đa thuyết minh + phụ đề song ngữ `.SRT`**, đủ 4 cửa sổ IDM độc lập (`Main`, `CaptureWindow`, `TransferWindow`, `DropzoneWindow`), Win32 System Tray và cầu nối Extension MV3 cổng `46890`.
- **Nâng cấp Trình cài đặt `MinDownloaderSetup.exe` sang GPUI `MinSetup v4` (`crates/mindownloader-setup`)**:
  - Giao diện Split-Hero thống nhất qua `minstudio_gpui::setup_shell` (`AppId::MinDownloader`, `MinLogo v2.0`), giữ nguyên feature `embed-payload`, giải nén NSIS không PowerShell, cài đặt tiện ích Chrome/Edge/Firefox MV3 chống Zip-Slip/Zip-Bomb, Single-UAC `ShellExecuteExW`, hỗ trợ `--smoke-test`, đọc/ghi Registry 64-bit (`SetRegView 64`) kèm fallback 32-bit và gỡ cài đặt sạch cho cả `CurrentUser` (`RunAsInvoker`) lẫn `AllUsers`.
- **Củng cố độ ổn định toàn diện (`min-core` + `mindownloader-gpui` + Browser Extension MV3 `4.0.0`)**:
  - Kích hoạt `SingleInstanceGuard` trước khi bind cổng RPC `127.0.0.1:46890` (focus cửa sổ đang chạy thay vì lỗi `os error 10048`), khởi động nền `--autostart`/`--minimized`, Close-to-Tray an toàn, `ITaskbarList3` taskbar progress, Context Menu chuột phải, Modal Trùng lặp & Làm mới URL, Site Rules Vault, Bandwidth Schedule, kéo-thả tệp `.txt`/`.ef2` và 100% hộp thoại bất đồng bộ (`rfd::AsyncFileDialog`).
  - Vá deadlock ống stdout Windows Defender, giới hạn RAM phân đoạn HLS 64 MiB, giữ nguyên GCRA pacer trong Scheduler, xoay vòng `rpc_token` ở chế độ Portable, và đồng bộ toàn diện Extension MV3 Chrome/Edge & Firefox `4.0.0` (Shadow DOM, `Alt`-Bypass, Same-Origin Referer, cảnh báo sai token RPC).

## [2.1.0] - 2026-12-23

### Highlights
- **Tái thiết kế toàn diện Giao diện VisionOS Spatial Glass (`MinDesign v3.2`) — Đồng bộ 100% Desktop, GlassSetup & Browser Extension MV3**:
  - **Main Pro Workstation (`spatial_shell` 4 lớp + WGSL Aurora + Win11 Acrylic)**: Khung cửa sổ kính mờ xuyên thấu kèm specular rim, **Header 3 cụm nổi** đặt nút **`Media 4K`** (Cinema Violet) ngay cạnh **`+ Tải ngay`** (tự chuyển tiếp URL đang nhập sang Media Studio & phân tích tức thì), **Left Floating Dock 6 mục gọn sạch** (0 thanh cuộn), **Category Filter Chips** cho 6 danh mục tệp, hàng tác vụ căn cột chuẩn pixel (`.clip(true)` chống tràn chữ), **Bottom Floating Action Dock**, và **Telemetry Inspector 330px** với biểu đồ tốc độ 60s thực & tab Nhật ký trực tiếp.
  - **60 Vector SVG Lucide đơn sắc & Công tắc Capsule VisionOS**: Loại bỏ hoàn toàn emoji / ký tự Unicode rời rạc trên toàn bộ 4 sub-view (`Media 4K`, `Batch`, `Queues`, `Settings`), 6 modal (`Add/Edit`, `Delete`, `Checksum`, `Updater`, `Ctrl+K Palette`, `Context Menu`), 3 cửa sổ phụ (`Capture`, `Transfer Popup`, `Mini Dropzone`) và **GlassSetup**, đồng bộ màu chữ & icon theo WCAG AA (`t.text_on_accent`).
  - **Browser Extension MV3 đồng bộ 1:1 (Chrome / Edge / Firefox)**: Popup 380px dạng **3 Tab phân đoạn** (`Tải xuống` / `Media` / `Cài đặt`) kèm nút mở nhanh cửa sổ Desktop (`show_window`), thẻ Bridge Telemetry trực tiếp, và **Floating Video Pill** trong trang bo tròn `999px` kính mờ tối.
- **Hoàn thiện Hợp nhất 100% Pure Rust, Bảo mật & Trình cài đặt (`min-core` + `mindownloader-setup` + `min-signer`)**:
  - Gỡ bỏ hoàn toàn shell Tauri v1.0, Avalonia/.NET 10 v1.1, FFI `cdylib` và WebView2; thay thế GlassSetup bằng **Pure Rust Iced** (1 lần xác nhận UAC duy nhất qua `ShellExecuteExW`, gỡ cài đặt đồng bộ `_?=`), kịch bản NSIS `installer/mindownloader.nsi` dọn DLL v1.1.x cũ & gỡ an toàn theo manifest, và bộ ký Ed25519 thuần Rust `crates/min-signer`.
  - Vá triệt để bảo mật lõi `min-core`: RCE Windows Toast (`$env:` + `XmlDocument.CreateTextNode`), SSRF IPv4/IPv6 + giới hạn đọc chống OOM khi probe media, Zip-Bomb streaming guard, mã hóa DPAPI cho `rpc_token` & sensitive `custom_headers`, `VACUUM INTO` backup nguyên tử, xác thực SHA-256 khi cài FFmpeg, và bổ sung đầy đủ bộ test tự động (95/95 pass).

## [2.0.0] - 2026-12-23

### Highlights
- **Kiến trúc 100% Pure Rust Native Iced 0.14 (`MinDesign v3.2 — Option 3: Pro Workstation`)**:
  - Hợp nhất toàn diện về thuần Rust (`min-core` + `mindownloader-iced` + `mindownloader-setup` + `min-signer`), gỡ bỏ hoàn toàn shell Tauri v1.0, Avalonia/.NET 10 v1.1 và WebView2 — khởi động tức thì, siêu nhẹ RAM, không FFI overhead.
  - **Đa cửa sổ `iced::daemon` đạt 100% tính năng IDM**: Main Pro Workstation 3 cột (lọc trạng thái, sắp xếp 6 cột, chọn nhiều tác vụ, kéo-thả `.txt`/`.ef2`/`.json`/`.url`, 60s Sparkline thực, tab Nhật ký trực tiếp), **Cửa sổ Capture riêng (`Direct | Media 4K`)**, **Cửa sổ Transfer Progress riêng** gắn **Windows Taskbar Progress (`ITaskbarList3`)**, **Mini Dropzone Pill luôn trên cùng**, **System Tray Win32** (`--autostart`, Close-to-Tray) và **Single-Instance Mutex**.
  - **Đủ toàn bộ 3 tầng tính năng trực tiếp trên Iced**: Media & 4K Stream Studio (`yt-dlp` / `FFmpeg` 1-Click + Playlist + đa luồng thuyết minh + phụ đề song ngữ `.SRT`), Batch Wildcard & Import/Export (`.txt`/`.ef2`/`.json`), Queue Manager & Time-Window Scheduler (kèm thanh đếm ngược 60s có thể hủy), Checksum 6 thuật toán, Command Palette (`Ctrl+K`), và Cài đặt 5 mục đầy đủ (Proxy DPAPI, Site Rules Vault, Bandwidth Schedule, SQLite Backup/Vacuum, VisionOS Glass).
  - **Kính mờ xuyên thấu Windows 11 thật (`DX12 DirectComposition` + `WS_EX_NOREDIRECTIONBITMAP`)** hỗ trợ cả **Win11 Acrylic** và **ClearGlass 0-Blur**, tự động lưu tùy chọn giao diện & ngôn ngữ `VI/EN` xuống SQLite.
- **Trình cài đặt `GlassSetup` & Bộ ký Ed25519 `min-signer` 100% Pure Rust**:
  - Viết lại **GlassSetup** sang Pure Rust Iced (0 WebView2, 0 nội suy PowerShell, 1 lần xác nhận UAC duy nhất qua `ShellExecuteExW`, gỡ cài đặt đồng bộ `_?=`), kèm kịch bản NSIS `installer/mindownloader.nsi` dọn sạch DLL v1.1.x cũ khi nâng cấp và gỡ cài đặt an toàn theo manifest.
  - Thay thế `@tauri-apps/cli` bằng `crates/min-signer` thuần Rust tương thích ngược 100% với cả client `v1.1.x` và `v2.0+`.
- **Củng cố Bảo mật & Độ ổn định (`min-core` + MV3 Extension)**:
  - Vá triệt để RCE Windows Toast (truyền `$env:` + `XmlDocument.CreateTextNode`), SSRF IPv4/IPv6 + giới hạn đọc chống OOM khi probe media, Zip-Bomb streaming guard, mã hóa DPAPI cho `rpc_token` & sensitive `custom_headers`, `VACUUM INTO` backup nguyên tử, kiểm tra SHA-256 khi cài `FFmpeg`, và sửa lỗi DOM/Sync/Chunked-Stream trong Extension Chrome/Edge/Firefox MV3.

## [1.1.3] - 2026-12-15

### Highlights
- **Khôi phục hoàn chỉnh đồng hồ tốc độ trực tiếp, Đỉnh phiên & Sparkline cho luồng HLS / Media & Đơn luồng**:
  - Sửa lỗi `update_external_task` & `RuntimeSegment::from_snapshot` làm reset `speed_bps = 0` và đếm nhầm số luồng đang chạy đối với tác vụ HLS / Media.
  - Nâng cấp `hls_downloader` đếm byte trực tiếp theo từng chunk mạng qua `SlidingSpeedMeter` (1,5 giây) kết hợp ticker 200ms và cửa sổ HTTP/2 mở rộng (`4 MiB / 16 MiB`) để đồng hồ tốc độ, Đỉnh phiên, biểu đồ 60s và ETA hiển thị mượt mà theo thời gian thực.
- **Tự động phát hiện máy chủ đơn luồng & không tách phân đoạn thừa**:
  - **Direct HTTP**: Tự động phát hiện máy chủ không hỗ trợ `Range` hoặc giới hạn 1 kết nối đồng thời/IP (trả `429`/`503` cho các luồng phụ hoặc xếp hàng nối tiếp `0 B/s`), gộp mượt về 1 luồng liên tục (`max_connections = 1`, bảo toàn toàn bộ byte đã tải, không tách phân đoạn).
  - **HLS / Media**: Gỡ bỏ cơ chế vẽ giả 16 ô phân đoạn nối tiếp `#01..#16`, hiển thị đúng số luồng song song thực tế và tự hạ về 1 luồng nếu máy chủ HLS giới hạn kết nối (`429`/`503`).
- **Giao diện sạch đẹp cho chế độ Đơn luồng & HLS Stream**:
  - Hiển thị 1 thanh tiến độ liền mạch (không cắt khúc giả), thay nhãn `Range` bằng nhãn đúng ngữ cảnh (`Đơn luồng` / `HLS / Media` / `Range`) và thay lưới 16 ô trống bằng thẻ trạng thái luồng đơn / HLS gọn gàng ở khung chi tiết bên phải và cửa sổ tiến độ riêng.

## [1.1.2] - 2026-12-13

### Highlights
- **Tối ưu ổn định tốc độ tải Gigabit+ (giảm giật sóng & tăng độ phẳng băng thông)**:
  - **Gom bộ đệm `512 KiB` + Ghi đĩa ống dẫn kép (Double-Buffered Pipelined Write) + `RwLock`**: Giảm 32×–64× số lệnh `spawn_blocking` và syscall ghi NTFS ngẫu nhiên; vừa ghi gói 512 KiB xuống SSD vừa đọc tiếp socket mạng song song mà không chặn đường truyền, đảm bảo xả đệm an toàn tuyệt đối khi Tạm dừng / Hủy / Chẻ luồng.
  - **Tách HTTP/1.1 Multi-Socket + Dự phòng HTTP/2 Adaptive Window (`4 MiB / 16 MiB`)**: Mỗi phân đoạn Range mở kết nối TCP độc lập chuẩn IDM thay vì bị dồn chung qua 1 TCP HTTP/2 dễ nghẽn, đồng thời tự động chuyển sang HTTP/2 cửa sổ mở rộng nếu máy chủ yêu cầu.
  - **Chẻ luồng động thông minh theo tốc độ (`Speed-Aware Dynamic Split`)**: Ưu tiên cứu các luồng chậm/nghẽn ở đuôi và không cắt ngang kết nối đang chạy hết băng thông khi chỉ còn dưới 2 giây dữ liệu.
  - **Đo tốc độ cửa sổ trượt `1,5 giây` & Lưu SQLite bất đồng bộ**: Loại bỏ các hố tụt tốc ảo khi phân đoạn hoàn tất và tránh chặn luồng supervisor khi ghi WAL xuống đĩa.
  - **Biểu đồ tốc độ chuẩn `60 giây` thực**: Lấy mẫu đồng bộ theo đồng hồ thực (`60 điểm × 1s`) xóa bỏ hoàn toàn hiện tượng bậc thang phẳng do lệch nhịp telemetry.
- **Sửa lỗi giao diện cửa sổ Bắt Video (`MediaGrabberDialog`) & Cài đặt Media**:
  - Rút gọn chuỗi phiên bản `FFmpeg` (ví dụ `ffmpeg version N-129927-... Copyright...` → `FFmpeg N-129927`) kèm tooltip đầy đủ khi rê chuột và ghim nút thoát (`×`) vào cột cố định riêng biệt để không bao giờ bị tràn hay che khuất.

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
