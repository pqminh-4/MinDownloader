# Min Downloader — Browser Integration Module (Manifest V3)

Production-ready browser extension for **Google Chrome**, **Microsoft Edge**, **Brave**, **Cốc Cốc**, and **Mozilla Firefox**, bridging browser downloads and media streams directly into **Min Downloader Desktop** over the authenticated local RPC bridge (`http://127.0.0.1:46890/api/v1/*`).

## Build

```bash
# Chrome / Edge / Brave / Cốc Cốc (MV3)
pnpm --dir browser-extension run build

# Firefox MV3 + Chrome MV3
pnpm --dir browser-extension run build:firefox

# Package release ZIP archives (Chrome + Firefox)
pnpm --dir browser-extension run zip
```

Outputs ready-to-load unpacked extensions in `browser-extension/dist/` (Chromium) and `browser-extension/dist-firefox/` (Firefox):
- `manifest.json` — Manifest V3 configuration (Chromium or Firefox variant)
- `background.js` — Self-contained MV3 service worker (smart download interception, `<350ms` desktop ping with instant browser fallback, cookie forwarding, HLS/DASH/MP4 media sniffer, context menus)
- `content.js` — Self-contained IIFE content script (`Alt`-key bypass, Shadow-DOM floating `"⚡ Tải Video · Min Downloader"` pill on `<video>` players, batch page link scanner)
- `popup.html` / `popup.js` / `popup.css` — Sequoia Ocean Cobalt Dark / Warm Ocean Porcelain Light (`#11151C` / `#F5F7FA`) bilingual (`VI | EN`) extension popup
- `icons/` — `icon16.png`, `icon48.png`, `icon128.png`

## Load Unpacked Extension

### Chrome / Edge / Brave / Cốc Cốc
1. Open `chrome://extensions` (or `edge://extensions` / `brave://extensions` / `coccoc://extensions`).
2. Enable **Developer mode** (`Chế độ dành cho nhà phát triển`).
3. Click **Load unpacked** (`Tải tiện ích đã giải nén`) and select `browser-extension/dist`.

### Mozilla Firefox (Temporary / Developer Edition)
1. Open `about:debugging#/runtime/this-firefox`.
2. Click **Load Temporary Add-on...** (`Tải tiện ích tạm thời...`).
3. Select `browser-extension/dist-firefox/manifest.json`.
