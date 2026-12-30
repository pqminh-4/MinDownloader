# Changelog

## [4.2.0] - 2026-12-30

### Highlights
- **Bảo mật & Toàn vẹn cấp Production (Khắc phục toàn diện 28/28 hạng mục kiểm toán phát hành)**:
  - **Chống injection Windows Toast & nén tệp an toàn**: Truyền tiêu đề/nội dung Toast qua biến môi trường + `[System.Security.SecurityElement]::Escape`, chặn ZIP bomb streaming (`Read::take` + giới hạn 20.000 mục + dọn rác khi lỗi) và xử lý an toàn tên thiết bị DOS Windows (`CON`, `NUL`, `COM1`...).
  - **Cài đặt FFmpeg 1-Click có xác thực SHA-256 bắt buộc (fail-closed)** và tôn trọng cấu hình Proxy.
  - **Chống tấn công replay / downgrade OTA**: Bật `requireSignedVersion: true` trong Tauri Updater kết hợp xác minh bắt buộc `version:<ver>` trong `trusted comment` của chữ ký Ed25519 `.sig`.
  - **Bảo vệ đường dẫn dài Windows (`\\?\`) & mật khẩu Proxy**: Tự động cắt ngắn tên tệp Tiếng Việt an toàn theo UTF-16 không vượt `MAX_PATH`, mã hóa RFC 3986 userinfo Proxy, và ẩn mật khẩu Proxy khỏi dòng lệnh `yt-dlp` qua tệp cấu hình tạm `--config-location` có RAII guard.
- **Hoàn thiện 100% Tính năng Cốt lõi & Giao diện Cài đặt 5 Tab**:
  - **Cài đặt mở rộng 5 tab (`Động cơ`, `Mạng & Bảo mật`, `Danh mục`, `Extension`, `Hệ thống`)**: Đầy đủ Proxy (HTTP/HTTPS/SOCKS5), **Lịch giới hạn băng thông (`BandwidthSchedule`)**, **Quy tắc theo tên miền (`SiteRule` CRUD)**, chính sách trùng lặp URL (`DuplicateUrlPolicy` kèm hộp thoại lựa chọn tương tác), Timeouts/Retries/User-Agent/CA `.pem`/TLS, Windows Defender Scan, Auto-Extract `.ZIP`, thông báo & âm thanh, đường dẫn `yt-dlp`/`FFmpeg` tùy chỉnh + **Cài FFmpeg 1-Click & Cập nhật yt-dlp**, và **Sao lưu nguyên tử SQLite (`VACUUM INTO`) / Vacuum / Dọn tệp tạm**.
  - **6 Thuật toán Checksum đầy đủ** (`CRC32`, `MD5`, `SHA-1`, `SHA-256`, `SHA-512`, `BLAKE3`) tại cả hộp thoại Thêm URL và Thanh kiểm tra.
  - **Media & Batch mở rộng**: Bộ chọn **Playlist Selector** (lọc tên, chọn nhiều video, tải hàng loạt), **Import/Export danh sách** (`.txt` / `.ef2` / `.json`), hộp thoại **Chỉnh sửa thuộc tính tác vụ (`TaskPropertiesModal`)**, nút nhanh **Thử lại các tác vụ lỗi (`Retry Failed`)** & **Dọn tác vụ hoàn tất (`Clear Completed`)**.
  - **Phím tắt & Điều phối đồng nhất**: Hỗ trợ đầy đủ `Ctrl+,`, `Space`, `Enter`, `Delete`, `ArrowUp`/`ArrowDown` theo danh sách đang lọc; `Pause All` dừng trọn vẹn cả Scheduler queues đang chạy; sửa lỗi lưu metadata + thứ tự hàng đợi (`save_queue`) và hỗ trợ làm mới URL trực tiếp cho tác vụ Media/HLS.
- **Đánh bóng UX/UI, Hiệu năng & Khả năng truy cập (Accessibility)**:
  - **Ảo hóa danh sách `DownloadTable`** (zero-dependency khi >60 tác vụ) kết hợp tra cứu chọn nhanh `O(1)` và cuộn tự động theo phím mũi tên.
  - **Triệt tiêu FOUC khi mở cửa sổ ở Light Mode** bằng `initialization_script` đồng bộ giữ nguyên CSP chặt `script-src 'self'`.
  - **Focus Trap chuẩn truy cập** (`Tab`/`Shift+Tab`/`Esc` + khôi phục focus) trên toàn bộ hộp thoại `GlassModal`, nâng tương phản WCAG AA Dark/Light, responsive overlay cho `InspectorDrawer` trên màn hình HiDPI (`<1280px`), tự làm mới ngôn ngữ khay hệ thống và thân thiện hóa thông báo lỗi mạng/OS song ngữ VI–EN.
- **Đóng gói, Gỡ cài đặt sạch & Bản Portable ZIP**:
  - **Gói phát hành Portable (`Min Downloader_4.2.0_x64-Portable.zip`)** kèm `portable.flag` và tiện ích trình duyệt.
  - **Thoát êm đa tiến trình & Gỡ cài đặt sạch**: `GlassSetup` gửi tín hiệu sự kiện Win32 `Local\MinDownloader_GracefulExit_v1` để xả SQLite WAL trước khi nâng cấp, tôn trọng tùy chọn bỏ chọn Extension, xử lý gọn mã hủy UAC `1223`, và NSIS xóa sạch 4 khóa Registry `NativeMessagingHosts` (Chrome/Edge/Brave/Firefox) khi gỡ cài đặt.

## [4.1.1] - 2026-12-26

### Highlights
- **Tối ưu RAM sâu cho kiến trúc Tauri v2 + WebView2 (giảm ~93% RAM khi chạy ẩn khay & ~40–55% khi mở cửa sổ chính)**:
  - **Chế độ khay hệ thống siêu nhẹ (`~10–15 MB` RAM)**: Hủy hoàn toàn WebView2 khi đóng xuống khay (`close_to_tray`) và khởi tạo **0 WebView2** khi tự khởi động cùng Windows (`--autostart` / `--minimized`); giữ tiến trình Rust daemon (RPC Bridge, Extension capture, Clipboard, Scheduler, tải nền) hoạt động liên tục và tái tạo cửa sổ chính tự động không mất sự kiện qua hàng đợi `PendingMainEvents`.
  - **Tạo động `Mini Dropzone` (`-49 MB` RAM)**: Chỉ khởi tạo cửa sổ `mini-widget` khi người dùng bật, và hủy hẳn tiến trình WebView2 ngay khi ẩn/tắt.
  - **Chia sẻ 1 Renderer chung & tắt tiến trình Chromium thừa**: Đồng bộ cờ `WEBVIEW2_BROWSER_ARGS` (`--renderer-process-limit=1`, tắt Background Networking, Translate, SmartScreen, PDF/Web OOUI, Breakpad) trên mọi cửa sổ mà vẫn giữ nguyên GPU acceleration & hiệu ứng kính Mica/Acrylic.
  - **Tách mã React theo cửa sổ & Lazy Modals (`React.lazy`)**: Tách riêng chunk từng cửa sổ (`MiniDropzoneWindow` 3.4 kB, `CaptureDialogWindow` 6.0 kB, `PopupTransferWindow` 15 kB, `MainStudioWindow` 53 kB) và 8 modal nặng; các cửa sổ phụ dùng `bootstrapLite()` không nạp lịch sử tải hay nhật ký thừa.
  - **Ngừng phát Telemetry khi không có cửa sổ & cắt Working Set Win32 (`SetProcessWorkingSetSize`)** khi thu nhỏ hoặc đóng xuống khay.
- **Nâng cấp chẩn đoán HLS & Giao diện trạng thái luồng**:
  - **Preflight phân đoạn mẫu HLS**: Tự kiểm tra phân đoạn đầu tiên của từng ứng viên `.m3u8` để bỏ qua playlist mồi/chết (`404`/`403`/`410`) và ưu tiên chọn ứng viên còn sống; cảnh báo sớm ngay trong **Bắt Video (Media Grabber)** khi toàn bộ luồng bị hết hạn hoặc khóa chống tải (Cloudflare Turnstile / WebSocket) đồng thời vẫn cho phép **Chỉ tải Phụ đề rời (.SRT)** nếu phụ đề mở.
  - **Fail-fast `HTTP 404` / `410`** trong động cơ HLS (không retry 4 lần vô ích) kèm thông điệp chẩn đoán rõ ngữ cảnh.
  - **Sửa nhãn luồng trên cửa sổ tiến độ**: Hiển thị đúng **`HLS / Media`** / **`Đơn luồng`** và thẻ trạng thái luồng gọn gàng thay vì nhãn `Range` / `Bản đồ Phân đoạn Động (0)` khi tác vụ HLS lỗi ở `0.0%`.

## [4.1.0] - 2026-12-26

### Highlights
- **Giao diện Ocean Cobalt Studio (*Sequoia Tactile Craft*) đồng bộ 3 mặt tiền (App chính, MV3 Extension & GlassSetup)**:
  - Thiết kế lại trọn bộ bảng màu cặp **Ocean Cobalt (`#2574DB` / `#1D61BF`) + Indigo Slate (`#5D6FD4`)** trên Dark Slate (`#11151C`) và **Warm Ocean Porcelain Light (`#F5F7FA`)**, chuẩn tương phản **WCAG AA ≥ 4.5:1** trên mọi modal, thẻ và thanh trượt.
  - Đồng bộ nhận diện thương hiệu **MinLogo v2.0** xuyên suốt ứng dụng chính, cửa sổ cài đặt GlassSetup và tiện ích trình duyệt (kể cả Floating Video Pill / Toast trong Shadow DOM hỗ trợ đầy đủ Dark & Light Mode).
  - Đóng gói hoàn toàn font **`.woff2` nội bộ** (`Inter`, `Be Vietnam Pro`, `JetBrains Mono` — tập con Latin & Tiếng Việt), gỡ bỏ CDN Google Fonts và siết chặt CSP offline.
- **Tích hợp Native Folder Picker (`tauri-plugin-dialog`)**:
  - Bổ sung nút chọn thư mục native tại Cài đặt (Thư mục lưu mặc định + từng quy tắc Danh mục tự động), Thêm URL, Bắt Video (Media Grabber) và Tải hàng loạt (Batch Download).
- **Native Messaging Host & Ghép nối Extension 1 chạm (Chrome / Edge / Brave / Firefox)**:
  - Triển khai host Native Messaging `com.minstudio.mindownloader` kèm tự đăng ký Registry HKCU UTF-16 & manifest đa trình duyệt và cơ chế ghép nối RPC 1 chạm có xác nhận trực tiếp trên Desktop (`POST /api/v1/pair/request` & `/pair/claim`), loại bỏ lỗi `401 Unauthorized` khi cài mới.
  - Bổ sung thẻ quản lý Native Messaging trong Cài đặt → Extension Hub, banner phê duyệt ghép nối trên Desktop, và công tắc UI bật/tắt `syncMinSizeFromDesktop` trong Popup tiện ích.
- **Ổn định động cơ, GlassSetup, CI/CD & Công cụ ký `min-signer`**:
  - Giữ trọn toàn bộ động cơ tải Rust `min-core` (32-luồng Dynamic Split, tự động gom single-stream, đồng hồ tốc độ 60s trực tiếp, HLS/DASH/yt-dlp/FFmpeg, 6 thuật toán Checksum, DPAPI, Ed25519 OTA).
  - Khắc phục triệt để GlassSetup (nhận diện đúng `min-downloader.exe`, gộp cài đặt All-Users thành 1 lần UAC duy nhất có escape đường dẫn PowerShell an toàn), bổ sung crate CLI `min-signer` hỗ trợ ký và kiểm tra chữ ký (`--verify`), cùng bộ test tự động đầy đủ cho Frontend, Extension MV3, Rust workspace và kịch bản phát hành Python.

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
