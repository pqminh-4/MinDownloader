# Min Downloader — Precision Multi-Segment Download Studio

Ứng dụng tăng tốc tải xuống đa luồng thế hệ mới thay thế **Internet Download Manager (IDM)** trên Windows, xây dựng trên nền tảng **Tauri v2 (Rust + React 19 + TypeScript + Tailwind CSS v4)** với ngôn ngữ thiết kế **Precision Engineering Dark/Light** từ **Google Stitch MCP**.

## Tính năng nổi bật

- **Dynamic Multi-Segment Engine + Zero-Merge `.minpart` IO**: Chia 8–32 kết nối HTTP `Range` song song, tự động chẻ đôi phân đoạn đang tải chậm giữa chừng (*Mid-Flight Work-Stealing Split*), ghi trực tiếp theo vị trí byte (`FileExt::seek_write`) giúp hoàn tất tệp lớn hàng chục GB tức thì (`0ms` ghép tệp, không tốn gấp đôi dung lượng ổ đĩa).
- **Pause / Resume An toàn & Làm mới Link hết hạn**: Lưu trạng thái phân đoạn thời gian thực vào **SQLite WAL**, tự phục hồi an toàn nếu tắt máy đột ngột và hỗ trợ cập nhật lại URL khi liên kết tải có thời hạn bị hết hạn (`HTTP 403/410`).
- **Tiện ích Mở rộng Chrome / Microsoft Edge / Brave / Cốc Cốc (Manifest V3)**: Tự động bắt liên kết tải xuống kèm `Cookie`, `Referer`, `User-Agent` (nhấn giữ phím `Alt` khi click để tạm bỏ qua giống IDM), menu chuột phải và nút nổi **Shadow-DOM "⚡ Tải Video · Min Downloader"** tự bắt luồng HLS (`.m3u8`), DASH (`.mpd`), MP4.
- **Media & Streaming Grabber Studio (`yt-dlp` + `FFmpeg`)**: Trích xuất video 4K/8K, tách nhạc MP3/FLAC, nhúng phụ đề và ghép luồng tự động qua `FFmpeg` (tích hợp nút cài đặt tự động `yt-dlp.exe` 1-Click).
- **Quản lý Hàng đợi, Lập lịch Khung giờ Đêm, Batch Wildcard & Checksum**: Hỗ trợ mẫu `[01-50]` / `[a-z]`, kiểm tra mã băm `SHA-256` / `BLAKE3` / `MD5`, giới hạn tốc độ *Token Bucket*, chạy ngầm **System Tray**, theo dõi **Clipboard** và cửa sổ nổi **Mini Dropzone**.
- **Song ngữ Việt - Anh & Giao diện Dark / Light**: Chuyển đổi tức thì `0ms` giữa Tiếng Việt (mặc định) và Tiếng Anh.

## Cách chạy & Đóng gói

### 1. Chạy chế độ phát triển (Tauri Desktop Live Reload)
```powershell
pnpm install
pnpm tauri dev
```

### 2. Chạy bộ kiểm thử tự động
```powershell
# Kiểm thử lõi Rust (18 bài test: Dynamic Split, Resume, Checksum, Scheduler, RPC Bridge...)
cargo test --manifest-path src-tauri/Cargo.toml

# Kiểm thử & đóng gói Frontend + Browser Extension
pnpm run typecheck
pnpm run test
pnpm run build
pnpm run ext:build
```

### 3. Đóng gói bộ cài đặt Windows (`.exe` / `.msi`)
```powershell
pnpm tauri build
```

### 4. Cài đặt Tiện ích Chrome / Microsoft Edge
1. Mở `edge://extensions` hoặc `chrome://extensions`.
2. Bật **Developer mode** (*Chế độ dành cho nhà phát triển*).
3. Nhấn **Load unpacked** (*Tải tiện ích đã giải nén*) và chọn thư mục:
   `d:\Antigravity\Min_Downloader\browser-extension\dist`
4. Tiện ích sẽ tự động kết nối với cầu nối cục bộ `http://127.0.0.1:46890` của Min Downloader.

## Phím tắt nhanh
- `Ctrl + N`: Thêm URL tải mới
- `Ctrl + M`: Mở Media & Video Stream Grabber
- `Ctrl + B`: Mở tải hàng loạt Batch Wildcard
- `Ctrl + Q`: Quản lý Hàng đợi & Lập lịch
- Giữ `Alt` + Click liên kết trên trình duyệt: Bỏ qua bắt link tự động
