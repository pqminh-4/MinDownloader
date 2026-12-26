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
  ExtensionTheme,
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
  let currentTheme: ExtensionTheme = "dark";
  let showVideoPillSetting = true;
  let domainMuted = false;
  let dismissedForCurrentUrl = false;
  let lastObservedPageUrl = location.href;

  let sniffedStreams: SniffedStream[] = [];
  let activeVideoEl: HTMLVideoElement | null = null;
  let dropdownOpen = false;
  let pointerInsidePill = false;
  let pillRevealUntil = 0;
  let hideTimer: number | null = null;
  let lastAltSentAt = 0;
  let positionRafId: number | null = null;
  let pendingReveal = false;
  let lastMutationSyncAt = 0;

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

  // -------------------------------------------------------------------------
  // 1. Alt-Key Bypass Tracking (< 3s window in Background)
  // -------------------------------------------------------------------------

  function notifyAltBypass(forceImmediate = false): void {
    const now = Date.now();
    if (!forceImmediate && now - lastAltSentAt < 350) return;
    lastAltSentAt = now;
    void safeSendMessage({ type: "ALT_KEY_BYPASS", timestamp: now });
  }

  window.addEventListener(
    "keydown",
    (e: KeyboardEvent) => {
      // Only treat Alt+Enter (keyboard link activation) as bypass, never bare Alt+Tab
      if (e.altKey && e.key === "Enter") {
        notifyAltBypass(true);
      }
    },
    { capture: true, passive: true }
  );

  window.addEventListener(
    "mousedown",
    (e: MouseEvent) => {
      if (e.altKey) {
        notifyAltBypass(true);
      }
    },
    { capture: true, passive: true }
  );

  window.addEventListener(
    "click",
    (e: MouseEvent) => {
      if (e.altKey) {
        notifyAltBypass(true);
      }
    },
    { capture: true, passive: true }
  );

  // -------------------------------------------------------------------------
  // 2. Shadow DOM Floating Video Pill & Toast UI
  // -------------------------------------------------------------------------

  function createBrandLogoImg(): HTMLImageElement {
    const img = document.createElement("img");
    img.alt = "Min Downloader";
    img.width = 16;
    img.height = 16;
    img.draggable = false;
    img.style.cssText =
      "width:16px;height:16px;border-radius:4px;object-fit:contain;display:block;pointer-events:none;";
    try {
      if (chrome.runtime?.getURL) {
        img.src = chrome.runtime.getURL("icons/icon48.png");
      }
    } catch {
      // Ignore if extension context was invalidated
    }
    return img;
  }

  function applyShadowTheme(theme: ExtensionTheme): void {
    currentTheme = theme === "light" ? "light" : "dark";
    if (shadowHost) {
      shadowHost.setAttribute("data-theme", currentTheme);
    }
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
    host.setAttribute("data-theme", currentTheme);
    host.style.cssText =
      "all: initial !important; position: fixed !important; inset: 0 !important; width: 0 !important; height: 0 !important; overflow: visible !important; pointer-events: none !important; z-index: 2147483646 !important;";

    const root = host.attachShadow({ mode: "open" });

    const styleEl = document.createElement("style");
    styleEl.textContent = `
      :host {
        all: initial;
        --min-bar-bg: rgba(17, 21, 28, 0.92);
        --min-panel-bg: rgba(22, 27, 36, 0.96);
        --min-border: rgba(235, 242, 255, 0.14);
        --min-border-soft: rgba(235, 242, 255, 0.09);
        --min-specular: rgba(255, 255, 255, 0.10);
        --min-fg: #F2F5FA;
        --min-fg-secondary: #A8B4C8;
        --min-fg-muted: #8694AC;
        --min-hover-bg: rgba(255, 255, 255, 0.08);
        --min-item-hover-bg: rgba(37, 116, 219, 0.16);
        --min-item-hover-border: rgba(99, 164, 255, 0.36);
        --min-shadow: 0 12px 30px rgba(0, 0, 0, 0.48);
        --min-dropdown-shadow: 0 18px 42px rgba(0, 0, 0, 0.60);
        --min-tag-bg: rgba(37, 116, 219, 0.18);
        --min-tag-fg: #63A4FF;
        --min-tag-border: rgba(99, 164, 255, 0.34);
        --min-media-bg: rgba(93, 111, 212, 0.20);
        --min-media-fg: #A3AEF5;
        --min-media-border: rgba(128, 143, 234, 0.38);
        --min-danger-bg: rgba(236, 97, 114, 0.18);
        --min-danger-fg: #F79AA6;
        --min-toast-success: #22B885;
        --min-toast-error: #EC6172;
        --min-toast-info: #47B5E6;
      }
      :host([data-theme="light"]) {
        --min-bar-bg: rgba(255, 255, 255, 0.94);
        --min-panel-bg: rgba(255, 255, 255, 0.97);
        --min-border: rgba(15, 23, 42, 0.14);
        --min-border-soft: rgba(15, 23, 42, 0.09);
        --min-specular: rgba(255, 255, 255, 0.96);
        --min-fg: #111827;
        --min-fg-secondary: #3F4D63;
        --min-fg-muted: #556175;
        --min-hover-bg: rgba(15, 23, 42, 0.06);
        --min-item-hover-bg: rgba(29, 97, 191, 0.09);
        --min-item-hover-border: rgba(29, 97, 191, 0.28);
        --min-shadow: 0 10px 26px rgba(15, 23, 42, 0.16);
        --min-dropdown-shadow: 0 16px 38px rgba(15, 23, 42, 0.18);
        --min-tag-bg: rgba(29, 97, 191, 0.10);
        --min-tag-fg: #0E629C;
        --min-tag-border: rgba(29, 97, 191, 0.28);
        --min-media-bg: rgba(75, 92, 192, 0.11);
        --min-media-fg: #4B5CC0;
        --min-media-border: rgba(75, 92, 192, 0.30);
        --min-danger-bg: rgba(196, 46, 66, 0.11);
        --min-danger-fg: #C42E42;
        --min-toast-success: #0F7D57;
        --min-toast-error: #C42E42;
        --min-toast-info: #0E629C;
      }
      * {
        box-sizing: border-box;
        font-family: 'Inter', 'Be Vietnam Pro', 'Segoe UI', system-ui, -apple-system, BlinkMacSystemFont, sans-serif;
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
        display: inline-flex;
        align-items: center;
        background: var(--min-bar-bg);
        backdrop-filter: blur(16px) saturate(150%);
        -webkit-backdrop-filter: blur(16px) saturate(150%);
        border: 1px solid var(--min-border);
        border-radius: 11px;
        padding: 3px;
        box-shadow:
          var(--min-shadow),
          inset 0 1px 0 var(--min-specular);
        color: var(--min-fg);
      }
      .min-btn-main {
        appearance: none;
        border: 1px solid rgba(147, 197, 253, 0.30);
        background: linear-gradient(180deg, #2574DB 0%, #1D61BF 100%);
        color: #FFFFFF;
        font-size: 12px;
        font-weight: 600;
        line-height: 1;
        padding: 6.5px 11px;
        border-radius: 8px;
        cursor: pointer;
        display: inline-flex;
        align-items: center;
        gap: 6px;
        white-space: nowrap;
        box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.22);
        transition: filter 130ms ease, transform 110ms ease;
      }
      .min-btn-main:hover {
        filter: brightness(1.07);
      }
      .min-btn-main:active {
        transform: scale(0.975);
      }
      .min-badge {
        font-family: 'JetBrains Mono', 'Cascadia Mono', Consolas, monospace;
        font-variant-numeric: tabular-nums;
        font-size: 10px;
        font-weight: 700;
        letter-spacing: 0.02em;
        padding: 2px 5.5px;
        border-radius: 5px;
        background: rgba(15, 23, 42, 0.30);
        color: #F2F5FA;
        border: 1px solid rgba(255, 255, 255, 0.22);
      }
      .min-icon-btn {
        appearance: none;
        border: none;
        background: transparent;
        color: var(--min-fg-secondary);
        font-size: 11px;
        font-weight: 600;
        height: 27px;
        padding: 0 7.5px;
        margin-left: 2px;
        border-radius: 7px;
        cursor: pointer;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        gap: 3px;
        transition: color 130ms ease;
      }
      .min-icon-btn:hover {
        background: var(--min-hover-bg);
        color: var(--min-fg);
      }
      .min-icon-btn.danger:hover {
        background: var(--min-danger-bg);
        color: var(--min-danger-fg);
      }
      .min-count-chip {
        font-family: 'JetBrains Mono', 'Cascadia Mono', Consolas, monospace;
        font-variant-numeric: tabular-nums;
        font-size: 10px;
        color: var(--min-media-fg);
        background: var(--min-media-bg);
        border: 1px solid var(--min-media-border);
        border-radius: 4px;
        padding: 1px 5px;
      }
      .min-dropdown {
        width: 308px;
        max-height: 264px;
        overflow-y: auto;
        background: var(--min-panel-bg);
        backdrop-filter: blur(18px) saturate(155%);
        -webkit-backdrop-filter: blur(18px) saturate(155%);
        border: 1px solid var(--min-border);
        border-radius: 12px;
        box-shadow:
          var(--min-dropdown-shadow),
          inset 0 1px 0 var(--min-specular);
        padding: 6px;
        display: none;
        flex-direction: column;
        gap: 3px;
      }
      .min-dropdown.open {
        display: flex;
      }
      .min-dropdown-header {
        font-size: 10.5px;
        font-weight: 600;
        color: var(--min-fg-secondary);
        padding: 4px 8px 6px;
        border-bottom: 1px solid var(--min-border-soft);
        margin-bottom: 2px;
        display: flex;
        align-items: center;
        justify-content: space-between;
      }
      .min-stream-item {
        appearance: none;
        border: 1px solid transparent;
        background: transparent;
        color: var(--min-fg);
        width: 100%;
        text-align: left;
        padding: 6.5px 8px;
        border-radius: 8px;
        cursor: pointer;
        display: flex;
        align-items: center;
        gap: 8px;
        transition: border-color 130ms ease;
      }
      .min-stream-item:hover {
        background: var(--min-item-hover-bg);
        border-color: var(--min-item-hover-border);
      }
      .min-stream-tag {
        font-family: 'JetBrains Mono', 'Cascadia Mono', Consolas, monospace;
        font-size: 9.5px;
        font-weight: 700;
        padding: 2px 5.5px;
        border-radius: 5px;
        flex-shrink: 0;
        background: var(--min-tag-bg);
        color: var(--min-tag-fg);
        border: 1px solid var(--min-tag-border);
      }
      .min-stream-tag.media {
        background: var(--min-media-bg);
        color: var(--min-media-fg);
        border-color: var(--min-media-border);
      }
      .min-stream-info {
        flex: 1;
        min-width: 0;
        display: flex;
        flex-direction: column;
        gap: 2px;
      }
      .min-stream-name {
        font-size: 11.5px;
        font-weight: 500;
        color: var(--min-fg);
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
      }
      .min-stream-meta {
        font-family: 'JetBrains Mono', 'Cascadia Mono', Consolas, monospace;
        font-variant-numeric: tabular-nums;
        font-size: 10px;
        color: var(--min-fg-muted);
      }
      .min-mute-footer {
        border-top: 1px solid var(--min-border-soft);
        margin-top: 2px;
        padding-top: 4px;
        display: flex;
        justify-content: space-between;
        gap: 4px;
      }
      .min-mute-action {
        appearance: none;
        border: none;
        background: transparent;
        color: var(--min-fg-secondary);
        font-size: 11px;
        padding: 5px 8px;
        border-radius: 6px;
        cursor: pointer;
        width: 100%;
        text-align: left;
      }
      .min-mute-action:hover {
        background: var(--min-danger-bg);
        color: var(--min-danger-fg);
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
        background: var(--min-panel-bg);
        backdrop-filter: blur(18px) saturate(155%);
        -webkit-backdrop-filter: blur(18px) saturate(155%);
        color: var(--min-fg);
        border: 1px solid var(--min-border);
        border-left: 3px solid var(--min-toast-success);
        border-radius: 10px;
        padding: 9px 14px;
        font-size: 12px;
        font-weight: 500;
        box-shadow: var(--min-shadow), inset 0 1px 0 var(--min-specular);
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
        border-left-color: var(--min-toast-error);
      }
      .min-toast.info {
        border-left-color: var(--min-toast-info);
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
    brandMarkWrap.appendChild(createBrandLogoImg());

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

    qualityToggleBtnEl = document.createElement("button");
    qualityToggleBtnEl.type = "button";
    qualityToggleBtnEl.className = "min-icon-btn";
    qualityToggleBtnEl.title = t(currentLang).pillSelectQuality;

    qualityCountEl = document.createElement("span");
    qualityCountEl.className = "min-count-chip";
    qualityCountEl.textContent = "1";

    const chevronSpan = document.createElement("span");
    chevronSpan.textContent = "▾";
    qualityToggleBtnEl.appendChild(qualityCountEl);
    qualityToggleBtnEl.appendChild(chevronSpan);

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
    muteBtnEl.textContent = "🔕";
    muteBtnEl.addEventListener("click", (e) => {
      e.preventDefault();
      e.stopPropagation();
      void muteCurrentDomainFromPill();
    });

    closeBtnEl = document.createElement("button");
    closeBtnEl.type = "button";
    closeBtnEl.className = "min-icon-btn danger";
    closeBtnEl.textContent = "×";
    closeBtnEl.style.fontSize = "14px";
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
        fileName: extractFileNameFromUrl(url) || fallbackName,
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

  function queryAllVideosDeep(root: ParentNode = document, out: HTMLVideoElement[] = [], depth = 0): HTMLVideoElement[] {
    if (depth > 4) return out;
    root.querySelectorAll("video").forEach((v) => out.push(v as HTMLVideoElement));
    const els = root.querySelectorAll("*");
    for (let i = 0; i < els.length && i < 600; i++) {
      const sr = (els[i] as HTMLElement).shadowRoot;
      if (sr && els[i] !== shadowHost) {
        queryAllVideosDeep(sr, out, depth + 1);
      }
    }
    return out;
  }

  function pickBestVideoElement(): HTMLVideoElement | null {
    if (activeVideoEl && isQualifyingVideo(activeVideoEl)) {
      return activeVideoEl;
    }
    const videos = queryAllVideosDeep(document);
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
      muteAction.textContent = `🔕 ${strings.pillMuteDomain} ${host}`;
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

      const videos = queryAllVideosDeep(document);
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
          pillContainerEl?.classList.add("visible");
          schedulePillAutoFade(2400);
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
    if (document.querySelector("video")) {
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
      const isLikely = forceDownload || isDownloadableExtension(ext);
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
    applyShadowTheme(settings.theme);
    showVideoPillSetting = settings.showVideoPill;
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
    applyShadowTheme(next.theme);
    showVideoPillSetting = next.showVideoPill;
    domainMuted = isDomainMuted(location.href, next.mutedDomains);
    schedulePositionSync(false);
  });

  void syncInitialState();
}
