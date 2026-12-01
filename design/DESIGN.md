# Min Downloader — Precision Multi-Segment Studio (DESIGN.md)

## 1. Brand & Aesthetic Philosophy
**Min Downloader** is a next-generation desktop download accelerator built to replace Internet Download Manager (IDM), engineered as part of the `Min*` precision desktop suite (alongside `MinViewer 2.0`).
- **Aesthetic**: Precision Engineering Studio — dense, ultra-legible, zero clutter, tactile hairline borders (`1px`), subtle surface hierarchy, real-time telemetry clarity.
- **Bilingual**: Vietnamese-first (`Tiếng Việt`) with seamless English support; every text container must comfortably fit Vietnamese diacritics without clipping.
- **Dual Theme**: Default **Deep Carbon Dark Mode** (`#0B0E14` / `#111620`) with crisp **Studio Light Mode** (`#F8FAFC` / `#FFFFFF`) parity.

## 2. Color System
- **Canvas Background**: `#0B0E14` (Dark) / `#F8FAFC` (Light)
- **Sidebar & Surface Low**: `#111620` (Dark) / `#FFFFFF` (Light)
- **Surface Elevated / Row Hover**: `#182030` (Dark) / `#F1F5F9` (Light)
- **Hairline Border**: `#232D3F` (Dark) / `#E2E8F0` (Light)
- **Primary (Electric Cobalt — Active Connections & Primary CTA)**: `#2563EB` (Hover `#3B82F6`, Soft Glow `rgba(37, 99, 235, 0.18)`)
- **Secondary (Emerald Throughput — Live Speed & Completed Segments)**: `#10B981`
- **Tertiary (Amber — Dynamic Segment Split, Paused & Queued)**: `#F59E0B`
- **Media Accent (Violet — yt-dlp / HLS / FFmpeg Stream)**: `#8B5CF6`
- **Danger (Crimson — Failed / Checksum Mismatch)**: `#EF4444`

## 3. Typography
- **Headings & UI Prose**: `Be Vietnam Pro` (Weights: 400, 500, 600, 700)
- **Telemetry, Speeds, Byte Offsets, ETA & Hashes**: `JetBrains Mono` with `font-variant-numeric: tabular-nums` so fast-ticking transfer metrics (`148.4 MB/s`, `16/16 Conn`, `SHA-256`) never jitter horizontally.

## 4. Signature UI Components
1. **Dynamic Segment Map Bar (IDM Reimagined)**: A 16-to-32 block horizontal ribbon showing real-time byte segments: Cobalt blocks pulsing where active workers write, Emerald blocks for completed ranges, Amber markers where dynamic work-stealing splits occurred, and dark slate for remaining bytes.
2. **Real-Time Throughput Sparkline**: Smooth emerald/cobalt area sparkline in the sidebar footer and transfer dialog showing live bandwidth (`MB/s`) and peak rate.
3. **Dense Command Toolbar**: Crisp icon+label action bar (`Thêm URL`, `Bắt Video`, `Batch URL`, `Tiếp tục`, `Tạm dừng`, `Hàng đợi`, `Giới hạn tốc độ`) with keyboard shortcut hints.
4. **Bottom Inspector Drawer**: Collapsible split pane inspecting the selected download's 16–32 individual HTTP Range connections, server response headers (`Accept-Ranges: bytes`, `ETag`), and Checksum verification status.
