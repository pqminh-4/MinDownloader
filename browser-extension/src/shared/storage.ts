import type { ExtensionSettings, SniffedStream } from "./types";

export const DEFAULT_SETTINGS: ExtensionSettings = {
  enabled: true,
  port: 46890,
  token: "",
  minSizeBytes: 1048576, // 1 MB default
  syncMinSizeFromDesktop: true,
  customAllowExtensions: [],
  customDenyExtensions: [],
  mutedDomains: [],
  showVideoPill: true,
  language: "vi",
  theme: "dark",
  interceptedCount: 0,
};

const SETTINGS_STORAGE_KEY = "min_dl_settings_v1";
const ALT_BYPASS_STORAGE_KEY = "min_dl_alt_bypass_ts";

/**
 * Downloadable extensions across Compressed, Programs/Installers/ISO,
 * Video, Audio, Documents, and AI/Dataset artifacts.
 */
export const DOWNLOADABLE_EXTENSIONS = new Set<string>([
  // Compressed / Archives
  "zip",
  "rar",
  "7z",
  "tar",
  "gz",
  "tgz",
  "bz2",
  "tbz2",
  "xz",
  "txz",
  "zst",
  "lz4",
  "cab",
  "arj",
  "lzh",
  // Programs / Installers / Disk Images
  "exe",
  "msi",
  "msix",
  "msixbundle",
  "appx",
  "appxbundle",
  "dmg",
  "pkg",
  "deb",
  "rpm",
  "appimage",
  "apk",
  "apks",
  "xapk",
  "aab",
  "ipa",
  "iso",
  "img",
  "vhd",
  "vhdx",
  "vmdk",
  "ova",
  "ovf",
  "bin",
  "run",
  "vsix",
  "nupkg",
  "whl",
  "jar",
  "war",
  // Video
  "mp4",
  "mkv",
  "webm",
  "avi",
  "mov",
  "wmv",
  "flv",
  "m4v",
  "mpg",
  "mpeg",
  "3gp",
  "ts",
  "m2ts",
  "ogv",
  // Audio
  "mp3",
  "flac",
  "wav",
  "aac",
  "m4a",
  "ogg",
  "opus",
  "wma",
  "alac",
  "aiff",
  // Documents & Books
  "pdf",
  "epub",
  "mobi",
  "azw3",
  "djvu",
  "doc",
  "docx",
  "xls",
  "xlsx",
  "ppt",
  "pptx",
  "odt",
  "ods",
  "odp",
  "csv",
  // Models / Datasets / Packages
  "torrent",
  "parquet",
  "sql",
  "gguf",
  "safetensors",
  "onnx",
  "pt",
  "pth",
  "ckpt",
]);

export const STREAMING_HOST_PATTERNS: RegExp[] = [
  /(^|\.)youtube\.com$/i,
  /(^|\.)youtu\.be$/i,
  /(^|\.)vimeo\.com$/i,
  /(^|\.)dailymotion\.com$/i,
  /(^|\.)twitch\.tv$/i,
  /(^|\.)tiktok\.com$/i,
  /(^|\.)bilibili\.com$/i,
  /(^|\.)soundcloud\.com$/i,
  /(^|\.)facebook\.com$/i,
  /(^|\.)fb\.watch$/i,
  /(^|\.)twitter\.com$/i,
  /(^|\.)x\.com$/i,
];

export async function getSettings(): Promise<ExtensionSettings> {
  try {
    const raw = await chrome.storage.local.get(SETTINGS_STORAGE_KEY);
    const saved = raw[SETTINGS_STORAGE_KEY] as Partial<ExtensionSettings> | undefined;
    if (!saved || typeof saved !== "object") {
      return { ...DEFAULT_SETTINGS };
    }
    return {
      enabled: typeof saved.enabled === "boolean" ? saved.enabled : DEFAULT_SETTINGS.enabled,
      port:
        typeof saved.port === "number" && saved.port >= 1024 && saved.port <= 65535
          ? Math.floor(saved.port)
          : DEFAULT_SETTINGS.port,
      token:
        typeof saved.token === "string"
          ? saved.token.trim()
          : DEFAULT_SETTINGS.token,
      minSizeBytes:
        typeof saved.minSizeBytes === "number" && saved.minSizeBytes >= 0
          ? Math.floor(saved.minSizeBytes)
          : DEFAULT_SETTINGS.minSizeBytes,
      syncMinSizeFromDesktop:
        typeof saved.syncMinSizeFromDesktop === "boolean"
          ? saved.syncMinSizeFromDesktop
          : DEFAULT_SETTINGS.syncMinSizeFromDesktop,
      customAllowExtensions: Array.isArray(saved.customAllowExtensions)
        ? saved.customAllowExtensions
            .filter((e): e is string => typeof e === "string")
            .map((e) => e.trim().replace(/^\./, "").toLowerCase())
            .filter(Boolean)
        : [],
      customDenyExtensions: Array.isArray(saved.customDenyExtensions)
        ? saved.customDenyExtensions
            .filter((e): e is string => typeof e === "string")
            .map((e) => e.trim().replace(/^\./, "").toLowerCase())
            .filter(Boolean)
        : [],
      mutedDomains: Array.isArray(saved.mutedDomains)
        ? saved.mutedDomains.filter((d): d is string => typeof d === "string" && d.length > 0)
        : [],
      showVideoPill:
        typeof saved.showVideoPill === "boolean"
          ? saved.showVideoPill
          : DEFAULT_SETTINGS.showVideoPill,
      language: saved.language === "en" ? "en" : "vi",
      theme: saved.theme === "light" ? "light" : "dark",
      interceptedCount:
        typeof saved.interceptedCount === "number" && saved.interceptedCount >= 0
          ? saved.interceptedCount
          : 0,
    };
  } catch {
    return { ...DEFAULT_SETTINGS };
  }
}

let interceptedCountQueue: Promise<number> = Promise.resolve(0);

export async function updateSettings(
  patch: Partial<ExtensionSettings>
): Promise<ExtensionSettings> {
  const current = await getSettings();
  const next: ExtensionSettings = {
    ...current,
    ...patch,
  };
  try {
    if (typeof chrome !== "undefined" && chrome.storage?.local) {
      await chrome.storage.local.set({ [SETTINGS_STORAGE_KEY]: next });
    }
  } catch {
    // Allow graceful fallback in preview / restricted contexts
  }
  return next;
}

/**
 * Serializes concurrent interceptedCount increments so rapid batch/multi-tab
 * handoffs never lose counts under concurrent storage read-modify-write.
 */
export function incrementInterceptedCount(delta = 1): Promise<number> {
  const safeDelta = Number.isFinite(delta) && delta > 0 ? Math.floor(delta) : 0;
  const run = interceptedCountQueue
    .catch(() => 0)
    .then(async () => {
      const current = await getSettings();
      const nextCount = (current.interceptedCount || 0) + safeDelta;
      if (safeDelta > 0) {
        await updateSettings({ interceptedCount: nextCount });
      }
      return nextCount;
    });
  interceptedCountQueue = run;
  return run;
}

export function onSettingsChanged(
  callback: (next: ExtensionSettings) => void
): () => void {
  const listener = (
    changes: { [key: string]: chrome.storage.StorageChange },
    areaName: string
  ) => {
    if (areaName === "local" && changes[SETTINGS_STORAGE_KEY]?.newValue) {
      void getSettings().then(callback);
    }
  };
  chrome.storage.onChanged.addListener(listener);
  return () => chrome.storage.onChanged.removeListener(listener);
}

export async function setAltBypassTimestamp(ts: number): Promise<void> {
  try {
    if (chrome.storage.session) {
      await chrome.storage.session.set({ [ALT_BYPASS_STORAGE_KEY]: ts });
    } else {
      await chrome.storage.local.set({ [ALT_BYPASS_STORAGE_KEY]: ts });
    }
  } catch {
    // Ignore storage errors
  }
}

export async function getAltBypassTimestamp(): Promise<number> {
  try {
    if (chrome.storage.session) {
      const res = await chrome.storage.session.get(ALT_BYPASS_STORAGE_KEY);
      return typeof res[ALT_BYPASS_STORAGE_KEY] === "number"
        ? res[ALT_BYPASS_STORAGE_KEY]
        : 0;
    }
    const res = await chrome.storage.local.get(ALT_BYPASS_STORAGE_KEY);
    return typeof res[ALT_BYPASS_STORAGE_KEY] === "number"
      ? res[ALT_BYPASS_STORAGE_KEY]
      : 0;
  } catch {
    return 0;
  }
}

export function normalizeHostname(urlOrHost: string | null | undefined): string {
  if (!urlOrHost) return "";
  const trimmed = urlOrHost.trim().toLowerCase();
  if (!trimmed) return "";
  try {
    if (trimmed.includes("://")) {
      const parsed = new URL(trimmed);
      if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
        return "";
      }
      return parsed.hostname.replace(/^www\./, "");
    }
    return trimmed.replace(/^www\./, "").split("/")[0] ?? "";
  } catch {
    return "";
  }
}

export function isDomainMuted(
  urlOrHost: string | null | undefined,
  mutedDomains: string[]
): boolean {
  const host = normalizeHostname(urlOrHost);
  if (!host || mutedDomains.length === 0) return false;
  return mutedDomains.some((muted) => {
    const cleanMuted = normalizeHostname(muted);
    if (!cleanMuted) return false;
    return host === cleanMuted || host.endsWith(`.${cleanMuted}`);
  });
}

export function extractFileNameFromUrl(url: string): string {
  try {
    const parsed = new URL(url);
    const segments = parsed.pathname.split("/").filter(Boolean);
    const rawLast = segments[segments.length - 1] ?? "";
    const decoded = decodeURIComponent(rawLast).trim();
    if (decoded && decoded.length <= 220) {
      return decoded;
    }
  } catch {
    // Ignore malformed URL
  }
  return "";
}

export function extractBaseFileName(pathOrName: string | null | undefined): string {
  if (!pathOrName) return "";
  const normalized = pathOrName.replace(/\\/g, "/");
  const parts = normalized.split("/").filter(Boolean);
  return (parts[parts.length - 1] ?? "").trim();
}

export function getFileExtension(fileNameOrUrl: string): string {
  if (!fileNameOrUrl) return "";
  let candidate = fileNameOrUrl;
  if (candidate.includes("://")) {
    candidate = extractFileNameFromUrl(candidate);
  } else {
    candidate = extractBaseFileName(candidate);
  }
  const clean = candidate.split("?")[0]?.split("#")[0] ?? "";
  const dotIdx = clean.lastIndexOf(".");
  if (dotIdx <= 0 || dotIdx === clean.length - 1) return "";
  return clean.slice(dotIdx + 1).toLowerCase();
}

export function isDownloadableExtension(
  ext: string,
  customAllow: string[] = [],
  customDeny: string[] = []
): boolean {
  if (!ext) return false;
  const clean = ext.trim().replace(/^\./, "").toLowerCase();
  if (!clean) return false;
  if (customDeny.includes(clean)) return false;
  if (customAllow.includes(clean)) return true;
  return DOWNLOADABLE_EXTENSIONS.has(clean);
}

export function isStreamingVideoPageUrl(url: string | null | undefined): boolean {
  if (!url) return false;
  try {
    const parsed = new URL(url);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return false;
    const host = parsed.hostname.toLowerCase().replace(/^www\./, "");
    const path = parsed.pathname;

    if (host === "youtube.com" || host.endsWith(".youtube.com")) {
      return (
        path.startsWith("/watch") ||
        path.startsWith("/playlist") ||
        path.startsWith("/shorts/") ||
        path.startsWith("/live/") ||
        path.startsWith("/embed/")
      );
    }
    if (host === "youtu.be") {
      return /^\/[A-Za-z0-9_-]{6,}/.test(path);
    }
    if (host === "tiktok.com" || host.endsWith(".tiktok.com")) {
      return /\/(video|photo)\/\d+/.test(path) || host === "vm.tiktok.com" || host === "vt.tiktok.com";
    }
    if (host === "x.com" || host === "twitter.com" || host.endsWith(".twitter.com")) {
      return /\/[^/]+\/status\/\d+/.test(path) || path.startsWith("/i/broadcasts/");
    }
    if (host === "facebook.com" || host.endsWith(".facebook.com")) {
      return (
        path.startsWith("/watch") ||
        path.startsWith("/reel/") ||
        path.startsWith("/share/v/") ||
        path.startsWith("/share/r/") ||
        /\/videos\/\d+/.test(path)
      );
    }
    if (host === "fb.watch") {
      return path.length > 1;
    }
    if (host === "vimeo.com" || host.endsWith(".vimeo.com")) {
      return /^\/(\d+|video\/\d+|channels\/[^/]+\/\d+)/.test(path);
    }
    if (host === "bilibili.com" || host.endsWith(".bilibili.com")) {
      return path.startsWith("/video/") || path.startsWith("/bangumi/play/");
    }
    if (host === "dailymotion.com" || host.endsWith(".dailymotion.com")) {
      return path.startsWith("/video/");
    }
    if (host === "twitch.tv" || host.endsWith(".twitch.tv")) {
      return (
        path.startsWith("/videos/") ||
        /\/clip\//.test(path) ||
        (/^\/[A-Za-z0-9_]{3,30}\/?$/.test(path) &&
          !/^\/(directory|downloads|jobs|p|settings|subscriptions|wallet|inventory|drops|turbo)\b/i.test(path))
      );
    }
    if (host === "soundcloud.com" || host.endsWith(".soundcloud.com")) {
      const segs = path.split("/").filter(Boolean);
      return segs.length >= 2 && !/^(discover|feed|library|search|settings|upload|charts|stations)$/i.test(segs[0] ?? "");
    }
    return false;
  } catch {
    return false;
  }
}

export function buildStreamingPageCandidate(
  tabId: number,
  pageUrl: string | undefined,
  pageTitle: string | undefined
): SniffedStream | null {
  if (!pageUrl || !isStreamingVideoPageUrl(pageUrl)) {
    return null;
  }
  const cleanTitle = (pageTitle ?? "")
    .replace(/\s*[-–|]\s*(YouTube|Vimeo|Twitch|TikTok|Bilibili).*$/i, "")
    .trim();
  const safeName = cleanTitle
    ? `${cleanTitle.slice(0, 110)}.mp4`
    : extractFileNameFromUrl(pageUrl) || "stream-video.mp4";

  return {
    id: `ytdlp:${pageUrl}`,
    url: pageUrl,
    tabId,
    streamType: "ytdlp",
    badge: "YT-DLP",
    qualityLabel: "Best · Auto Merge",
    fileName: safeName,
    mimeType: "video/mp4",
    sizeBytes: null,
    referer: pageUrl,
    tabTitle: pageTitle ?? null,
    detectedAt: Date.now(),
    isMediaStream: true,
  };
}
