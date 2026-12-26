# Min Downloader — Browser Integration Module (Manifest V3)

Production-ready browser extension for **Google Chrome**, **Microsoft Edge**, **Brave**, and **Cốc Cốc**, bridging browser downloads and media streams directly into **Min Downloader Desktop** over the authenticated local RPC bridge (`http://127.0.0.1:46890/api/v1/*`).

## Build

```bash
pnpm --dir browser-extension run build
```

Outputs a ready-to-load unpacked extension in `browser-extension/dist/`:
- `manifest.json` — Manifest V3 configuration
- `background.js` — Self-contained MV3 service worker (smart download interception, `<350ms` desktop ping with instant browser fallback, cookie forwarding, HLS/DASH/MP4 media sniffer, context menus)
- `content.js` — Self-contained IIFE content script (`Alt`-key bypass, Shadow-DOM floating `"⚡ Tải Video · Min Downloader"` pill on `<video>` players, batch page link scanner)
- `popup.html` / `popup.js` / `popup.css` — Precision Dark/Light (`#0B0E14` / `#F8FAFC`) bilingual (`VI | EN`) extension popup
- `icons/` — `icon16.png`, `icon48.png`, `icon128.png`

## Load Unpacked Extension
1. Open `chrome://extensions` (or `edge://extensions` / `coccoc://extensions`).
2. Enable **Developer mode** (`Chế độ dành cho nhà phát triển`).
3. Click **Load unpacked** (`Tải tiện ích đã giải nén`) and select `browser-extension/dist`.
