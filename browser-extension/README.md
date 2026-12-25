# Min Downloader — Browser Integration Module (Manifest V3)

Production-ready browser extension for **Google Chrome**, **Microsoft Edge**, **Brave**, **Cốc Cốc**, and **Mozilla Firefox (MV3)**, bridging browser downloads and media streams directly into **Min Downloader v4.0 Desktop (GPUI)** over the authenticated local RPC bridge (`http://127.0.0.1:46890/api/v1/*`).

## Build & Test

```bash
pnpm --dir browser-extension run typecheck
pnpm --dir browser-extension run test
pnpm --dir browser-extension run build:firefox
pnpm --dir browser-extension run zip
```

Outputs ready-to-load unpacked extensions in `browser-extension/dist/` (Chrome/Edge) and `browser-extension/dist-firefox/` (Firefox MV3):
- `manifest.json` — Manifest V3 configuration (`manifest.firefox.json` for Firefox)
- `alt-bypass.js` — `document_start` instant `Alt+Click` bypass listener
- `background.js` — MV3 service worker (smart download interception, `<350ms` desktop ping with instant browser fallback, origin-scoped cookie forwarding, HLS/DASH/MP4 media sniffer, context menus, batch dispatch)
- `content.js` — Shadow-DOM floating Velocity Azure Video Pill, lightweight `<video>` tracker (no `mousemove` full-DOM scan), and selective batch page link scanner
- `popup.html` / `popup.js` / `popup.css` — Velocity Azure Dark/Light bilingual (`VI | EN`) popup with live per-task controls
- `icons/` — `icon16.png`, `icon32.png`, `icon48.png`, `icon128.png`

## Load Unpacked Extension
- **Chrome / Edge / Brave / Cốc Cốc**: Open `chrome://extensions` → enable **Developer mode** → **Load unpacked** → select `browser-extension/dist`.
- **Firefox**: Open `about:debugging#/runtime/this-firefox` → **Load Temporary Add-on** → select `browser-extension/dist-firefox/manifest.json`.
