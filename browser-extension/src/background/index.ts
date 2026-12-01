import {
  collectCookieHeader,
  pingBridge,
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
const SESSION_STREAMS_PREFIX = "min_dl_tab_streams_";

let cachedSettings: ExtensionSettings | null = null;
let inMemoryAltBypassTs = 0;

const handledDownloadIds = new Set<number>();
const createdDownloadMeta = new Map<
  number,
  { referrer: string; url: string; createdAt: number }
>();
const tabStreamsMap = new Map<number, SniffedStream[]>();
const tabLastMainUrl = new Map<number, string>();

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

// Keep settings & context menus synchronized when user toggles language/options
onSettingsChanged((next) => {
  const prevLang = cachedSettings?.language;
  cachedSettings = next;
  if (prevLang !== next.language) {
    void setupContextMenus(next.language);
  }
});

// ---------------------------------------------------------------------------
// Session Storage Persistence for Per-Tab Sniffed Streams
// ---------------------------------------------------------------------------

async function loadTabStreams(tabId: number): Promise<SniffedStream[]> {
  const mem = tabStreamsMap.get(tabId);
  if (mem) return mem;
  try {
    if (chrome.storage.session) {
      const key = `${SESSION_STREAMS_PREFIX}${tabId}`;
      const raw = await chrome.storage.session.get(key);
      const saved = raw[key];
      if (Array.isArray(saved)) {
        tabStreamsMap.set(tabId, saved as SniffedStream[]);
        return saved as SniffedStream[];
      }
    }
  } catch {
    // Ignore session read error
  }
  return [];
}

async function saveTabStreams(tabId: number, streams: SniffedStream[]): Promise<void> {
  if (streams.length === 0) {
    tabStreamsMap.delete(tabId);
    try {
      if (chrome.storage.session) {
        await chrome.storage.session.remove(`${SESSION_STREAMS_PREFIX}${tabId}`);
      }
    } catch {
      // Ignore
    }
    return;
  }
  tabStreamsMap.set(tabId, streams);
  try {
    if (chrome.storage.session) {
      await chrome.storage.session.set({
        [`${SESSION_STREAMS_PREFIX}${tabId}`]: streams,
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

function broadcastStreamsToTab(tabId: number, streams: SniffedStream[]): void {
  if (tabId < 0) return;
  const payload: ExtensionRuntimeMessage = {
    type: "STREAMS_UPDATED",
    streams,
  };
  chrome.tabs.sendMessage(tabId, payload).catch(() => {
    // Ignore if content script not ready yet
  });
}

// ---------------------------------------------------------------------------
// Context Menus Setup & Click Handling
// ---------------------------------------------------------------------------

async function setupContextMenus(forceLang?: "vi" | "en"): Promise<void> {
  const settings = await ensureSettings();
  const strings = t(forceLang ?? settings.language);

  try {
    await chrome.contextMenus.removeAll();
    chrome.contextMenus.create({
      id: MENU_DOWNLOAD_SINGLE,
      title: strings.ctxDownloadLink,
      contexts: ["link", "video", "audio"],
    });
    chrome.contextMenus.create({
      id: MENU_DOWNLOAD_BATCH,
      title: strings.ctxDownloadBatch,
      contexts: ["page"],
    });
  } catch {
    // Ignore duplicate menu race on rapid reload
  }
}

chrome.runtime.onInstalled.addListener(() => {
  void ensureSettings().then((s) => setupContextMenus(s.language));
});

chrome.runtime.onStartup.addListener(() => {
  void ensureSettings().then((s) => setupContextMenus(s.language));
});

chrome.contextMenus.onClicked.addListener((info, tab) => {
  if (info.menuItemId === MENU_DOWNLOAD_SINGLE) {
    const targetUrl = info.linkUrl || info.srcUrl || info.pageUrl || "";
    if (!targetUrl) return;
    const isMedia =
      info.mediaType === "video" ||
      info.mediaType === "audio" ||
      isMediaManifestOrStreamingUrl(targetUrl);

    void dispatchManualUrlToDesktop({
      url: targetUrl,
      referer: info.pageUrl || tab?.url || null,
      tabTitle: tab?.title || null,
      isMediaStream: isMedia,
      notifyTabId: tab?.id,
    });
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

  // Hard safety ceiling so browser download is never stalled even on unexpected errors
  const safetyTimer = setTimeout(safeSuggest, 850);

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

    // Check Alt-key bypass (< 3 seconds ago)
    const persistedAltTs = await getAltBypassTimestamp();
    const latestAltTs = Math.max(inMemoryAltBypassTs, persistedAltTs);
    if (latestAltTs > 0 && Date.now() - latestAltTs < ALT_BYPASS_WINDOW_MS) {
      trackHandledDownloadId(item.id);
      safeSuggest();
      return;
    }

    const createdMeta = createdDownloadMeta.get(item.id);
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

    const matchesExt = isDownloadableExtension(ext);
    const meetsSize =
      typeof item.totalBytes === "number" &&
      item.totalBytes > 0 &&
      item.totalBytes >= settings.minSizeBytes;

    // Skip plain HTML Save-Page actions unless large archive/binary
    if (isWebDocumentOnlyExtension(ext) && !meetsSize) {
      trackHandledDownloadId(item.id);
      safeSuggest();
      return;
    }

    if (!matchesExt && !meetsSize) {
      trackHandledDownloadId(item.id);
      safeSuggest();
      return;
    }

    trackHandledDownloadId(item.id);

    // Fast (< 350ms AbortController) ping to Min Downloader Desktop
    const ping = await pingBridge(settings.port, settings.token, 320);
    if (!ping || ping.ok !== true || ping.enabled === false) {
      // Desktop app is OFFLINE or explicitly disabled: leave browser native download untouched!
      safeSuggest();
      return;
    }

    // Desktop app is ONLINE: gather cookies and forward payload
    const cookieHeader = await collectCookieHeader(targetUrl, item.url);
    const payload: ExtensionInterceptPayload = {
      url: targetUrl,
      fileName: candidateFileName || null,
      fileSize: item.totalBytes > 0 ? item.totalBytes : null,
      mimeType: item.mime || null,
      referer: item.referrer || createdMeta?.referrer || activeTab?.url || null,
      userAgent: self.navigator?.userAgent ?? null,
      cookies: cookieHeader,
      tabTitle: activeTab?.title || null,
      isMediaStream: false,
    };

    const interceptRes = await sendInterceptToBridge(
      settings.port,
      settings.token,
      payload,
      1500
    );

    if (!interceptRes.ok) {
      // Token mismatch or bridge rejected — let browser complete download safely
      safeSuggest();
      return;
    }

    // Successfully handed off to Min Downloader Desktop! Cancel & erase browser's single-thread download
    await cancelAndEraseBrowserDownload(item.id);
    safeSuggest();

    const nextCount = (settings.interceptedCount || 0) + 1;
    void updateSettings({ interceptedCount: nextCount });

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

  createdDownloadMeta.set(item.id, {
    referrer: item.referrer || "",
    url: item.url || "",
    createdAt: Date.now(),
  });
  if (createdDownloadMeta.size > 300) {
    const firstKey = createdDownloadMeta.keys().next().value;
    if (firstKey !== undefined) createdDownloadMeta.delete(firstKey);
  }

  // If filename is already pre-determined at onCreated time, evaluate immediately
  if (item.filename && item.filename.trim().length > 0) {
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
    pathOnly.endsWith(".vtt") ||
    pathOnly.endsWith(".srt") ||
    pathOnly.endsWith(".key") ||
    pathOnly.endsWith(".jpg") ||
    pathOnly.endsWith(".png") ||
    pathOnly.endsWith(".webp") ||
    pathOnly.endsWith(".gif")
  ) {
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

  // 3. Direct Playable Video / Audio (> 512 KB)
  const isMp4 = ext === "mp4" || ext === "m4v" || ext === "mov" || mime === "video/mp4" || mime === "video/quicktime";
  const isWebm = ext === "webm" || mime === "video/webm";
  const isMkv = ext === "mkv" || mime === "video/x-matroska";
  const isAudio =
    ext === "mp3" ||
    ext === "m4a" ||
    ext === "flac" ||
    ext === "ogg" ||
    ext === "opus" ||
    ext === "wav" ||
    mime === "audio/mpeg" ||
    mime === "audio/mp4" ||
    mime === "audio/flac" ||
    mime === "audio/ogg";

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
  candidate: SniffedStream
): Promise<void> {
  const current = await loadTabStreams(tabId);
  const key = canonicalStreamKey(candidate.url);
  const existingIdx = current.findIndex((item) => canonicalStreamKey(item.url) === key);

  let updated: SniffedStream[];
  if (existingIdx >= 0) {
    const prev = current[existingIdx]!;
    // Keep richer metadata if size or title became known
    const merged: SniffedStream = {
      ...prev,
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

  await saveTabStreams(tabId, updated);
  updateTabBadge(tabId, updated.length);
  broadcastStreamsToTab(tabId, updated);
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
      let tab: chrome.tabs.Tab | undefined;
      try {
        tab = await chrome.tabs.get(details.tabId);
      } catch {
        // Tab closed
      }

      const rawUrlName = extractFileNameFromUrl(details.url);
      const cleanTitle = (tab?.title ?? "")
        .replace(/[<>:"/\\|?*\x00-\x1F]/g, " ")
        .replace(/\s+/g, " ")
        .trim();

      let fileName = rawUrlName;
      if (!fileName || fileName.endsWith(".m3u8") || fileName.endsWith(".mpd")) {
        const stem = cleanTitle ? cleanTitle.slice(0, 96) : `video-${Date.now()}`;
        fileName = `${stem}.${classified.defaultExt}`;
      }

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
        referer: tab?.url || details.initiator || null,
        tabTitle: tab?.title || null,
        detectedAt: Date.now(),
        isMediaStream: classified.isMediaStream,
      };

      await recordSniffedStream(details.tabId, stream);
    })();
  },
  {
    urls: ["<all_urls>"],
    types: ["media", "xmlhttprequest", "other", "object", "sub_frame"],
  },
  ["responseHeaders"]
);

// Track tab navigation & cleanup
chrome.tabs.onUpdated.addListener((tabId, changeInfo, tab) => {
  if (changeInfo.url) {
    const prevUrl = tabLastMainUrl.get(tabId);
    tabLastMainUrl.set(tabId, changeInfo.url);
    if (prevUrl && prevUrl !== changeInfo.url) {
      // Clear stale streams from previous page navigation
      void (async () => {
        const nextStreams: SniffedStream[] = [];
        const pageCandidate = buildStreamingPageCandidate(
          tabId,
          changeInfo.url,
          tab.title
        );
        if (pageCandidate) {
          nextStreams.push(pageCandidate);
        }
        await saveTabStreams(tabId, nextStreams);
        updateTabBadge(tabId, nextStreams.length);
        broadcastStreamsToTab(tabId, nextStreams);
      })();
    }
  } else if (changeInfo.status === "complete" && tab.url) {
    tabLastMainUrl.set(tabId, tab.url);
    const pageCandidate = buildStreamingPageCandidate(tabId, tab.url, tab.title);
    if (pageCandidate) {
      void recordSniffedStream(tabId, pageCandidate);
    } else {
      void loadTabStreams(tabId).then((streams) => {
        updateTabBadge(tabId, streams.length);
      });
    }
  }
});

chrome.tabs.onRemoved.addListener((tabId) => {
  tabLastMainUrl.delete(tabId);
  void saveTabStreams(tabId, []);
});

// ---------------------------------------------------------------------------
// Manual / Stream / Batch Dispatch Helpers
// ---------------------------------------------------------------------------

async function dispatchManualUrlToDesktop(opts: {
  url: string;
  fileName?: string | null;
  fileSize?: number | null;
  mimeType?: string | null;
  referer?: string | null;
  tabTitle?: string | null;
  isMediaStream?: boolean;
  notifyTabId?: number;
}): Promise<{ ok: boolean; error?: string }> {
  const settings = await ensureSettings();
  const strings = t(settings.language);

  const ping = await pingBridge(settings.port, settings.token, 800);
  if (!ping || ping.ok !== true) {
    if (opts.notifyTabId !== undefined) {
      notifyTabToast(opts.notifyTabId, strings.toastDesktopOffline, "error");
    }
    return { ok: false, error: strings.toastDesktopOffline };
  }

  const cookieHeader = await collectCookieHeader(opts.url, opts.referer);
  const resolvedMedia =
    typeof opts.isMediaStream === "boolean"
      ? opts.isMediaStream
      : isMediaManifestOrStreamingUrl(opts.url);

  const payload: ExtensionInterceptPayload = {
    url: opts.url,
    fileName: opts.fileName || extractFileNameFromUrl(opts.url) || null,
    fileSize: opts.fileSize ?? null,
    mimeType: opts.mimeType ?? null,
    referer: opts.referer ?? null,
    userAgent: self.navigator?.userAgent ?? null,
    cookies: cookieHeader,
    tabTitle: opts.tabTitle ?? null,
    isMediaStream: resolvedMedia,
  };

  const res = await sendInterceptToBridge(settings.port, settings.token, payload, 2500);
  if (!res.ok) {
    const errMsg = res.error || strings.toastDesktopOffline;
    if (opts.notifyTabId !== undefined) {
      notifyTabToast(opts.notifyTabId, errMsg, "error");
    }
    return { ok: false, error: errMsg };
  }

  void updateSettings({ interceptedCount: (settings.interceptedCount || 0) + 1 });
  if (opts.notifyTabId !== undefined) {
    notifyTabToast(opts.notifyTabId, strings.toastSentSingle, "success");
  }
  return { ok: true };
}

async function scanAndBatchDownloadTab(
  tabId: number,
  showTabToast: boolean
): Promise<{ ok: boolean; count: number; error?: string }> {
  const settings = await ensureSettings();
  const strings = t(settings.language);

  const ping = await pingBridge(settings.port, settings.token, 800);
  if (!ping || ping.ok !== true) {
    if (showTabToast) {
      notifyTabToast(tabId, strings.toastDesktopOffline, "error");
    }
    return { ok: false, count: 0, error: strings.toastDesktopOffline };
  }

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
    // Fallback without frameId constraint if top frame failed
    try {
      scanResult = await chrome.tabs.sendMessage(tabId, {
        type: "SCAN_PAGE_LINKS",
      } satisfies ExtensionRuntimeMessage);
    } catch {
      scanResult = undefined;
    }
  }

  const rawLinks = scanResult?.links ?? [];
  if (rawLinks.length === 0) {
    if (showTabToast) {
      notifyTabToast(tabId, strings.toastNoLinksFound, "info");
    }
    return { ok: false, count: 0, error: strings.toastNoLinksFound };
  }

  // Prefer downloadable file/media links if any exist; otherwise send all valid links (capped at 200)
  const downloadableOnly = rawLinks.filter(
    (l) => l.isLikelyDownload || l.isMediaStream
  );
  const selectedLinks = (
    downloadableOnly.length > 0 ? downloadableOnly : rawLinks
  ).slice(0, 200);

  const pageCookies = await collectCookieHeader(scanResult?.pageUrl || "");
  const ua = self.navigator?.userAgent ?? null;

  const items: ExtensionInterceptPayload[] = selectedLinks.map((link) => ({
    url: link.url,
    fileName: link.fileName,
    fileSize: null,
    mimeType: link.mimeType,
    referer: scanResult?.pageUrl || null,
    userAgent: ua,
    cookies: pageCookies,
    tabTitle: scanResult?.pageTitle || null,
    isMediaStream: link.isMediaStream,
  }));

  const res = await sendBatchToBridge(settings.port, settings.token, items, 4000);
  if (!res.ok) {
    const errMsg = res.error || strings.toastDesktopOffline;
    if (showTabToast) {
      notifyTabToast(tabId, errMsg, "error");
    }
    return { ok: false, count: 0, error: errMsg };
  }

  if (showTabToast) {
    notifyTabToast(
      tabId,
      strings.toastSentBatch.replace("{count}", String(items.length)),
      "success"
    );
  }
  return { ok: true, count: items.length };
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
        const muted = isDomainMuted(hostname, settings.mutedDomains);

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

    if (message.type === "TRIGGER_STREAM_DOWNLOAD") {
      void (async () => {
        const tabId = sender.tab?.id;
        const s = message.stream;
        const result = await dispatchManualUrlToDesktop({
          url: s.url,
          fileName: s.fileName ?? null,
          fileSize: s.sizeBytes ?? null,
          mimeType: s.mimeType ?? null,
          referer: s.referer ?? message.pageUrl ?? sender.tab?.url ?? null,
          tabTitle: s.tabTitle ?? message.pageTitle ?? sender.tab?.title ?? null,
          isMediaStream:
            typeof s.isMediaStream === "boolean"
              ? s.isMediaStream
              : isMediaManifestOrStreamingUrl(s.url),
          notifyTabId: tabId,
        });
        sendResponse(result);
      })();
      return true;
    }

    if (message.type === "TRIGGER_URL_DOWNLOAD") {
      void (async () => {
        const result = await dispatchManualUrlToDesktop({
          url: message.url,
          fileName: message.fileName ?? null,
          referer: message.referer ?? null,
          tabTitle: message.tabTitle ?? null,
          isMediaStream: message.isMediaStream,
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
