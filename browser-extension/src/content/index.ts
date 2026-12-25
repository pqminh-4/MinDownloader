import { formatBytes, t } from "../shared/i18n";
import {
  buildStreamingPageCandidate,
  extractFileNameFromUrl,
  getFileExtension,
  getSettings,
  isDomainMuted,
  isDownloadableExtension,
  isStreamingVideoPageUrl,
  normalizeHostname,
  onSettingsChanged,
} from "../shared/storage";
import type {
  ExtensionLanguage,
  ExtensionRuntimeMessage,
  ScannedPageLink,
  SniffedStream,
} from "../shared/types";

declare global {
  interface Window {
    __MIN_DL_CONTENT_INITIALIZED__?: boolean;
  }
}

if (!window.__MIN_DL_CONTENT_INITIALIZED__) {
  window.__MIN_DL_CONTENT_INITIALIZED__ = true;
  initMinDownloaderContentScript();
}

function initMinDownloaderContentScript(): void {
  // Skip tiny about:blank sandbox frames with no documentElement
  if (!document.documentElement) return;

  let currentLang: ExtensionLanguage = "vi";
  let showVideoPillSetting = true;
  let customAllowExtensions: string[] = [];
  let customDenyExtensions: string[] = [];
  let domainMuted = false;
  let dismissedForCurrentUrl = false;
  let lastObservedPageUrl = location.href;

  let sniffedStreams: SniffedStream[] = [];
  let activeVideoEl: HTMLVideoElement | null = null;
  let dropdownOpen = false;
  let pointerInsidePill = false;
  let pillRevealUntil = 0;
  let hideTimer: number | null = null;
  let positionRafId: number | null = null;
  let pendingReveal = false;
  let lastMutationSyncAt = 0;
  let shadowVideoCache: HTMLVideoElement[] = [];
  let lastShadowScanAt = 0;

  // Shadow DOM references
  let shadowHost: HTMLDivElement | null = null;
  let shadowRootRef: ShadowRoot | null = null;
  let pillContainerEl: HTMLDivElement | null = null;
  let primaryBtnLabelEl: HTMLSpanElement | null = null;
  let primaryBadgeEl: HTMLSpanElement | null = null;
  let qualityToggleBtnEl: HTMLButtonElement | null = null;
  let qualityCountEl: HTMLSpanElement | null = null;
  let muteBtnEl: HTMLButtonElement | null = null;
  let closeBtnEl: HTMLButtonElement | null = null;
  let dropdownEl: HTMLDivElement | null = null;
  let toastContainerEl: HTMLDivElement | null = null;

  function safeSendMessage<T = unknown>(
    msg: ExtensionRuntimeMessage
  ): Promise<T | null> {
    return new Promise((resolve) => {
      try {
        if (!chrome.runtime?.id) {
          resolve(null);
          return;
        }
        chrome.runtime.sendMessage(msg, (response: T) => {
          if (chrome.runtime.lastError) {
            resolve(null);
            return;
          }
          resolve(response ?? null);
        });
      } catch {
        resolve(null);
      }
    });
  }

  // Note: Alt-Key Bypass is registered exclusively in `alt-bypass.ts` at `document_start`
  // to guarantee zero duplicate IPC messages on Alt+Click.

  // -------------------------------------------------------------------------
  // 2. Shadow DOM Floating Video Pill & Toast UI
  // -------------------------------------------------------------------------

  function createBrandLogoSvg(): SVGSVGElement {
    const NS = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(NS, "svg");
    svg.setAttribute("viewBox", "0 0 64 64");
    svg.setAttribute("width", "16");
    svg.setAttribute("height", "16");
    svg.setAttribute("fill", "none");

    const defs = document.createElementNS(NS, "defs");
    const grad = document.createElementNS(NS, "linearGradient");
    grad.setAttribute("id", "min-v2-grad");
    grad.setAttribute("x1", "0");
    grad.setAttribute("y1", "0");
    grad.setAttribute("x2", "64");
    grad.setAttribute("y2", "64");
    grad.setAttribute("gradientUnits", "userSpaceOnUse");
    const stop1 = document.createElementNS(NS, "stop");
    stop1.setAttribute("offset", "0%");
    stop1.setAttribute("stop-color", "#0EA5E9");
    const stop2 = document.createElementNS(NS, "stop");
    stop2.setAttribute("offset", "100%");
    stop2.setAttribute("stop-color", "#A855F7");
    grad.appendChild(stop1);
    grad.appendChild(stop2);
    defs.appendChild(grad);
    svg.appendChild(defs);

    const addEl = (tag: string, attrs: Record<string, string>) => {
      const el = document.createElementNS(NS, tag);
      for (const [k, v] of Object.entries(attrs)) {
        el.setAttribute(k, v);
      }
      svg.appendChild(el);
    };

    addEl("rect", {
      x: "3",
      y: "3",
      width: "58",
      height: "58",
      rx: "15",
      fill: "url(#min-v2-grad)",
    });
    addEl("path", {
      d: "M32 16V39M21 29L32 40L43 29",
      stroke: "#FFFFFF",
      "stroke-width": "5.5",
      "stroke-linecap": "round",
      "stroke-linejoin": "round",
    });
    addEl("rect", {
      x: "17",
      y: "45",
      width: "30",
      height: "5",
      rx: "2.5",
      fill: "#E0F2FE",
    });
    return svg;
  }

  function resolveShadowMountTarget(): HTMLElement | null {
    const fsEl = document.fullscreenElement as HTMLElement | null;
    if (
      fsEl &&
      !(fsEl instanceof HTMLVideoElement) &&
      !(fsEl instanceof HTMLAudioElement) &&
      !(fsEl instanceof HTMLIFrameElement) &&
      !(fsEl instanceof HTMLObjectElement)
    ) {
      return fsEl;
    }
    return document.documentElement;
  }

  function ensureShadowUi(): void {
    const mountTarget = resolveShadowMountTarget();
    if (!mountTarget) return;

    if (shadowHost && shadowRootRef) {
      if (shadowHost.parentElement !== mountTarget) {
        mountTarget.appendChild(shadowHost);
      }
      return;
    }

    const host = document.createElement("div");
    host.id = "min-downloader-shadow-host";
    host.setAttribute("data-min-downloader", "1");
    host.style.cssText =
      "all: initial !important; position: fixed !important; inset: 0 !important; width: 0 !important; height: 0 !important; overflow: visible !important; pointer-events: none !important; z-index: 2147483646 !important;";

    const root = host.attachShadow({ mode: "open" });

    const styleEl = document.createElement("style");
    styleEl.textContent = `
      :host {
        all: initial;
      }
      * {
        box-sizing: border-box;
        font-family: 'Be Vietnam Pro', 'Segoe UI', system-ui, -apple-system, BlinkMacSystemFont, sans-serif;
      }
      .min-pill-anchor {
        position: fixed;
        top: -9999px;
        left: -9999px;
        z-index: 2147483646;
        pointer-events: none;
        display: flex;
        flex-direction: column;
        align-items: flex-end;
        gap: 6px;
        opacity: 0;
        transform: translateY(-4px);
        transition: opacity 150ms ease, transform 150ms ease;
        user-select: none;
      }
      .min-pill-anchor.visible {
        opacity: 1;
        transform: translateY(0);
        pointer-events: auto;
      }
      .min-pill-anchor.hidden-hard {
        display: none !important;
      }
      .min-pill-bar {
        position: relative;
        overflow: hidden;
        display: inline-flex;
        align-items: center;
        gap: 2px;
        background: rgba(11, 16, 28, 0.86);
        backdrop-filter: blur(28px) saturate(170%);
        -webkit-backdrop-filter: blur(28px) saturate(170%);
        border: 1px solid rgba(203, 224, 255, 0.16);
        border-radius: 10px;
        padding: 3px;
        box-shadow:
          0 10px 26px rgba(0, 0, 0, 0.54),
          0 2px 10px -2px rgba(14, 165, 233, 0.24),
          inset 0 1px 0 rgba(255, 255, 255, 0.14);
        color: #F8FAFF;
      }
      .min-pill-bar::before {
        content: "";
        position: absolute;
        inset: 0 0 auto 0;
        height: 1px;
        pointer-events: none;
        background: linear-gradient(90deg, transparent 8%, #0EA5E9 30%, rgba(255, 255, 255, 0.78) 52%, #A855F7 74%, transparent 92%);
      }
      .min-btn-main {
        appearance: none;
        border: 1px solid rgba(255, 255, 255, 0.24);
        background: linear-gradient(135deg, rgba(14, 165, 233, 0.92) 0%, rgba(99, 102, 241, 0.88) 52%, rgba(168, 85, 247, 0.88) 100%);
        color: #F8FBFF;
        font-size: 11px;
        font-weight: 600;
        letter-spacing: -0.005em;
        line-height: 1;
        height: 25px;
        padding: 0 8.5px;
        border-radius: 6.5px;
        cursor: pointer;
        display: inline-flex;
        align-items: center;
        gap: 5px;
        white-space: nowrap;
        box-shadow:
          inset 0 1px 0 rgba(255, 255, 255, 0.32),
          0 1px 2px rgba(0, 0, 0, 0.28),
          0 2px 8px rgba(14, 165, 233, 0.28);
        transition: filter 140ms ease, border-color 140ms ease, box-shadow 140ms ease, transform 120ms ease;
      }
      .min-btn-main:hover {
        filter: brightness(1.07);
        border-color: rgba(255, 255, 255, 0.38);
        box-shadow:
          inset 0 1px 0 rgba(255, 255, 255, 0.42),
          0 2px 4px rgba(0, 0, 0, 0.32),
          0 3px 12px rgba(14, 165, 233, 0.38);
      }
      .min-btn-main:active {
        transform: translateY(0.5px);
      }
      .min-badge {
        font-family: 'JetBrains Mono', 'Cascadia Mono', Consolas, monospace;
        font-variant-numeric: tabular-nums;
        font-size: 9.2px;
        font-weight: 700;
        letter-spacing: 0.02em;
        padding: 1.5px 5px;
        border-radius: 4.5px;
        background: rgba(5, 7, 14, 0.40);
        color: #E2E8F0;
        border: 1px solid rgba(255, 255, 255, 0.18);
      }
      .min-icon-btn {
        appearance: none;
        border: 1px solid rgba(203, 224, 255, 0.09);
        background: linear-gradient(180deg, rgba(255, 255, 255, 0.068) 0%, rgba(255, 255, 255, 0.02) 100%);
        color: #CBD5E1;
        font-size: 10.5px;
        font-weight: 600;
        height: 24px;
        min-width: 24px;
        padding: 0 5.5px;
        border-radius: 6px;
        box-shadow:
          inset 0 1px 0 rgba(255, 255, 255, 0.08),
          0 1px 2px rgba(0, 0, 0, 0.22);
        cursor: pointer;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        gap: 3.5px;
        transition: background 140ms ease, border-color 140ms ease, color 140ms ease, transform 120ms ease;
      }
      .min-icon-btn:hover {
        background: linear-gradient(180deg, rgba(255, 255, 255, 0.13) 0%, rgba(255, 255, 255, 0.05) 100%);
        border-color: rgba(56, 189, 248, 0.36);
        color: #F8FBFF;
      }
      .min-icon-btn:active {
        transform: translateY(0.5px);
      }
      .min-icon-btn.danger:hover {
        background: linear-gradient(180deg, rgba(244, 63, 94, 0.26) 0%, rgba(225, 29, 72, 0.16) 100%);
        border-color: rgba(251, 113, 133, 0.44);
        color: #FFF1F2;
      }
      .min-count-chip {
        font-family: 'JetBrains Mono', 'Cascadia Mono', Consolas, monospace;
        font-variant-numeric: tabular-nums;
        font-size: 9.2px;
        color: #D8B4FE;
        background: rgba(168, 85, 247, 0.20);
        border: 1px solid rgba(168, 85, 247, 0.36);
        border-radius: 4.5px;
        padding: 0.5px 4.5px;
      }
      .min-dropdown {
        position: relative;
        width: 304px;
        max-height: 264px;
        overflow-y: auto;
        background: rgba(11, 16, 28, 0.92);
        backdrop-filter: blur(30px) saturate(175%);
        -webkit-backdrop-filter: blur(30px) saturate(175%);
        border: 1px solid rgba(203, 224, 255, 0.16);
        border-radius: 12px;
        box-shadow:
          0 18px 42px rgba(0, 0, 0, 0.68),
          inset 0 1px 0 rgba(14, 165, 233, 0.30);
        padding: 5px;
        display: none;
        flex-direction: column;
        gap: 2px;
      }
      .min-dropdown.open {
        display: flex;
      }
      .min-dropdown-header {
        font-size: 10.2px;
        font-weight: 600;
        color: #94A3B8;
        padding: 4px 7px 5px;
        border-bottom: 1px solid rgba(148, 163, 184, 0.14);
        margin-bottom: 2px;
        display: flex;
        align-items: center;
        justify-content: space-between;
      }
      .min-stream-item {
        appearance: none;
        border: 1px solid transparent;
        background: transparent;
        color: #F8FAFC;
        width: 100%;
        text-align: left;
        padding: 5.5px 7.5px;
        border-radius: 7px;
        cursor: pointer;
        display: flex;
        align-items: center;
        gap: 7px;
        transition: background 130ms ease, border-color 130ms ease;
      }
      .min-stream-item:hover {
        background: rgba(99, 102, 241, 0.14);
        border-color: rgba(129, 140, 248, 0.30);
      }
      .min-stream-tag {
        font-family: 'JetBrains Mono', 'Cascadia Mono', Consolas, monospace;
        font-size: 9.2px;
        font-weight: 700;
        padding: 1.5px 5px;
        border-radius: 4.5px;
        flex-shrink: 0;
        background: rgba(56, 189, 248, 0.16);
        color: #38BDF8;
        border: 1px solid rgba(56, 189, 248, 0.30);
      }
      .min-stream-tag.media {
        background: rgba(168, 85, 247, 0.18);
        color: #D8B4FE;
        border-color: rgba(168, 85, 247, 0.36);
      }
      .min-stream-info {
        flex: 1;
        min-width: 0;
        display: flex;
        flex-direction: column;
        gap: 1.5px;
      }
      .min-stream-name {
        font-size: 11px;
        font-weight: 500;
        color: #F8FAFC;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
      }
      .min-stream-meta {
        font-family: 'JetBrains Mono', 'Cascadia Mono', Consolas, monospace;
        font-variant-numeric: tabular-nums;
        font-size: 9.6px;
        color: #94A3B8;
      }
      .min-mute-footer {
        border-top: 1px solid rgba(148, 163, 184, 0.14);
        margin-top: 2px;
        padding-top: 4px;
        display: flex;
        justify-content: space-between;
        gap: 4px;
      }
      .min-mute-action {
        appearance: none;
        border: 1px solid transparent;
        background: transparent;
        color: #94A3B8;
        font-size: 10.6px;
        padding: 5px 7.5px;
        border-radius: 6.5px;
        cursor: pointer;
        width: 100%;
        text-align: left;
        display: inline-flex;
        align-items: center;
        gap: 6px;
        transition: background 130ms ease, border-color 130ms ease, color 130ms ease;
      }
      .min-mute-action:hover {
        background: linear-gradient(180deg, rgba(244, 63, 94, 0.22) 0%, rgba(225, 29, 72, 0.14) 100%);
        border-color: rgba(251, 113, 133, 0.34);
        color: #FFF1F2;
      }
      .min-toast-stack {
        position: fixed;
        top: 16px;
        right: 16px;
        z-index: 2147483647;
        display: flex;
        flex-direction: column;
        gap: 8px;
        pointer-events: none;
      }
      .min-toast {
        background: rgba(9, 14, 29, 0.9);
        backdrop-filter: blur(24px) saturate(185%);
        -webkit-backdrop-filter: blur(24px) saturate(185%);
        color: #F8FAFC;
        border: 1px solid rgba(148, 163, 184, 0.24);
        border-left: 3px solid #10B981;
        border-radius: 12px;
        padding: 9px 14px;
        font-size: 12px;
        font-weight: 500;
        box-shadow: 0 14px 34px rgba(0, 0, 0, 0.58), inset 0 1px 0 rgba(255, 255, 255, 0.14);
        opacity: 0;
        transform: translateY(-6px);
        transition: opacity 160ms ease, transform 160ms ease;
        max-width: 340px;
      }
      .min-toast.show {
        opacity: 1;
        transform: translateY(0);
      }
      .min-toast.error {
        border-left-color: #F43F5E;
      }
      .min-toast.info {
        border-left-color: #38BDF8;
      }
    `;

    pillContainerEl = document.createElement("div");
    pillContainerEl.className = "min-pill-anchor hidden-hard";

    pillContainerEl.addEventListener("mouseenter", () => {
      pointerInsidePill = true;
      if (hideTimer !== null) {
        window.clearTimeout(hideTimer);
        hideTimer = null;
      }
      pillContainerEl?.classList.add("visible");
    });

    pillContainerEl.addEventListener("mouseleave", () => {
      pointerInsidePill = false;
      if (!dropdownOpen) {
        schedulePillAutoFade(1200);
      }
    });

    const barEl = document.createElement("div");
    barEl.className = "min-pill-bar";

    const mainBtn = document.createElement("button");
    mainBtn.type = "button";
    mainBtn.className = "min-btn-main";

    const brandMarkWrap = document.createElement("span");
    brandMarkWrap.style.cssText =
      "display:inline-flex;align-items:center;justify-content:center;width:16px;height:16px;flex-shrink:0;";
    brandMarkWrap.appendChild(createBrandLogoSvg());

    primaryBtnLabelEl = document.createElement("span");
    primaryBtnLabelEl.textContent = t(currentLang).pillDownloadVideo;

    primaryBadgeEl = document.createElement("span");
    primaryBadgeEl.className = "min-badge";
    primaryBadgeEl.textContent = "VIDEO";

    mainBtn.appendChild(brandMarkWrap);
    mainBtn.appendChild(primaryBtnLabelEl);
    mainBtn.appendChild(primaryBadgeEl);

    mainBtn.addEventListener("click", (e) => {
      e.preventDefault();
      e.stopPropagation();
      const candidates = getEffectiveVideoStreams();
      const top = candidates[0];
      if (top) {
        void triggerStreamDownload(top);
      }
    });

    const makeLucideSvg = (paths: string[], size = 13): SVGSVGElement => {
      const NS = "http://www.w3.org/2000/svg";
      const s = document.createElementNS(NS, "svg");
      s.setAttribute("viewBox", "0 0 24 24");
      s.setAttribute("width", String(size));
      s.setAttribute("height", String(size));
      s.setAttribute("fill", "none");
      s.setAttribute("stroke", "currentColor");
      s.setAttribute("stroke-width", "2");
      s.setAttribute("stroke-linecap", "round");
      s.setAttribute("stroke-linejoin", "round");
      for (const d of paths) {
        const p = document.createElementNS(NS, "path");
        p.setAttribute("d", d);
        s.appendChild(p);
      }
      return s;
    };

    qualityToggleBtnEl = document.createElement("button");
    qualityToggleBtnEl.type = "button";
    qualityToggleBtnEl.className = "min-icon-btn";
    qualityToggleBtnEl.title = t(currentLang).pillSelectQuality;

    qualityCountEl = document.createElement("span");
    qualityCountEl.className = "min-count-chip";
    qualityCountEl.textContent = "1";

    qualityToggleBtnEl.appendChild(qualityCountEl);
    qualityToggleBtnEl.appendChild(makeLucideSvg(["m6 9 6 6 6-6"], 12.5));

    qualityToggleBtnEl.addEventListener("click", (e) => {
      e.preventDefault();
      e.stopPropagation();
      dropdownOpen = !dropdownOpen;
      renderDropdownItems();
      dropdownEl?.classList.toggle("open", dropdownOpen);
    });

    muteBtnEl = document.createElement("button");
    muteBtnEl.type = "button";
    muteBtnEl.className = "min-icon-btn danger";
    muteBtnEl.appendChild(
      makeLucideSvg([
        "M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.747 10.747 0 0 1-1.444 2.49",
        "M14.084 14.158a3 3 0 0 1-4.242-4.242",
        "M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143",
        "m2 2 20 20",
      ], 13)
    );
    muteBtnEl.addEventListener("click", (e) => {
      e.preventDefault();
      e.stopPropagation();
      void muteCurrentDomainFromPill();
    });

    closeBtnEl = document.createElement("button");
    closeBtnEl.type = "button";
    closeBtnEl.className = "min-icon-btn danger";
    closeBtnEl.appendChild(makeLucideSvg(["M18 6 6 18", "m6 6 12 12"], 13));
    closeBtnEl.addEventListener("click", (e) => {
      e.preventDefault();
      e.stopPropagation();
      dismissedForCurrentUrl = true;
      dropdownOpen = false;
      hidePillHard();
    });

    barEl.appendChild(mainBtn);
    barEl.appendChild(qualityToggleBtnEl);
    barEl.appendChild(muteBtnEl);
    barEl.appendChild(closeBtnEl);

    dropdownEl = document.createElement("div");
    dropdownEl.className = "min-dropdown";

    pillContainerEl.appendChild(barEl);
    pillContainerEl.appendChild(dropdownEl);

    toastContainerEl = document.createElement("div");
    toastContainerEl.className = "min-toast-stack";

    root.appendChild(styleEl);
    root.appendChild(pillContainerEl);
    root.appendChild(toastContainerEl);
    mountTarget.appendChild(host);
    shadowHost = host;
    shadowRootRef = root;
  }

  function showShadowToast(
    message: string,
    variant: "success" | "error" | "info" = "success"
  ): void {
    ensureShadowUi();
    if (!toastContainerEl) return;

    const toast = document.createElement("div");
    toast.className = `min-toast ${variant}`;
    toast.textContent = message;
    toastContainerEl.appendChild(toast);

    requestAnimationFrame(() => {
      toast.classList.add("show");
    });

    window.setTimeout(() => {
      toast.classList.remove("show");
      window.setTimeout(() => {
        toast.remove();
      }, 200);
    }, 3200);
  }

  async function muteCurrentDomainFromPill(): Promise<void> {
    const host = normalizeHostname(location.href);
    if (!host) return;
    domainMuted = true;
    dropdownOpen = false;
    hidePillHard();
    await safeSendMessage({
      type: "MUTE_DOMAIN",
      hostname: host,
      muted: true,
    });
  }

  async function triggerStreamDownload(stream: SniffedStream): Promise<void> {
    dropdownOpen = false;
    dropdownEl?.classList.remove("open");

    const res = await safeSendMessage<{ ok: boolean; error?: string }>({
      type: "TRIGGER_STREAM_DOWNLOAD",
      stream,
      pageUrl: location.href,
      pageTitle: document.title,
    });

    // Background already sends SHOW_TOAST to tab, but if we are in an iframe or fallback needed:
    if (!res) {
      showShadowToast(t(currentLang).toastDesktopOffline, "error");
    }
  }

  // -------------------------------------------------------------------------
  // 3. Stream Resolution & Video Element Positioning
  // -------------------------------------------------------------------------

  function extractDirectVideoElementStream(
    video: HTMLVideoElement | null
  ): SniffedStream | null {
    if (!video) return null;
    const candidates: string[] = [];
    if (video.currentSrc) candidates.push(video.currentSrc);
    if (video.src) candidates.push(video.src);
    const sourceEls = video.querySelectorAll("source[src]");
    sourceEls.forEach((s) => {
      const srcAttr = s.getAttribute("src");
      if (srcAttr) {
        try {
          candidates.push(new URL(srcAttr, document.baseURI).href);
        } catch {
          // Ignore invalid source
        }
      }
    });

    for (const url of candidates) {
      if (!url.startsWith("http://") && !url.startsWith("https://")) continue;
      if (url.includes("googlevideo.com/videoplayback")) continue;

      const ext = getFileExtension(url);
      const isManifest = ext === "m3u8" || ext === "mpd";
      const height = video.videoHeight;
      const quality =
        height >= 2160
          ? "4K · 2160p"
          : height >= 1440
            ? "2K · 1440p"
            : height >= 1080
              ? "1080p"
              : height >= 720
                ? "720p"
                : height > 0
                  ? `${height}p`
                  : "Direct";

      const cleanTitle = document.title
        .replace(/[<>:"/\\|?*\x00-\x1F]/g, " ")
        .replace(/\s+/g, " ")
        .trim();
      const fallbackName = cleanTitle
        ? `${cleanTitle.slice(0, 90)}.${isManifest ? "mp4" : ext || "mp4"}`
        : extractFileNameFromUrl(url) || "video.mp4";

      return {
        id: `dom:${url}`,
        url,
        tabId: -1,
        streamType: ext === "m3u8" ? "hls" : ext === "mpd" ? "dash" : "mp4",
        badge: isManifest ? ext.toUpperCase() : (ext || "MP4").toUpperCase(),
        qualityLabel: quality,
        fileName: isManifest ? fallbackName : extractFileNameFromUrl(url) || fallbackName,
        mimeType: isManifest ? null : "video/mp4",
        sizeBytes: null,
        referer: location.href,
        tabTitle: document.title,
        detectedAt: Date.now(),
        isMediaStream: isManifest,
      };
    }
    return null;
  }

  function getEffectiveVideoStreams(): SniffedStream[] {
    const result: SniffedStream[] = [];
    const seenUrls = new Set<string>();

    const pushUnique = (item: SniffedStream | null) => {
      if (!item || !item.url) return;
      if (seenUrls.has(item.url)) return;
      seenUrls.add(item.url);
      result.push(item);
    };

    // 1. Streaming platform page-level yt-dlp stream (YouTube, Vimeo, Twitch, TikTok...)
    if (isStreamingVideoPageUrl(location.href)) {
      pushUnique(buildStreamingPageCandidate(-1, location.href, document.title));
    }

    // 2. Network-sniffed HLS / DASH / MP4 streams from Background
    for (const s of sniffedStreams) {
      pushUnique(s);
    }

    // 3. Direct <video src="https://..."> fallback
    pushUnique(extractDirectVideoElementStream(activeVideoEl));

    return result;
  }

  function isQualifyingVideo(video: HTMLVideoElement): boolean {
    if (!video.isConnected) return false;
    const rect = video.getBoundingClientRect();
    if (rect.width < 220 || rect.height < 125) return false;
    if (
      rect.bottom < 48 ||
      rect.top > window.innerHeight - 48 ||
      rect.right < 80 ||
      rect.left > window.innerWidth - 40
    ) {
      return false;
    }
    const style = window.getComputedStyle(video);
    if (style.display === "none" || style.visibility === "hidden" || Number(style.opacity) === 0) {
      return false;
    }
    return true;
  }

  function scanShadowDomVideos(root: ParentNode, out: HTMLVideoElement[], depth = 0): void {
    if (depth > 3) return;
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT);
    let node: Node | null = walker.nextNode();
    let visited = 0;
    while (node && visited < 1200) {
      visited++;
      const el = node as HTMLElement;
      if (el !== shadowHost && el.shadowRoot) {
        el.shadowRoot.querySelectorAll("video").forEach((v) => out.push(v as HTMLVideoElement));
        scanShadowDomVideos(el.shadowRoot, out, depth + 1);
      }
      node = walker.nextNode();
    }
  }

  /**
   * Fast O(videos) collector — NEVER calls `querySelectorAll("*")` on mousemove!
   * Uses live `document.getElementsByTagName("video")` plus a throttled Shadow DOM cache.
   */
  function getAllVideosFast(forceShadowRefresh = false): HTMLVideoElement[] {
    const live = document.getElementsByTagName("video");
    const out: HTMLVideoElement[] = [];
    for (let i = 0; i < live.length; i++) {
      out.push(live[i]!);
    }
    const now = Date.now();
    if (forceShadowRefresh || (out.length === 0 && now - lastShadowScanAt > 2500)) {
      lastShadowScanAt = now;
      const found: HTMLVideoElement[] = [];
      if (document.body) {
        scanShadowDomVideos(document.body, found, 0);
      }
      shadowVideoCache = found;
    } else if (shadowVideoCache.length > 0) {
      shadowVideoCache = shadowVideoCache.filter((v) => v.isConnected);
    }
    for (const sv of shadowVideoCache) {
      if (!out.includes(sv)) out.push(sv);
    }
    return out;
  }

  function pickBestVideoElement(): HTMLVideoElement | null {
    if (activeVideoEl && isQualifyingVideo(activeVideoEl)) {
      return activeVideoEl;
    }
    const videos = getAllVideosFast(false);
    let best: HTMLVideoElement | null = null;
    let bestArea = 0;

    for (const v of videos) {
      if (!isQualifyingVideo(v)) continue;
      const rect = v.getBoundingClientRect();
      const area = rect.width * rect.height * (!v.paused ? 1.5 : 1);
      if (area > bestArea) {
        bestArea = area;
        best = v;
      }
    }
    activeVideoEl = best;
    return best;
  }

  function renderDropdownItems(): void {
    if (!dropdownEl) return;
    const strings = t(currentLang);
    const streams = getEffectiveVideoStreams();
    const host = normalizeHostname(location.href);

    dropdownEl.textContent = "";

    const header = document.createElement("div");
    header.className = "min-dropdown-header";
    header.textContent = `${strings.pillSelectQuality} (${streams.length})`;
    dropdownEl.appendChild(header);

    for (const item of streams) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "min-stream-item";

      const tag = document.createElement("span");
      tag.className = `min-stream-tag ${item.isMediaStream ? "media" : ""}`;
      tag.textContent = item.badge;

      const info = document.createElement("div");
      info.className = "min-stream-info";

      const name = document.createElement("div");
      name.className = "min-stream-name";
      name.textContent = item.fileName || item.url;

      const meta = document.createElement("div");
      meta.className = "min-stream-meta";
      const sizeText = item.sizeBytes ? ` · ${formatBytes(item.sizeBytes)}` : "";
      meta.textContent = `${item.qualityLabel}${sizeText}`;

      info.appendChild(name);
      info.appendChild(meta);

      btn.appendChild(tag);
      btn.appendChild(info);

      btn.addEventListener("click", (e) => {
        e.preventDefault();
        e.stopPropagation();
        void triggerStreamDownload(item);
      });

      dropdownEl.appendChild(btn);
    }

    if (host) {
      const footer = document.createElement("div");
      footer.className = "min-mute-footer";
      const muteAction = document.createElement("button");
      muteAction.type = "button";
      muteAction.className = "min-mute-action";
      const NS = "http://www.w3.org/2000/svg";
      const eyeSvg = document.createElementNS(NS, "svg");
      eyeSvg.setAttribute("viewBox", "0 0 24 24");
      eyeSvg.setAttribute("width", "12.5");
      eyeSvg.setAttribute("height", "12.5");
      eyeSvg.setAttribute("fill", "none");
      eyeSvg.setAttribute("stroke", "currentColor");
      eyeSvg.setAttribute("stroke-width", "2");
      eyeSvg.setAttribute("stroke-linecap", "round");
      eyeSvg.setAttribute("stroke-linejoin", "round");
      for (const d of [
        "M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.747 10.747 0 0 1-1.444 2.49",
        "M14.084 14.158a3 3 0 0 1-4.242-4.242",
        "M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143",
        "m2 2 20 20",
      ]) {
        const p = document.createElementNS(NS, "path");
        p.setAttribute("d", d);
        eyeSvg.appendChild(p);
      }
      const muteLbl = document.createElement("span");
      muteLbl.textContent = `${strings.pillMuteDomain} ${host}`;
      muteAction.appendChild(eyeSvg);
      muteAction.appendChild(muteLbl);
      muteAction.addEventListener("click", (e) => {
        e.preventDefault();
        e.stopPropagation();
        void muteCurrentDomainFromPill();
      });
      footer.appendChild(muteAction);
      dropdownEl.appendChild(footer);
    }
  }

  function hidePillHard(): void {
    if (!pillContainerEl) return;
    pillContainerEl.classList.remove("visible");
    pillContainerEl.classList.add("hidden-hard");
    dropdownEl?.classList.remove("open");
  }

  function schedulePillAutoFade(delayMs = 2600): void {
    if (hideTimer !== null) {
      window.clearTimeout(hideTimer);
    }
    hideTimer = window.setTimeout(() => {
      if (!pointerInsidePill && !dropdownOpen) {
        pillContainerEl?.classList.remove("visible");
      }
    }, delayMs);
  }

  function refreshPillContentAndPosition(revealBriefly = false): void {
    if (!showVideoPillSetting || domainMuted || dismissedForCurrentUrl) {
      hidePillHard();
      return;
    }

    const video = pickBestVideoElement();
    const streams = getEffectiveVideoStreams();
    if (!video || streams.length === 0) {
      hidePillHard();
      return;
    }

    ensureShadowUi();
    if (
      !pillContainerEl ||
      !primaryBtnLabelEl ||
      !primaryBadgeEl ||
      !qualityToggleBtnEl ||
      !qualityCountEl ||
      !muteBtnEl ||
      !closeBtnEl
    ) {
      return;
    }

    const strings = t(currentLang);
    const primary = streams[0]!;
    const host = normalizeHostname(location.href);

    primaryBtnLabelEl.textContent = strings.pillDownloadVideo;
    primaryBadgeEl.textContent =
      primary.qualityLabel && primary.qualityLabel !== "Direct" && primary.qualityLabel !== "Adaptive"
        ? `${primary.badge} · ${primary.qualityLabel.split(" ")[0]}`
        : primary.badge;

    qualityCountEl.textContent = String(streams.length);
    qualityToggleBtnEl.title = strings.pillSelectQuality;
    muteBtnEl.title = host ? `${strings.pillMuteDomain} ${host}` : strings.pillHideNow;
    closeBtnEl.title = strings.pillHideNow;

    if (dropdownOpen) {
      renderDropdownItems();
    }

    // Position anchored to top-right corner of the active <video> element
    const rect = video.getBoundingClientRect();
    pillContainerEl.classList.remove("hidden-hard");

    const pillWidth = pillContainerEl.offsetWidth || 290;
    const desiredTop = Math.max(10, Math.min(window.innerHeight - 52, rect.top + 10));
    const desiredLeft = Math.max(
      10,
      Math.min(window.innerWidth - pillWidth - 10, rect.right - pillWidth - 10)
    );

    pillContainerEl.style.top = `${Math.round(desiredTop)}px`;
    pillContainerEl.style.left = `${Math.round(desiredLeft)}px`;

    if (revealBriefly || Date.now() < pillRevealUntil || pointerInsidePill || dropdownOpen) {
      pillContainerEl.classList.add("visible");
      if (revealBriefly) {
        pillRevealUntil = Date.now() + 3400;
        schedulePillAutoFade(3500);
      }
    }
  }

  function schedulePositionSync(reveal = false): void {
    if (reveal) {
      pendingReveal = true;
      pillRevealUntil = Date.now() + 3000;
    }
    if (positionRafId !== null) return;
    positionRafId = window.requestAnimationFrame(() => {
      positionRafId = null;
      const shouldReveal = pendingReveal;
      pendingReveal = false;
      refreshPillContentAndPosition(shouldReveal);
    });
  }

  // Show pill smoothly when cursor moves over a qualifying <video> element
  let lastPointerCheckTs = 0;
  window.addEventListener(
    "mousemove",
    (e: MouseEvent) => {
      const now = Date.now();
      if (now - lastPointerCheckTs < 90) return;
      lastPointerCheckTs = now;

      if (domainMuted || !showVideoPillSetting || dismissedForCurrentUrl) return;

      const videos = getAllVideosFast(false);
      if (videos.length === 0) return;

      for (let i = 0; i < videos.length; i++) {
        const v = videos[i]!;
        if (!isQualifyingVideo(v)) continue;
        const r = v.getBoundingClientRect();
        if (
          e.clientX >= r.left &&
          e.clientX <= r.right &&
          e.clientY >= r.top &&
          e.clientY <= r.bottom
        ) {
          activeVideoEl = v;
          refreshPillContentAndPosition(false);
          if (pillContainerEl && !pillContainerEl.classList.contains("hidden-hard")) {
            pillContainerEl.classList.add("visible");
            schedulePillAutoFade(2400);
          }
          return;
        }
      }
    },
    { passive: true }
  );

  // Close dropdown when clicking outside the pill
  window.addEventListener(
    "mousedown",
    (e: MouseEvent) => {
      if (!dropdownOpen) return;
      if (shadowHost && e.composedPath().includes(shadowHost)) return;
      dropdownOpen = false;
      dropdownEl?.classList.remove("open");
    },
    { capture: true, passive: true }
  );

  document.addEventListener(
    "play",
    (e) => {
      if (e.target instanceof HTMLVideoElement && isQualifyingVideo(e.target)) {
        activeVideoEl = e.target;
        schedulePositionSync(true);
      }
    },
    { capture: true, passive: true }
  );

  document.addEventListener(
    "loadedmetadata",
    (e) => {
      if (e.target instanceof HTMLVideoElement && isQualifyingVideo(e.target)) {
        activeVideoEl = e.target;
        schedulePositionSync(true);
      }
    },
    { capture: true, passive: true }
  );

  window.addEventListener("scroll", () => schedulePositionSync(false), {
    capture: true,
    passive: true,
  });
  window.addEventListener("resize", () => schedulePositionSync(false), {
    passive: true,
  });
  document.addEventListener("fullscreenchange", () => {
    ensureShadowUi();
    schedulePositionSync(true);
  });

  // Watch DOM mutations & SPA URL transitions (YouTube, TikTok, Vimeo...)
  const observer = new MutationObserver(() => {
    if (location.href !== lastObservedPageUrl) {
      lastObservedPageUrl = location.href;
      dismissedForCurrentUrl = false;
      dropdownOpen = false;
      void syncInitialState();
      return;
    }
    if (domainMuted || !showVideoPillSetting || dismissedForCurrentUrl) {
      return;
    }
    const now = Date.now();
    if (now - lastMutationSyncAt < 200) {
      return;
    }
    lastMutationSyncAt = now;
    if (getAllVideosFast(true).length > 0) {
      schedulePositionSync(false);
    }
  });

  observer.observe(document.documentElement, {
    childList: true,
    subtree: true,
  });

  window.addEventListener("yt-navigate-finish", () => {
    lastObservedPageUrl = location.href;
    dismissedForCurrentUrl = false;
    void syncInitialState();
  });

  // -------------------------------------------------------------------------
  // 4. Page Link Scanner (`SCAN_PAGE_LINKS` for Batch Download)
  // -------------------------------------------------------------------------

  function scanAllLinksOnPage(): ScannedPageLink[] {
    const seen = new Set<string>();
    const results: ScannedPageLink[] = [];

    const addCandidate = (
      rawHref: string | null | undefined,
      suggestedName?: string | null,
      forceDownload = false
    ) => {
      if (!rawHref) return;
      const trimmed = rawHref.trim();
      if (
        !trimmed ||
        trimmed.startsWith("#") ||
        trimmed.startsWith("javascript:") ||
        trimmed.startsWith("mailto:") ||
        trimmed.startsWith("tel:") ||
        trimmed.startsWith("blob:") ||
        trimmed.startsWith("data:")
      ) {
        return;
      }

      let resolved: string;
      try {
        resolved = new URL(trimmed, document.baseURI).href;
      } catch {
        return;
      }
      if (!resolved.startsWith("http://") && !resolved.startsWith("https://")) {
        return;
      }
      const dedupKey = resolved.split("#")[0] ?? resolved;
      if (seen.has(dedupKey)) return;
      seen.add(dedupKey);

      const ext = getFileExtension(suggestedName || resolved);
      const isMedia = ext === "m3u8" || ext === "mpd" || isStreamingVideoPageUrl(resolved);
      const isLikely =
        forceDownload ||
        isDownloadableExtension(ext, customAllowExtensions, customDenyExtensions);
      const cleanName =
        (suggestedName && suggestedName.trim()) || extractFileNameFromUrl(resolved) || null;

      results.push({
        url: resolved,
        fileName: cleanName,
        mimeType: null,
        isMediaStream: isMedia,
        isLikelyDownload: isLikely,
      });
    };

    document.querySelectorAll<HTMLAnchorElement>("a[href]").forEach((a) => {
      const dlAttr = a.getAttribute("download");
      addCandidate(a.getAttribute("href"), dlAttr || null, dlAttr !== null);
    });

    document
      .querySelectorAll<HTMLMediaElement>("video[src], audio[src]")
      .forEach((media) => {
        addCandidate(media.currentSrc || media.src, null, true);
      });

    document
      .querySelectorAll<HTMLSourceElement>("video source[src], audio source[src]")
      .forEach((source) => {
        addCandidate(source.getAttribute("src"), null, true);
      });

    return results;
  }

  // -------------------------------------------------------------------------
  // 5. Runtime Message Listener & Initial State Sync
  // -------------------------------------------------------------------------

  chrome.runtime.onMessage.addListener(
    (message: ExtensionRuntimeMessage, _sender, sendResponse) => {
      if (!message || typeof message !== "object" || !("type" in message)) {
        return false;
      }

      if (message.type === "STREAMS_UPDATED") {
        sniffedStreams = Array.isArray(message.streams) ? message.streams : [];
        schedulePositionSync(true);
        sendResponse({ ok: true });
        return false;
      }

      if (message.type === "SHOW_TOAST") {
        // Render toast in the active fullscreen subframe OR in top-level frame (never both)
        const inFullscreenSubframe =
          window !== window.top && Boolean(document.fullscreenElement);
        const inTopWithoutFsIframe =
          window === window.top &&
          !(document.fullscreenElement instanceof HTMLIFrameElement);
        if (inFullscreenSubframe || inTopWithoutFsIframe) {
          showShadowToast(message.message, message.variant);
        }
        sendResponse({ ok: true });
        return false;
      }

      if (message.type === "SCAN_PAGE_LINKS") {
        const links = scanAllLinksOnPage();
        sendResponse({
          links,
          pageUrl: location.href,
          pageTitle: document.title,
        });
        return false;
      }

      return false;
    }
  );

  async function syncInitialState(): Promise<void> {
    const settings = await getSettings();
    currentLang = settings.language;
    showVideoPillSetting = settings.showVideoPill;
    customAllowExtensions = settings.customAllowExtensions;
    customDenyExtensions = settings.customDenyExtensions;
    domainMuted = isDomainMuted(location.href, settings.mutedDomains);

    const tabData = await safeSendMessage<{
      streams: SniffedStream[];
      isDomainMuted: boolean;
      showVideoPill: boolean;
      language: ExtensionLanguage;
    }>({
      type: "GET_TAB_STREAMS",
      pageUrl: location.href,
      pageTitle: document.title,
    });

    if (tabData) {
      sniffedStreams = Array.isArray(tabData.streams) ? tabData.streams : [];
      domainMuted = Boolean(tabData.isDomainMuted);
      showVideoPillSetting = tabData.showVideoPill !== false;
      currentLang = tabData.language ?? settings.language;
    }

    schedulePositionSync(true);
  }

  onSettingsChanged((next) => {
    currentLang = next.language;
    showVideoPillSetting = next.showVideoPill;
    customAllowExtensions = next.customAllowExtensions;
    customDenyExtensions = next.customDenyExtensions;
    domainMuted = isDomainMuted(location.href, next.mutedDomains);
    schedulePositionSync(false);
  });

  void syncInitialState();
}
