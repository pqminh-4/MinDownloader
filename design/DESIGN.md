# Min Downloader — Modern Native Minimalist Studio (DESIGN.md v3.0)

## 1. Aesthetic & Performance Philosophy
**Min Downloader v3** adopts a **Modern Native Minimalist (Linear / Arc / Windows 11 Refined)** design language built on **Tauri v2 (Rust + React 19 + TypeScript + Tailwind CSS v4)**, engineered for effortless visual clarity and sustained **60–120 FPS** telemetry rendering:
- **Restrained Neutral Surfaces**: Crisp Obsidian Slate (Dark) and Clean Paper Mica (Light) layered cleanly over Windows 11 native Mica/Acrylic with hairline `1px` borders — eliminating neon clutter, full-screen noise filters, and double-stacked `backdrop-filter` blur passes.
- **Single-Row Chrome & Spacious Content**: A 48px unified frameless titlebar merges search, `Ctrl+K` Command Palette, live speed telemetry, primary `+ Add URL`, and a Speed Limit popover. Bulk controls appear contextually only when rows are selected, and the right-hand Inspector Panel stays collapsed by default until a task is clicked.
- **Zero-Thrash 60–120 FPS Telemetry Architecture**:
  - Structural sharing & idle bailout in `useStudioStore` preserve object identity for paused/completed tasks and skip state updates entirely when idle.
  - Row-level Zustand subscriptions (`tasksById[id]`) + `React.memo` ensure only actively downloading rows re-render per 140ms telemetry tick.
  - GPU-composited progress bars (`transform: scaleX`) and Retina DPR-aware HTML5 `<canvas>` renderers for multi-segment byte maps and speed sparklines eliminate layout reflows and SVG blur overhead.

## 2. Color System
### Obsidian Slate (Dark — Default)
- **Canvas**: `#090A0F` (Browser) / `rgba(11, 13, 19, 0.82)` (Tauri Native Mica)
- **Sidebar**: `rgba(13, 15, 22, 0.86)`
- **Surface / Cards**: `#11131B` / `#131620`
- **Elevated / Hover**: `#171A24` / `#191D2A`
- **Hairline Border**: `rgba(255, 255, 255, 0.075)` (Strong: `rgba(255, 255, 255, 0.15)`)
- **Typography**: `#F4F6FA` (Primary), `#A8B1C4` (Secondary), `#6C768B` (Muted)

### Clean Paper Mica (Light)
- **Canvas**: `#F4F6FA` (Browser) / `rgba(246, 248, 252, 0.84)` (Tauri Native Mica Light)
- **Sidebar**: `rgba(255, 255, 255, 0.86)`
- **Surface / Cards**: `#FFFFFF`
- **Elevated / Hover**: `#EEF1F7` / `#F8FAFD`
- **Hairline Border**: `rgba(15, 23, 42, 0.08)` (Strong: `rgba(15, 23, 42, 0.16)`)
- **Typography**: `#0F172A` (Primary), `#475569` (Secondary), `#64748B` (Muted)

### Semantic Accents (Used Sparingly)
- **Primary Cobalt**: `#3B82F6` (`#2563EB` solid CTAs, `#60A5FA` dark highlights)
- **Emerald (Speed & Completed)**: `#10B981`
- **Amber (Paused & Dynamic Split)**: `#F59E0B`
- **Violet (yt-dlp / HLS / FFmpeg Media)**: `#8B5CF6`
- **Rose (Errors & Destructive Actions)**: `#F43F5E`

## 3. Signature v3 Components
1. **`LiquidProgressBar`**: GPU `transform: scaleX` fill with a single compositor-thread specular sheen (`translateX`), smooth indeterminate wave for probing/muxing/verifying, and a subtle Amber leading beacon when dynamic splitting is active.
2. **`HeroProgressCard` + `SegmentCanvas`**: Unified download telemetry header in both `PopupTransferWindow` and the Right Slide-Over Inspector combining large tabular percentage, speed, ETA, `LiquidProgressBar`, and a DPR-aware HTML5 Canvas proportional byte ribbon with pointer hit-test tooltips.
3. **Retina Canvas `SpeedSparkline`**: Smooth monotone cubic-Bezier throughput chart drawn on HTML5 Canvas without SVG Gaussian blur filters.
4. **Modern Rich-Row Download List**: Two-line scannable rows with hover-reveal quick actions, contextual selection bulk bar, and `content-visibility: auto` scroll containment.
