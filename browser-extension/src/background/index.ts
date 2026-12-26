import {
  collectCookieHeader,
  pingBridge,
  requestNativePairing,
  sendBatchToBridge,
  sendInterceptToBridge,
} from "../shared/bridge";
import { t } from "../shared/i18n";
import {
  buildStreamingPageCandidate,
  extractBaseFileName,
  extractFileNameFromUrl,
  getAltBypassTimestamp,
  getFileExtension,
  getSettings,
  incrementInterceptedCount,
  isDomainMuted,
  isDownloadableExtension,
  isStreamingVideoPageUrl,
  normalizeHostname,
  onSettingsChanged,
  setAltBypassTimestamp,
  updateSettings,
} from "../shared/storage";
import type {
  ExtensionInterceptPayload,
  ExtensionRuntimeMessage,
  ExtensionSettings,
  ScannedPageLink,
  SniffedStream,
  StreamKind,
} from "../shared/types";

const MENU_DOWNLOAD_SINGLE = "min-dl-download-single";
const MENU_DOWNLOAD_BATCH = "min-dl-download-batch";
const MIN_DIRECT_MEDIA_BYTES = 512 * 1024; // 512 KB
const MAX_STREAMS_PER_TAB = 15;
const ALT_BYPASS_WINDOW_MS = 3000;
const SESSION_STREAMS_PREFIX = "min_dl_tab_state_";

interface PersistedTabState {
  url: string;
  streams: SniffedStream[];
}

let cachedSettings: ExtensionSettings | null = null;
let inMemoryAltBypassTs = 0;
let lastNativePairAttemptMs = 0;
const NATIVE_PAIR_COOLDOWN_MS = 10_000;

async function tryNativeAutoPair(force = false): Promise<ExtensionSettings | null> {
  const now = Date.now();
  if (!force && now - lastNativePairAttemptMs < NATIVE_PAIR_COOLDOWN_MS) {
    return null;
  }
  lastNativePairAttemptMs = now;
  const native = await requestNativePairing();
  if (!native || !native.ok || !native.token) {
    return null;
  }
  const current = await ensureSettings();
  const nextPort =
    typeof native.port === "number" && native.port >= 1024 && native.port <= 65535
      ? Math.floor(native.port)
      : current.port;
  const patch: Partial<ExtensionSettings> = {
    port: nextPort,
    token: native.token.trim(),
  };
  if (
    current.syncMinSizeFromDesktop !== false &&
    typeof native.autoCaptureMinSizeBytes === "number" &&
    native.autoCaptureMinSizeBytes >= 0
  ) {
    patch.minSizeBytes = native.autoCaptureMinSizeBytes;
  }
  const updated = await updateSettings(patch);
  cachedSettings = updated;
  return updated;
}

const handledDownloadIds = new Set<number>();
const createdDownloadMeta = new Map<
  number,
  {
    referrer: string;
    url: string;
    createdAt: number;
    incognito: boolean;
    altBypassed: boolean;
  }
>();
const tabStateMap = new Map<number, PersistedTabState>();
const tabOpQueues = new Map<number, Promise<void>>();

function enqueueTabOp(tabId: number, fn: () => Promise<void>): Promise<void> {
  const prev = tabOpQueues.get(tabId) ?? Promise.resolve();
  const next = prev.catch(() => {}).then(fn);
  tabOpQueues.set(tabId, next);
  void next.finally(() => {
    if (tabOpQueues.get(tabId) === next) {
      tabOpQueues.delete(tabId);
    }
  });
  return next;
}

async function resolveCookieStoreId(
  incognito?: boolean,
  tabId?: number
): Promise<string | undefined> {
  if (!chrome.cookies?.getAllCookieStores) return undefined;
  try {
    const stores = await chrome.cookies.getAllCookieStores();
    if (typeof tabId === "number" && tabId >= 0) {
      const byTab = stores.find((s) => s.tabIds.includes(tabId));
      if (byTab) return byTab.id;
    }
    if (typeof incognito === "boolean") {
      // Standard Chromium storeId convention ("0" default, "1" incognito) when tab lookup unavailable
      const candidate = stores.find((s) => (incognito ? s.id !== "0" : s.id === "0"));
      if (candidate) return candidate.id;
    }
  } catch {
    // Ignore
  }
  return undefined;
}

function trackHandledDownloadId(id: number): void {
  handledDownloadIds.add(id);
  if (handledDownloadIds.size > 500) {
    const oldest = handledDownloadIds.values().next().value;
    if (oldest !== undefined) {
      handledDownloadIds.delete(oldest);
    }
  }
}

async function ensureSettings(): Promise<ExtensionSettings> {
  if (!cachedSettings) {
    cachedSettings = await getSettings();
  }
  return cachedSettings;
}

// Keep settings & context menus synchronized only when language actually changes
onSettingsChanged((next) => {
  const prevLang = cachedSettings?.language;
  cachedSettings = next;
  if (prevLang !== undefined && prevLang !== next.language) {
    void setupContextMenus(next.language);
  }
});

// ---------------------------------------------------------------------------
// Session Storage Persistence for Per-Tab URL + Sniffed Streams
// ---------------------------------------------------------------------------

async function loadTabState(tabId: number): Promise<PersistedTabState> {
  const mem = tabStateMap.get(tabId);
  if (mem) return mem;
  try {
    if (chrome.storage.session) {
      const key = `${SESSION_STREAMS_PREFIX}${tabId}`;
      const raw = await chrome.storage.session.get(key);
      const saved = raw[key] as Partial<PersistedTabState> | undefined;
      if (saved && typeof saved === "object" && Array.isArray(saved.streams)) {
        const state: PersistedTabState = {
          url: typeof saved.url === "string" ? saved.url : "",
          streams: saved.streams as SniffedStream[],
        };
        tabStateMap.set(tabId, state);
        return state;
      }
    }
  } catch {
    // Ignore session read error
  }
  return { url: "", streams: [] };
}

async function loadTabStreams(tabId: number): Promise<SniffedStream[]> {
  return (await loadTabState(tabId)).streams;
}

async function saveTabState(
  tabId: number,
  url: string,
  streams: SniffedStream[]
): Promise<void> {
  if (!url && streams.length === 0) {
    tabStateMap.delete(tabId);
    try {
      if (chrome.storage.session) {
        await chrome.storage.session.remove(`${SESSION_STREAMS_PREFIX}${tabId}`);
      }
    } catch {
      // Ignore
    }
    return;
  }
  const state: PersistedTabState = { url, streams };
  tabStateMap.set(tabId, state);
  try {
    if (chrome.storage.session) {
      await chrome.storage.session.set({
        [`${SESSION_STREAMS_PREFIX}${tabId}`]: state,
      });
    }
  } catch {
    // Ignore
  }
}

function updateTabBadge(tabId: number, count: number): void {
  if (tabId < 0) return;
  try {
    void chrome.action.setBadgeBackgroundColor({
      color: "#2563EB",
      tabId,
    });
    if (typeof chrome.action.setBadgeTextColor === "function") {
      void chrome.action.setBadgeTextColor({
        color: "#FFFFFF",
        tabId,
      });
    }
    void chrome.action.setBadgeText({
      text: count > 0 ? String(count) : "",
      tabId,
    });
  } catch {
    // Tab may have closed
  }
}

function notifyTabToast(
  tabId: number | undefined,
  message: string,
  variant: "success" | "error" | "info"
): void {
  if (tabId === undefined || tabId < 0) return;
  const payload: ExtensionRuntimeMessage = {
    type: "SHOW_TOAST",
    message,
    variant,
  };
  chrome.tabs.sendMessage(tabId, payload).catch(() => {
    // Content script may not be attached on restricted pages
  });
}

function broadcastStreamsToTab(
  tabId: number,
  streams: SniffedStream[],
  frameId?: number
): void {
  if (tabId < 0) return;
  const payload: ExtensionRuntimeMessage = {
    type: "STREAMS_UPDATED",
    streams,
  };
  if (typeof frameId === "number" && frameId >= 0) {
    chrome.tabs.sendMessage(tabId, payload, { frameId }).catch(() => {
      // Fallback to all frames if specific frame not ready
      chrome.tabs.sendMessage(tabId, payload).catch(() => {});
    });
  } else {
    chrome.tabs.sendMessage(tabId, payload).catch(() => {
      // Ignore if content script not ready yet
    });
  }
}

// ---------------------------------------------------------------------------
// Context Menus Setup & Click Handling
// ---------------------------------------------------------------------------

async function setupContextMenus(forceLang?: "vi" | "en"): Promise<void> {
  const settings = await ensureSettings();
  const strings = t(forceLang ?? settings.language);

  try {
    await new Promise<void>((resolve) => {
      chrome.contextMenus.removeAll(() => {
        void chrome.runtime.lastError;
        resolve();
      });
    });
    chrome.contextMenus.create(
      {
        id: MENU_DOWNLOAD_SINGLE,
        title: strings.ctxDownloadLink,
        contexts: ["link", "video", "audio"],
      },
      () => {
        void chrome.runtime.lastError;
      }
    );
    chrome.contextMenus.create(
      {
        id: MENU_DOWNLOAD_BATCH,
        title: strings.ctxDownloadBatch,
        contexts: ["page"],
      },
      () => {
        void chrome.runtime.lastError;
      }
    );
  } catch {
    // Ignore duplicate menu race on rapid reload
  }
}

chrome.runtime.onInstalled.addListener(() => {
  void ensureSettings().then(async (s) => {
    await setupContextMenus(s.language);
    if (!s.token) {
      await tryNativeAutoPair(true);
    }
  });
});

chrome.runtime.onStartup.addListener(() => {
  void ensureSettings().then(async (s) => {
    await setupContextMenus(s.language);
    if (!s.token) {
      await tryNativeAutoPair(true);
    }
  });
});

function isHttpUrl(url: string | undefined): url is string {
  return Boolean(
    url && (url.startsWith("http://") || url.startsWith("https://"))
  );
}

chrome.contextMenus.onClicked.addListener((info, tab) => {
  if (info.menuItemId === MENU_DOWNLOAD_SINGLE) {
    void (async () => {
      const isMediaCtx =
        info.mediaType === "video" || info.mediaType === "audio";
      let targetUrl = "";
      let fileName: string | null = null;
      let isMedia = isMediaCtx;

      if (isHttpUrl(info.linkUrl)) {
        targetUrl = info.linkUrl;
        isMedia = isMediaCtx || isMediaManifestOrStreamingUrl(targetUrl);
      } else if (isHttpUrl(info.srcUrl)) {
        targetUrl = info.srcUrl;
        isMedia = isMediaCtx || isMediaManifestOrStreamingUrl(targetUrl);
      } else if (isMediaCtx && tab?.id !== undefined) {
        // MSE <video src="blob:..."> — resolve from sniffed tab streams or page URL
        const streams = await loadTabStreams(tab.id);
        const topStream = streams.find((s) => isHttpUrl(s.url));
        if (topStream) {
          targetUrl = topStream.url;
          fileName = topStream.fileName || null;
          isMedia = topStream.isMediaStream;
        } else if (isHttpUrl(info.pageUrl || tab.url)) {
          targetUrl = (info.pageUrl || tab.url)!;
          isMedia = true;
        }
      } else if (isHttpUrl(info.pageUrl)) {
        targetUrl = info.pageUrl;
        isMedia = isMediaManifestOrStreamingUrl(targetUrl);
      }

      if (!targetUrl) return;
      const storeId = await resolveCookieStoreId(tab?.incognito, tab?.id);
      await dispatchManualUrlToDesktop({
        url: targetUrl,
        fileName,
        referer: info.pageUrl || tab?.url || null,
        tabTitle: tab?.title || null,
        isMediaStream: isMedia,
        notifyTabId: tab?.id,
        storeId,
      });
    })();
  } else if (info.menuItemId === MENU_DOWNLOAD_BATCH && tab?.id !== undefined) {
    void scanAndBatchDownloadTab(tab.id, true);
  }
});

// ---------------------------------------------------------------------------
// Smart Download Interception (`onDeterminingFilename` + `onCreated`)
// ---------------------------------------------------------------------------

function isInterceptableHttpUrl(rawUrl: string, bridgePort: number): boolean {
  if (!rawUrl) return false;
  const lower = rawUrl.trim().toLowerCase();
  if (!lower.startsWith("http://") && !lower.startsWith("https://")) {
    // Skips blob:, data:, filesystem:, chrome-extension:, edge:, about:, file:
    return false;
  }
  try {
    const parsed = new URL(rawUrl);
    if (
      (parsed.hostname === "127.0.0.1" || parsed.hostname === "localhost") &&
      Number(parsed.port) === bridgePort
    ) {
      return false;
    }
    return true;
  } catch {
    return false;
  }
}

function isWebDocumentOnlyExtension(ext: string): boolean {
  return (
    ext === "html" ||
    ext === "htm" ||
    ext === "xhtml" ||
    ext === "shtml" ||
    ext === "php" ||
    ext === "asp" ||
    ext === "aspx" ||
    ext === "jsp"
  );
}

async function cancelAndEraseBrowserDownload(downloadId: number): Promise<void> {
  await new Promise<void>((resolve) => {
    try {
      chrome.downloads.cancel(downloadId, () => {
        void chrome.runtime.lastError;
        chrome.downloads.erase({ id: downloadId }, () => {
          void chrome.runtime.lastError;
          resolve();
        });
      });
    } catch {
      resolve();
    }
  });
  // Secondary cleanup pass in case Chromium writes interrupted entry asynchronously
  setTimeout(() => {
    try {
      chrome.downloads.erase({ id: downloadId }, () => {
        void chrome.runtime.lastError;
      });
    } catch {
      // Ignore
    }
  }, 250);
}

async function getActiveTabSnapshot(): Promise<chrome.tabs.Tab | undefined> {
  try {
    const tabs = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
    return tabs[0];
  } catch {
    return undefined;
  }
}

async function evaluateAndInterceptDownload(
  item: chrome.downloads.DownloadItem,
  suggest?: (suggestion?: chrome.downloads.DownloadFilenameSuggestion) => void
): Promise<void> {
  let suggested = false;
  const safeSuggest = () => {
    if (!suggested) {
      suggested = true;
      try {
        suggest?.();
      } catch {
        // Ignore if channel already closed
      }
    }
  };

  // Hard safety ceiling (> ping 320ms + intercept 850ms) so browser download never stalls
  // AND a slow RPC reply can never cause a double-download after safeSuggest fires.
  const safetyTimer = setTimeout(safeSuggest, 1400);

  try {
    if (handledDownloadIds.has(item.id)) {
      safeSuggest();
      return;
    }

    if (item.state && item.state !== "in_progress") {
      trackHandledDownloadId(item.id);
      safeSuggest();
      return;
    }

    const settings = await ensureSettings();
    const targetUrl = (item.finalUrl || item.url || "").trim();

    if (!isInterceptableHttpUrl(targetUrl, settings.port)) {
      trackHandledDownloadId(item.id);
      safeSuggest();
      return;
    }

    if (!settings.enabled) {
      trackHandledDownloadId(item.id);
      safeSuggest();
      return;
    }

    const createdMeta = createdDownloadMeta.get(item.id);

    // Check Alt-key bypass (snapshotted at onCreated OR within < 3 seconds ago)
    const persistedAltTs = await getAltBypassTimestamp();
    const latestAltTs = Math.max(inMemoryAltBypassTs, persistedAltTs);
    if (
      createdMeta?.altBypassed ||
      (latestAltTs > 0 && Date.now() - latestAltTs < ALT_BYPASS_WINDOW_MS)
    ) {
      trackHandledDownloadId(item.id);
      safeSuggest();
      return;
    }

    const activeTab = await getActiveTabSnapshot();

    // Check muted domains across target URL, referrer, and active tab
    if (
      isDomainMuted(targetUrl, settings.mutedDomains) ||
      isDomainMuted(item.url, settings.mutedDomains) ||
      isDomainMuted(item.referrer, settings.mutedDomains) ||
      isDomainMuted(createdMeta?.referrer, settings.mutedDomains) ||
      isDomainMuted(activeTab?.url, settings.mutedDomains)
    ) {
      trackHandledDownloadId(item.id);
      safeSuggest();
      return;
    }

    // Determine filename & extension
    const candidateFileName =
      extractBaseFileName(item.filename) ||
      extractFileNameFromUrl(targetUrl) ||
      extractFileNameFromUrl(item.url);

    const ext =
      getFileExtension(candidateFileName) ||
      getFileExtension(targetUrl) ||
      getFileExtension(item.url);

    // Explicitly denied extension always stays in browser
    if (ext && settings.customDenyExtensions.includes(ext.toLowerCase())) {
      trackHandledDownloadId(item.id);
      safeSuggest();
      return;
    }

    const matchesExt = isDownloadableExtension(
      ext,
      settings.customAllowExtensions,
      settings.customDenyExtensions
    );
    const hasKnownSize =
      typeof item.totalBytes === "number" && item.totalBytes > 0;

    // Fast (< 350ms AbortController) ping to Min Downloader Desktop + auto-sync minSizeBytes
    let activeSettings = settings;
    let ping = await pingBridge(activeSettings.port, activeSettings.token, 320);
    if (ping?.authFailed) {
      const paired = await tryNativeAutoPair(false);
      if (paired) {
        activeSettings = paired;
        ping = await pingBridge(activeSettings.port, activeSettings.token, 320);
      }
    }
    if (!ping || ping.ok !== true || ping.enabled === false) {
      trackHandledDownloadId(item.id);
      safeSuggest();
      return;
    }

    let effectiveMinSizeBytes = activeSettings.minSizeBytes;
    if (
      activeSettings.syncMinSizeFromDesktop !== false &&
      typeof ping.autoCaptureMinSizeBytes === "number" &&
      ping.autoCaptureMinSizeBytes >= 0
    ) {
      effectiveMinSizeBytes = ping.autoCaptureMinSizeBytes;
      if (effectiveMinSizeBytes !== activeSettings.minSizeBytes) {
        void updateSettings({ minSizeBytes: effectiveMinSizeBytes });
      }
    }

    // User-approved AND threshold logic:
    // - When totalBytes is known: MUST satisfy totalBytes >= effectiveMinSizeBytes (never catch 2KB .pdf when limit=10MB).
    // - Skip plain HTML/PHP Save-Page unless large binary meeting threshold.
    // - When totalBytes is unknown (-1/0): catch matching extensions OR any non-web attachment when effectiveMinSizeBytes === 0.
    const meetsKnownSize = hasKnownSize && item.totalBytes >= effectiveMinSizeBytes;
    if (isWebDocumentOnlyExtension(ext) && !meetsKnownSize) {
      trackHandledDownloadId(item.id);
      safeSuggest();
      return;
    }

    const shouldIntercept = hasKnownSize
      ? (matchesExt || !isWebDocumentOnlyExtension(ext)) && meetsKnownSize
      : matchesExt || effectiveMinSizeBytes === 0;

    if (!shouldIntercept) {
      trackHandledDownloadId(item.id);
      safeSuggest();
      return;
    }

    trackHandledDownloadId(item.id);

    // Desktop app is ONLINE: gather origin-scoped cookies (respecting incognito store)
    const storeId = await resolveCookieStoreId(
      item.incognito ?? createdMeta?.incognito
    );
    const cookieHeader = await collectCookieHeader(targetUrl, storeId);

    const payload: ExtensionInterceptPayload = {
      url: targetUrl,
      fileName: candidateFileName || null,
      fileSize: item.totalBytes > 0 ? item.totalBytes : null,
      mimeType: item.mime || null,
      // Only forward real download referrer; never fabricate from an unrelated active tab
      referer: item.referrer || createdMeta?.referrer || null,
      userAgent: self.navigator?.userAgent ?? null,
      cookies: cookieHeader,
      tabTitle: activeTab?.title || null,
      isMediaStream: false,
    };

    const interceptRes = await sendInterceptToBridge(
      activeSettings.port,
      activeSettings.token,
      payload,
      850
    );

    if (!interceptRes.ok) {
      // Token mismatch or timeout — let browser complete safely
      safeSuggest();
      return;
    }

    // Successfully handed off to Min Downloader Desktop!
    // Always cancel & erase browser download even if safetyTimer already released suggest() (prevents double-download)
    await cancelAndEraseBrowserDownload(item.id);
    safeSuggest();

    void incrementInterceptedCount(1);

    if (activeTab?.id !== undefined) {
      notifyTabToast(activeTab.id, t(settings.language).toastSentSingle, "success");
    }
  } catch {
    safeSuggest();
  } finally {
    clearTimeout(safetyTimer);
    createdDownloadMeta.delete(item.id);
  }
}

chrome.downloads.onCreated.addListener((item) => {
  if (item.state !== "in_progress") {
    trackHandledDownloadId(item.id);
    return;
  }
  if (item.startTime) {
    const startedMs = Date.parse(item.startTime);
    if (Number.isFinite(startedMs) && Date.now() - startedMs > 15_000) {
      // Ignore historical downloads replayed on browser session startup
      trackHandledDownloadId(item.id);
      return;
    }
  }

  const altBypassedNow =
    inMemoryAltBypassTs > 0 &&
    Date.now() - inMemoryAltBypassTs < ALT_BYPASS_WINDOW_MS;

  createdDownloadMeta.set(item.id, {
    referrer: item.referrer || "",
    url: item.url || "",
    createdAt: Date.now(),
    incognito: Boolean(item.incognito),
    altBypassed: altBypassedNow,
  });
  if (createdDownloadMeta.size > 300) {
    const firstKey = createdDownloadMeta.keys().next().value;
    if (firstKey !== undefined) createdDownloadMeta.delete(firstKey);
  }

  // Only fall back to onCreated interception if onDeterminingFilename is unavailable
  if (!chrome.downloads.onDeterminingFilename) {
    void evaluateAndInterceptDownload(item);
  }
});

if (chrome.downloads.onDeterminingFilename) {
  chrome.downloads.onDeterminingFilename.addListener((item, suggest) => {
    void evaluateAndInterceptDownload(item, suggest);
    return true;
  });
}

// ---------------------------------------------------------------------------
// HLS / DASH / Playable Media Sniffer (`chrome.webRequest.onHeadersReceived`)
// ---------------------------------------------------------------------------

function getHeaderValue(
  headers: chrome.webRequest.HttpHeader[] | undefined,
  name: string
): string {
  if (!headers) return "";
  const target = name.toLowerCase();
  for (const h of headers) {
    if (h.name.toLowerCase() === target && h.value) {
      return h.value;
    }
  }
  return "";
}

function parseTotalSizeFromHeaders(
  headers: chrome.webRequest.HttpHeader[] | undefined
): number | null {
  if (!headers) return null;
  // Prefer Content-Range total size on 206 Partial Content responses (`bytes 0-1023/48291024`)
  const contentRange = getHeaderValue(headers, "content-range");
  if (contentRange) {
    const match = /\/(\d+)\s*$/.exec(contentRange);
    if (match?.[1]) {
      const total = Number(match[1]);
      if (Number.isFinite(total) && total > 0) return total;
    }
  }
  const contentLength = getHeaderValue(headers, "content-length");
  if (contentLength) {
    const len = Number(contentLength);
    if (Number.isFinite(len) && len > 0) return len;
  }
  return null;
}

function inferQualityLabel(url: string, fallback: string): string {
  const lower = url.toLowerCase();
  if (/(2160p|3840x2160|[_/-]4k[_/.-])/.test(lower)) return "4K · 2160p";
  if (/(1440p|2560x1440|[_/-]2k[_/.-])/.test(lower)) return "2K · 1440p";
  if (/(1080p|1920x1080|fhd)/.test(lower)) return "1080p";
  if (/(720p|1280x720|[_/-]hd[_/.-])/.test(lower)) return "720p";
  if (/(480p|854x480)/.test(lower)) return "480p";
  if (/(360p|640x360)/.test(lower)) return "360p";
  if (/(master|playlist|index|manifest)/.test(lower)) return "Master";
  return fallback;
}

function isNoisyChunkOrSegmentUrl(url: string): boolean {
  const lower = url.toLowerCase();
  // Skip raw YouTube/GoogleVideo byte-slice chunks (handled cleanly via yt-dlp page URL)
  if (lower.includes("googlevideo.com/videoplayback")) return true;
  if (lower.includes("/ptracking") || lower.includes("/api/stats/")) return true;

  const pathOnly = lower.split("?")[0]?.split("#")[0] ?? "";
  // Skip individual HLS/CMAF transport fragments so only clean manifests or full videos are listed
  if (
    pathOnly.endsWith(".ts") ||
    pathOnly.endsWith(".m4s") ||
    pathOnly.endsWith(".cmfv") ||
    pathOnly.endsWith(".cmfa") ||
    pathOnly.endsWith(".key") ||
    pathOnly.endsWith(".jpg") ||
    pathOnly.endsWith(".png") ||
    pathOnly.endsWith(".webp") ||
    pathOnly.endsWith(".gif")
  ) {
    return true;
  }

  // Skip numbered WebVTT subtitle fragments (e.g. seg_001.vtt) while keeping full .srt / .vtt / .ass files
  if (pathOnly.endsWith(".vtt") && /(?:seg|chunk|frag|part)[_-]?\d+\.vtt$/i.test(pathOnly)) {
    return true;
  }

  if (
    /[?&](bytestart|byteend|sq|seg|segment|frag)=/i.test(lower) ||
    /\/(seg|segment|chunk|frag)[_-]?\d+/i.test(pathOnly)
  ) {
    return true;
  }
  return false;
}

function isMediaManifestOrStreamingUrl(url: string): boolean {
  const ext = getFileExtension(url);
  if (ext === "m3u8" || ext === "mpd") return true;
  return isStreamingVideoPageUrl(url);
}

function classifyMediaResponse(
  url: string,
  contentType: string,
  totalBytes: number | null
): {
  streamType: StreamKind;
  badge: string;
  qualityLabel: string;
  isMediaStream: boolean;
  defaultExt: string;
} | null {
  if (isNoisyChunkOrSegmentUrl(url)) return null;

  const ext = getFileExtension(url);
  const mime = contentType.toLowerCase().split(";")[0]?.trim() ?? "";

  // 1. HLS Manifest (.m3u8)
  if (
    ext === "m3u8" ||
    mime === "application/vnd.apple.mpegurl" ||
    mime === "application/x-mpegurl" ||
    mime === "audio/mpegurl" ||
    mime === "audio/x-mpegurl"
  ) {
    return {
      streamType: "hls",
      badge: "HLS",
      qualityLabel: inferQualityLabel(url, "Adaptive"),
      isMediaStream: true,
      defaultExt: "mp4",
    };
  }

  // 2. DASH Manifest (.mpd)
  if (ext === "mpd" || mime === "application/dash+xml") {
    return {
      streamType: "dash",
      badge: "DASH",
      qualityLabel: inferQualityLabel(url, "Adaptive"),
      isMediaStream: true,
      defaultExt: "mp4",
    };
  }

  // 2.5 External Subtitle Files (.srt, .vtt, .ass)
  if (
    ext === "srt" ||
    ext === "vtt" ||
    ext === "ass" ||
    ext === "ssa" ||
    mime === "application/x-subrip" ||
    mime === "text/vtt"
  ) {
    const subExt = ext === "vtt" || mime === "text/vtt" ? "vtt" : ext === "ass" || ext === "ssa" ? ext : "srt";
    return {
      streamType: "subtitle",
      badge: subExt.toUpperCase(),
      qualityLabel: "Subtitle",
      isMediaStream: false,
      defaultExt: subExt,
    };
  }

  // 3. Direct Playable Video / Audio (> 512 KB)
  const isMp4 = ext === "mp4" || ext === "m4v" || ext === "mov" || ext === "flv" || mime === "video/mp4" || mime === "video/quicktime" || mime === "video/x-flv";
  const isWebm = ext === "webm" || mime === "video/webm";
  const isMkv = ext === "mkv" || mime === "video/x-matroska";
  const isAudio =
    ext === "mp3" ||
    ext === "m4a" ||
    ext === "flac" ||
    ext === "ogg" ||
    ext === "opus" ||
    ext === "wav" ||
    ext === "aac" ||
    mime === "audio/mpeg" ||
    mime === "audio/mp4" ||
    mime === "audio/flac" ||
    mime === "audio/ogg" ||
    mime === "audio/aac" ||
    mime === "audio/webm";

  if (!isMp4 && !isWebm && !isMkv && !isAudio) {
    return null;
  }

  if (totalBytes === null || totalBytes < MIN_DIRECT_MEDIA_BYTES) {
    return null;
  }

  if (isMp4) {
    return {
      streamType: "mp4",
      badge: "MP4",
      qualityLabel: inferQualityLabel(url, "Direct"),
      isMediaStream: false,
      defaultExt: "mp4",
    };
  }
  if (isWebm) {
    return {
      streamType: "webm",
      badge: "WEBM",
      qualityLabel: inferQualityLabel(url, "Direct"),
      isMediaStream: false,
      defaultExt: "webm",
    };
  }
  if (isMkv) {
    return {
      streamType: "mkv",
      badge: "MKV",
      qualityLabel: inferQualityLabel(url, "Direct"),
      isMediaStream: false,
      defaultExt: "mkv",
    };
  }
  return {
    streamType: "audio",
    badge: (ext || "AUDIO").toUpperCase(),
    qualityLabel: "Audio",
    isMediaStream: false,
    defaultExt: ext || "mp3",
  };
}

function canonicalStreamKey(url: string): string {
  try {
    const parsed = new URL(url);
    parsed.searchParams.delete("range");
    parsed.searchParams.delete("rn");
    parsed.searchParams.delete("rbuf");
    return parsed.toString();
  } catch {
    return url;
  }
}

function scoreStreamPriority(s: SniffedStream): number {
  let score = 0;
  if (s.streamType === "ytdlp") score += 1000;
  if (s.streamType === "hls" || s.streamType === "dash") {
    score += s.qualityLabel === "Master" ? 800 : 600;
  }
  if (s.qualityLabel.includes("2160p")) score += 400;
  else if (s.qualityLabel.includes("1440p")) score += 300;
  else if (s.qualityLabel.includes("1080p")) score += 250;
  else if (s.qualityLabel.includes("720p")) score += 180;
  if (s.sizeBytes && s.sizeBytes > 0) {
    score += Math.min(200, Math.floor(s.sizeBytes / (5 * 1024 * 1024)));
  }
  return score;
}

async function recordSniffedStream(
  tabId: number,
  candidate: SniffedStream,
  tabUrlOverride?: string,
  frameId?: number
): Promise<void> {
  await enqueueTabOp(tabId, async () => {
    const state = await loadTabState(tabId);
    const current = state.streams;
    const key = canonicalStreamKey(candidate.url);
    const existingIdx = current.findIndex(
      (item) => canonicalStreamKey(item.url) === key
    );

    let updated: SniffedStream[];
    if (existingIdx >= 0) {
      const prev = current[existingIdx]!;
      // Update fileName & tabTitle when a fresh page title arrives (e.g. YouTube SPA navigation)
      const merged: SniffedStream = {
        ...prev,
        fileName:
          candidate.streamType === "ytdlp" && candidate.fileName
            ? candidate.fileName
            : prev.fileName || candidate.fileName,
        sizeBytes: candidate.sizeBytes ?? prev.sizeBytes,
        tabTitle: candidate.tabTitle ?? prev.tabTitle,
        referer: candidate.referer ?? prev.referer,
      };
      updated = [...current];
      updated[existingIdx] = merged;
    } else {
      updated = [candidate, ...current];
    }

    updated.sort((a, b) => {
      const diff = scoreStreamPriority(b) - scoreStreamPriority(a);
      return diff !== 0 ? diff : b.detectedAt - a.detectedAt;
    });

    if (updated.length > MAX_STREAMS_PER_TAB) {
      updated = updated.slice(0, MAX_STREAMS_PER_TAB);
    }

    await saveTabState(tabId, tabUrlOverride ?? state.url, updated);
    updateTabBadge(tabId, updated.length);
    broadcastStreamsToTab(tabId, updated, frameId);
  });
}

chrome.webRequest.onHeadersReceived.addListener(
  (details) => {
    if (details.tabId < 0) return;
    if (details.statusCode < 200 || details.statusCode >= 300) return;
    if (!details.url.startsWith("http://") && !details.url.startsWith("https://")) {
      return;
    }
    if (
      details.url.startsWith("http://127.0.0.1:") ||
      details.url.startsWith("http://localhost:")
    ) {
      return;
    }

    const contentType = getHeaderValue(details.responseHeaders, "content-type");
    const totalBytes = parseTotalSizeFromHeaders(details.responseHeaders);
    const classified = classifyMediaResponse(details.url, contentType, totalBytes);
    if (!classified) return;

    void (async () => {
      const settings = await ensureSettings();
      if (!settings.enabled) return;

      let tab: chrome.tabs.Tab | undefined;
      try {
        tab = await chrome.tabs.get(details.tabId);
      } catch {
        // Tab closed
      }

      if (
        isDomainMuted(tab?.url, settings.mutedDomains) ||
        isDomainMuted(details.initiator, settings.mutedDomains) ||
        isDomainMuted(details.url, settings.mutedDomains)
      ) {
        return;
      }

      const rawUrlName = extractFileNameFromUrl(details.url);
      const cleanTitle = (tab?.title ?? "")
        .replace(/[<>:"/\\|?*\x00-\x1F]/g, " ")
        .replace(/\s+/g, " ")
        .trim();

      let fileName = rawUrlName;
      const lowerName = fileName.toLowerCase();
      if (!fileName || lowerName.endsWith(".m3u8") || lowerName.endsWith(".mpd")) {
        const stem = cleanTitle ? cleanTitle.slice(0, 96) : `video-${Date.now()}`;
        fileName = `${stem}.${classified.defaultExt}`;
      }

      // Prioritize embedded iframe initiator/documentUrl for Referer (critical for 3rd-party video players)
      const docUrl = (details as { documentUrl?: string }).documentUrl;
      const effectiveReferer =
        details.frameId > 0
          ? docUrl || details.initiator || tab?.url || null
          : tab?.url || details.initiator || null;

      const stream: SniffedStream = {
        id: `${classified.streamType}:${canonicalStreamKey(details.url)}`,
        url: details.url,
        tabId: details.tabId,
        streamType: classified.streamType,
        badge: classified.badge,
        qualityLabel: classified.qualityLabel,
        fileName,
        mimeType: contentType.split(";")[0]?.trim() || null,
        sizeBytes: totalBytes,
        referer: effectiveReferer,
        tabTitle: tab?.title || null,
        detectedAt: Date.now(),
        isMediaStream: classified.isMediaStream,
      };

      await recordSniffedStream(
        details.tabId,
        stream,
        tab?.url || undefined,
        details.frameId >= 0 ? details.frameId : undefined
      );
    })();
  },
  {
    urls: ["<all_urls>"],
    types: ["media", "xmlhttprequest", "other", "object", "sub_frame"],
  },
  ["responseHeaders"]
);

function stripUrlHash(raw: string): string {
  const idx = raw.indexOf("#");
  return idx >= 0 ? raw.slice(0, idx) : raw;
}

// Track tab navigation & cleanup (persisted in session storage across MV3 SW restarts)
chrome.tabs.onUpdated.addListener((tabId, changeInfo, tab) => {
  if (changeInfo.url) {
    const nextUrl = changeInfo.url;
    void enqueueTabOp(tabId, async () => {
      const prevState = await loadTabState(tabId);
      const prevNoHash = stripUrlHash(prevState.url);
      const nextNoHash = stripUrlHash(nextUrl);
      if (prevNoHash && prevNoHash !== nextNoHash) {
        const nextStreams: SniffedStream[] = [];
        const pageCandidate = buildStreamingPageCandidate(
          tabId,
          nextUrl,
          tab.title
        );
        if (pageCandidate) {
          nextStreams.push(pageCandidate);
        }
        await saveTabState(tabId, nextUrl, nextStreams);
        updateTabBadge(tabId, nextStreams.length);
        broadcastStreamsToTab(tabId, nextStreams);
      } else {
        await saveTabState(tabId, nextUrl, prevState.streams);
      }
    });
  } else if (changeInfo.status === "loading" && !changeInfo.url && tab.url) {
    // Full page reload (F5) — clear stale sniffed streams from previous load
    const reloadUrl = tab.url;
    void enqueueTabOp(tabId, async () => {
      const nextStreams: SniffedStream[] = [];
      const pageCandidate = buildStreamingPageCandidate(tabId, reloadUrl, tab.title);
      if (pageCandidate) nextStreams.push(pageCandidate);
      await saveTabState(tabId, reloadUrl, nextStreams);
      updateTabBadge(tabId, nextStreams.length);
      broadcastStreamsToTab(tabId, nextStreams);
    });
  } else if ((changeInfo.status === "complete" || changeInfo.title) && tab.url) {
    const pageCandidate = buildStreamingPageCandidate(tabId, tab.url, tab.title);
    if (pageCandidate) {
      void recordSniffedStream(tabId, pageCandidate, tab.url);
    } else if (changeInfo.status === "complete") {
      void enqueueTabOp(tabId, async () => {
        const prevState = await loadTabState(tabId);
        await saveTabState(tabId, tab.url ?? prevState.url, prevState.streams);
        updateTabBadge(tabId, prevState.streams.length);
      });
    }
  }
});

chrome.tabs.onRemoved.addListener((tabId) => {
  void enqueueTabOp(tabId, async () => {
    await saveTabState(tabId, "", []);
  });
});

// ---------------------------------------------------------------------------
// Manual / Stream / Batch Dispatch Helpers
// ---------------------------------------------------------------------------

async function dispatchManualUrlToDesktop(opts: {
  url: string;
  pageUrl?: string | null;
  fileName?: string | null;
  fileSize?: number | null;
  mimeType?: string | null;
  referer?: string | null;
  tabTitle?: string | null;
  isMediaStream?: boolean;
  sniffedSubtitles?: { url: string; label?: string | null; lang?: string | null }[] | null;
  notifyTabId?: number;
  storeId?: string;
}): Promise<{ ok: boolean; error?: string }> {
  let settings = await ensureSettings();
  const strings = t(settings.language);

  let ping = await pingBridge(settings.port, settings.token, 800);
  if (ping?.authFailed) {
    const paired = await tryNativeAutoPair(true);
    if (paired) {
      settings = paired;
      ping = await pingBridge(settings.port, settings.token, 800);
    }
  }
  if (ping?.authFailed) {
    if (opts.notifyTabId !== undefined) {
      notifyTabToast(opts.notifyTabId, strings.toastAuthFailed, "error");
    }
    return { ok: false, error: strings.toastAuthFailed };
  }
  if (!ping || ping.ok !== true) {
    if (opts.notifyTabId !== undefined) {
      notifyTabToast(opts.notifyTabId, strings.toastDesktopOffline, "error");
    }
    return { ok: false, error: strings.toastDesktopOffline };
  }

  // Only send cookies belonging strictly to opts.url's origin
  const cookieHeader = await collectCookieHeader(opts.url, opts.storeId);
  const resolvedMedia =
    typeof opts.isMediaStream === "boolean"
      ? opts.isMediaStream
      : isMediaManifestOrStreamingUrl(opts.url);

  const payload: ExtensionInterceptPayload = {
    url: opts.url,
    pageUrl: opts.pageUrl ?? null,
    fileName: opts.fileName || extractFileNameFromUrl(opts.url) || null,
    fileSize: opts.fileSize ?? null,
    mimeType: opts.mimeType ?? null,
    referer: opts.referer ?? null,
    userAgent: self.navigator?.userAgent ?? null,
    cookies: cookieHeader,
    tabTitle: opts.tabTitle ?? null,
    isMediaStream: resolvedMedia,
    sniffedSubtitles: opts.sniffedSubtitles ?? null,
  };

  const res = await sendInterceptToBridge(settings.port, settings.token, payload, 2500);
  if (!res.ok) {
    const errMsg = res.authFailed
      ? strings.toastAuthFailed
      : res.error || strings.toastDesktopOffline;
    if (opts.notifyTabId !== undefined) {
      notifyTabToast(opts.notifyTabId, errMsg, "error");
    }
    return { ok: false, error: errMsg };
  }

  void incrementInterceptedCount(1);
  if (opts.notifyTabId !== undefined) {
    notifyTabToast(opts.notifyTabId, strings.toastSentSingle, "success");
  }
  return { ok: true };
}

async function submitSelectedBatchLinks(opts: {
  tabId: number;
  incognito?: boolean;
  pageUrl?: string | null;
  pageTitle?: string | null;
  links: ScannedPageLink[];
  showTabToast: boolean;
}): Promise<{ ok: boolean; count: number; error?: string }> {
  let settings = await ensureSettings();
  const strings = t(settings.language);

  let ping = await pingBridge(settings.port, settings.token, 800);
  if (ping?.authFailed) {
    const paired = await tryNativeAutoPair(true);
    if (paired) {
      settings = paired;
      ping = await pingBridge(settings.port, settings.token, 800);
    }
  }
  if (ping?.authFailed) {
    if (opts.showTabToast) notifyTabToast(opts.tabId, strings.toastAuthFailed, "error");
    return { ok: false, count: 0, error: strings.toastAuthFailed };
  }
  if (!ping || ping.ok !== true) {
    if (opts.showTabToast) notifyTabToast(opts.tabId, strings.toastDesktopOffline, "error");
    return { ok: false, count: 0, error: strings.toastDesktopOffline };
  }

  const deduped: ScannedPageLink[] = [];
  const seen = new Set<string>();
  for (const link of opts.links) {
    const key = stripUrlHash(link.url);
    if (seen.has(key)) continue;
    seen.add(key);
    deduped.push(link);
    if (deduped.length >= 200) break;
  }

  if (deduped.length === 0) {
    return { ok: false, count: 0, error: strings.toastNoLinksFound };
  }

  const storeId = await resolveCookieStoreId(opts.incognito, opts.tabId);
  const cookieCache = new Map<string, Promise<string | null>>();
  const getScopedCookies = (linkUrl: string): Promise<string | null> => {
    let cacheKey = linkUrl;
    try {
      const parsed = new URL(linkUrl);
      cacheKey = `${parsed.origin}${parsed.pathname.split("/").slice(0, 2).join("/")}`;
    } catch {
      return Promise.resolve(null);
    }
    const existing = cookieCache.get(cacheKey);
    if (existing) return existing;
    const p = collectCookieHeader(linkUrl, storeId);
    cookieCache.set(cacheKey, p);
    return p;
  };

  // Bounded 8-way parallel cookie lookup
  const ua = self.navigator?.userAgent ?? null;
  const items: ExtensionInterceptPayload[] = new Array(deduped.length);
  let cursor = 0;
  const worker = async () => {
    while (cursor < deduped.length) {
      const idx = cursor++;
      const link = deduped[idx]!;
      const scopedCookies = await getScopedCookies(link.url);
      items[idx] = {
        url: link.url,
        fileName: link.fileName,
        fileSize: null,
        mimeType: link.mimeType,
        referer: opts.pageUrl || null,
        userAgent: ua,
        cookies: scopedCookies,
        tabTitle: opts.pageTitle || null,
        isMediaStream: link.isMediaStream,
      };
    }
  };
  await Promise.all(Array.from({ length: Math.min(8, deduped.length) }, () => worker()));

  const res = await sendBatchToBridge(settings.port, settings.token, items, 4000);
  if (!res.ok) {
    const errMsg = res.authFailed
      ? strings.toastAuthFailed
      : res.error || strings.toastDesktopOffline;
    if (opts.showTabToast) notifyTabToast(opts.tabId, errMsg, "error");
    return { ok: false, count: 0, error: errMsg };
  }

  const finalCount = res.addedCount ?? items.length;
  void incrementInterceptedCount(finalCount);
  if (opts.showTabToast) {
    notifyTabToast(
      opts.tabId,
      strings.toastSentBatch.replace("{count}", String(finalCount)),
      "success"
    );
  }
  return { ok: true, count: finalCount };
}

async function scanTabLinksOnly(
  tabId: number
): Promise<{ links: ScannedPageLink[]; pageUrl: string; pageTitle: string }> {
  let scanResult:
    | { links: ScannedPageLink[]; pageUrl: string; pageTitle: string }
    | undefined;
  try {
    scanResult = await chrome.tabs.sendMessage(
      tabId,
      { type: "SCAN_PAGE_LINKS" } satisfies ExtensionRuntimeMessage,
      { frameId: 0 }
    );
  } catch {
    try {
      scanResult = await chrome.tabs.sendMessage(tabId, {
        type: "SCAN_PAGE_LINKS",
      } satisfies ExtensionRuntimeMessage);
    } catch {
      scanResult = undefined;
    }
  }
  return scanResult ?? { links: [], pageUrl: "", pageTitle: "" };
}

async function scanAndBatchDownloadTab(
  tabId: number,
  showTabToast: boolean
): Promise<{ ok: boolean; count: number; error?: string }> {
  const settings = await ensureSettings();
  const strings = t(settings.language);
  let tab: chrome.tabs.Tab | undefined;
  try {
    tab = await chrome.tabs.get(tabId);
  } catch {
    tab = undefined;
  }

  const scanResult = await scanTabLinksOnly(tabId);
  const rawLinks = scanResult.links;
  if (rawLinks.length === 0) {
    if (showTabToast) {
      notifyTabToast(tabId, strings.toastNoLinksFound, "info");
    }
    return { ok: false, count: 0, error: strings.toastNoLinksFound };
  }

  const downloadableOnly = rawLinks.filter(
    (l) => l.isLikelyDownload || l.isMediaStream
  );
  const selectedLinks = (
    downloadableOnly.length > 0 ? downloadableOnly : rawLinks
  ).slice(0, 200);

  return submitSelectedBatchLinks({
    tabId,
    incognito: tab?.incognito,
    pageUrl: scanResult.pageUrl || tab?.url || null,
    pageTitle: scanResult.pageTitle || tab?.title || null,
    links: selectedLinks,
    showTabToast,
  });
}

// ---------------------------------------------------------------------------
// Runtime Message Router (Content Script <-> Background <-> Popup)
// ---------------------------------------------------------------------------

chrome.runtime.onMessage.addListener(
  (message: ExtensionRuntimeMessage, sender, sendResponse) => {
    if (!message || typeof message !== "object" || !("type" in message)) {
      return false;
    }

    if (message.type === "ALT_KEY_BYPASS") {
      const ts = typeof message.timestamp === "number" ? message.timestamp : Date.now();
      inMemoryAltBypassTs = ts;
      void setAltBypassTimestamp(ts);
      sendResponse({ ok: true });
      return false;
    }

    if (message.type === "GET_TAB_STREAMS") {
      void (async () => {
        const settings = await ensureSettings();
        const resolvedTabId = message.tabId ?? sender.tab?.id ?? -1;
        const pageUrl = message.pageUrl ?? sender.tab?.url;
        const pageTitle = message.pageTitle ?? sender.tab?.title;

        const stored = resolvedTabId >= 0 ? await loadTabStreams(resolvedTabId) : [];
        const pageStream = buildStreamingPageCandidate(
          resolvedTabId,
          pageUrl,
          pageTitle
        );

        // Merge page-level yt-dlp candidate if not already in stored list
        const combined = [...stored];
        if (
          pageStream &&
          !combined.some((s) => canonicalStreamKey(s.url) === canonicalStreamKey(pageStream.url))
        ) {
          combined.unshift(pageStream);
        }

        const hostname = normalizeHostname(pageUrl);
        // Check muted status against BOTH frame URL and top-level tab URL (handles embedded iframes)
        const muted =
          isDomainMuted(pageUrl, settings.mutedDomains) ||
          isDomainMuted(sender.tab?.url, settings.mutedDomains);

        sendResponse({
          streams: combined,
          isDomainMuted: muted,
          hostname,
          showVideoPill: settings.showVideoPill,
          language: settings.language,
        });
      })();
      return true;
    }

    if (message.type === "CLEAR_TAB_STREAMS") {
      void enqueueTabOp(message.tabId, async () => {
        const state = await loadTabState(message.tabId);
        await saveTabState(message.tabId, state.url, []);
        updateTabBadge(message.tabId, 0);
        broadcastStreamsToTab(message.tabId, []);
        sendResponse({ ok: true });
      });
      return true;
    }

    if (message.type === "TRIGGER_STREAM_DOWNLOAD") {
      void (async () => {
        const tabId = message.tabId ?? sender.tab?.id;
        const incognito = message.incognito ?? sender.tab?.incognito;
        const s = message.stream;
        const storeId = await resolveCookieStoreId(incognito, tabId);
        const isMedia =
          typeof s.isMediaStream === "boolean"
            ? s.isMediaStream
            : isMediaManifestOrStreamingUrl(s.url);

        const tabStreams = tabId !== undefined && tabId >= 0 ? await loadTabStreams(tabId) : [];
        const sniffedSubtitles = isMedia
          ? tabStreams
              .filter((item) => item.streamType === "subtitle")
              .map((item) => ({
                url: item.url,
                label: item.fileName || item.badge,
                lang: null,
              }))
          : null;

        const effectivePageUrl =
          isMedia && isHttpUrl(message.pageUrl || sender.tab?.url)
            ? message.pageUrl || sender.tab?.url || null
            : null;

        const result = await dispatchManualUrlToDesktop({
          url: s.url,
          pageUrl: effectivePageUrl,
          fileName: s.fileName ?? null,
          fileSize: s.sizeBytes ?? null,
          mimeType: s.mimeType ?? null,
          referer: s.referer ?? message.pageUrl ?? sender.tab?.url ?? null,
          tabTitle: s.tabTitle ?? message.pageTitle ?? sender.tab?.title ?? null,
          isMediaStream: isMedia,
          sniffedSubtitles,
          notifyTabId: tabId,
          storeId,
        });
        sendResponse(result);
      })();
      return true;
    }

    if (message.type === "TRIGGER_URL_DOWNLOAD") {
      void (async () => {
        const tabId = message.tabId ?? sender.tab?.id;
        const incognito = message.incognito ?? sender.tab?.incognito;
        const storeId = await resolveCookieStoreId(incognito, tabId);
        const result = await dispatchManualUrlToDesktop({
          url: message.url,
          fileName: message.fileName ?? null,
          referer: message.referer ?? null,
          tabTitle: message.tabTitle ?? null,
          isMediaStream: message.isMediaStream,
          notifyTabId: tabId,
          storeId,
        });
        sendResponse(result);
      })();
      return true;
    }

    if (message.type === "TRIGGER_BATCH_SCAN") {
      void (async () => {
        const result = await scanAndBatchDownloadTab(message.tabId, true);
        sendResponse(result);
      })();
      return true;
    }

    if (message.type === "SCAN_TAB_LINKS_PREVIEW") {
      void (async () => {
        const scan = await scanTabLinksOnly(message.tabId);
        sendResponse(scan);
      })();
      return true;
    }

    if (message.type === "SUBMIT_BATCH_LINKS") {
      void (async () => {
        const res = await submitSelectedBatchLinks({
          tabId: message.tabId,
          incognito: message.incognito,
          pageUrl: message.pageUrl,
          pageTitle: message.pageTitle,
          links: message.links,
          showTabToast: true,
        });
        sendResponse(res);
      })();
      return true;
    }

    if (message.type === "TRY_AUTO_PAIR") {
      void (async () => {
        const paired = await tryNativeAutoPair(true);
        sendResponse({
          ok: Boolean(paired),
          port: paired?.port,
          token: paired?.token,
        });
      })();
      return true;
    }

    if (message.type === "MUTE_DOMAIN") {
      void (async () => {
        const settings = await ensureSettings();
        const cleanHost = normalizeHostname(message.hostname);
        if (!cleanHost) {
          sendResponse({ ok: false, mutedDomains: settings.mutedDomains });
          return;
        }
        const set = new Set(settings.mutedDomains.map(normalizeHostname).filter(Boolean));
        if (message.muted) {
          set.add(cleanHost);
        } else {
          set.delete(cleanHost);
        }
        const nextMuted = Array.from(set).sort();
        const updated = await updateSettings({ mutedDomains: nextMuted });
        cachedSettings = updated;

        if (message.muted && sender.tab?.id !== undefined) {
          notifyTabToast(
            sender.tab.id,
            t(updated.language).toastDomainMuted.replace("{domain}", cleanHost),
            "info"
          );
        }
        sendResponse({ ok: true, mutedDomains: nextMuted });
      })();
      return true;
    }

    return false;
  }
);
