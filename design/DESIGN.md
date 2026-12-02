# Min Downloader — Futuristic Glassmorphism Studio (DESIGN.md v2.0)

## 1. Brand & Aesthetic Philosophy
**Min Downloader** is a next-generation multi-segment desktop download accelerator built on **Tauri v2 (Rust + React 19 + TypeScript + Tailwind CSS v4)**, styled with a **Futuristic Glassmorphism (Raycast / Linear)** aesthetic:
- **Atmospheric Frosted Glass (Acrylic / Mica)**: Real Windows 11 Mica / Windows 10 Acrylic OS backdrop layered beneath translucent frosted glass planes, razor-thin specular top rims (`inset 0 1px 0`), ambient Aurora glow orbs, and subtle micro-noise grain.
- **Restrained Aurora Accents**: Precision `1px` Indigo → Cyan → Violet hairline borders (`mask-composite`) reserved for focal surfaces (primary CTAs, selected task indicator, modals, `Ctrl+K` Command Palette, active Mini Dropzone) — high clarity, zero visual clutter.
- **60 FPS Motion Discipline**: Spring physics via `motion` (`layoutId` sliding pills, `AnimatePresence` frosted modals, smooth drawer springs, cubic-bezier glowing sparklines) while keeping `backdrop-filter` strictly on major structural planes so `140ms` live telemetry ticks never drop frames.
- **Bilingual & Dual Theme**: Vietnamese-first (`Tiếng Việt`) + English (`0ms` switch), full parity between **Obsidian Aurora (Dark)** and **Frosted Mica Pearl (Light)**.

## 2. Color System
### Obsidian Aurora (Dark Mode — Default)
- **Canvas Base**: `#05070E` (Browser) / `rgba(6, 9, 18, 0.72)` (Tauri Native Mica/Acrylic)
- **Glass Sidebar**: `rgba(10, 14, 26, 0.62)` + `blur(24px) saturate(165%)`
- **Glass Surface**: `rgba(13, 18, 32, 0.54)` + `blur(18px) saturate(150%)`
- **Glass Elevated**: `rgba(24, 33, 56, 0.54)`
- **Glass Modal**: `rgba(10, 14, 26, 0.84)` + `blur(32px) saturate(185%)`
- **Hairline Border**: `rgba(148, 163, 184, 0.14)` (Strong: `rgba(148, 163, 184, 0.28)`)
- **Typography**: `#F8FAFC` (Primary), `#CBD5E1` (Secondary), `#7E8EA8` (Muted)

### Frosted Mica Pearl (Light Mode)
- **Canvas Base**: `#EDF1F9` (Browser) / `rgba(241, 245, 252, 0.72)` (Tauri Native Mica Light)
- **Glass Sidebar**: `rgba(255, 255, 255, 0.70)` + `blur(24px) saturate(165%)`
- **Glass Surface**: `rgba(255, 255, 255, 0.76)` + `blur(18px) saturate(150%)`
- **Glass Elevated**: `rgba(241, 245, 252, 0.82)`
- **Glass Modal**: `rgba(255, 255, 255, 0.90)` + `blur(32px) saturate(185%)`
- **Hairline Border**: `rgba(15, 23, 42, 0.09)` (Strong: `rgba(15, 23, 42, 0.18)`)

### Semantic Aurora Accents
- **Aurora Indigo / Electric Cobalt (Primary)**: `#6366F1` → `#3B82F6` → `#38BDF8`
- **Emerald Throughput (Speed & Completed)**: `#10B981`
- **Solar Amber (Dynamic Split, Paused & Queued)**: `#F59E0B`
- **Quantum Violet (yt-dlp / HLS / FFmpeg Media)**: `#A855F7`
- **Laser Rose (Failed / Destructive / Mismatch)**: `#F43F5E`

## 3. Typography
- **UI & Headings**: `Be Vietnam Pro` (`400, 500, 600, 700`) for crisp Vietnamese diacritics.
- **Telemetry, Speeds, Byte Offsets, Shortcuts & Hashes**: `JetBrains Mono` with `font-variant-numeric: tabular-nums`.

## 4. Signature Futuristic Components
1. **Frameless Glass Titlebar & Telemetry Capsule**: Seamless `data-tauri-drag-region` top bar with live speed pill, active sockets counter, `Ctrl+K` Command Palette trigger, and minimalist native window controls.
2. **Raycast Command Palette (`Ctrl+K`)**: Floating frosted launcher with Aurora top beam and instant keyboard filtering over studio commands and active tasks.
3. **Optical Dynamic Segment Map Bar**: Luminous 16–32 block byte allocation ribbon and micro-tile matrix with animated Indigo-Cyan active beams and Solar Amber dynamic split beacons.
4. **Glowing Cubic-Bezier Speed Sparkline**: Smooth monotone curve with Aurora gradient stroke, soft bloom glow, and live pulsing rightmost point.
