// Shared contracts for Min Downloader Browser Integration Module (Manifest V3)
// Matches Desktop `src/types/ipc.ts` (`ExtensionInterceptPayload`) 1-to-1.

export interface ExtensionInterceptPayload {
  url: string;
  pageUrl?: string | null;
  fileName?: string | null;
  fileSize?: number | null;
  mimeType?: string | null;
  referer?: string | null;
  userAgent?: string | null;
  cookies?: string | null;
  tabTitle?: string | null;
  isMediaStream?: boolean | null;
  sniffedSubtitles?: { url: string; label?: string | null; lang?: string | null }[] | null;
}

export interface BridgePingResponse {
  ok: boolean;
  version?: string;
  autoCaptureMinSizeBytes?: number;
  enabled?: boolean;
  authFailed?: boolean;
  status?: number;
}

export interface BridgeStatusTask {
  id: string;
  fileName: string;
  url?: string;
  totalBytes: number | null;
  downloadedBytes: number;
  speedBps: number;
  etaSeconds?: number | null;
  status: string;
  activeConnections?: number;
  maxConnections?: number;
  category?: string;
  isMediaStream?: boolean;
}

export interface BridgeStatusResponse {
  ok: boolean;
  totalSpeedBps?: number;
  totalDownloadSpeedBps?: number;
  activeCount?: number;
  activeTaskCount?: number;
  tasks?: BridgeStatusTask[];
}

export type StreamKind =
  | "hls"
  | "dash"
  | "mp4"
  | "webm"
  | "mkv"
  | "audio"
  | "subtitle"
  | "ytdlp";

export interface SniffedStream {
  id: string;
  url: string;
  tabId: number;
  streamType: StreamKind;
  badge: string;
  qualityLabel: string;
  fileName: string;
  mimeType: string | null;
  sizeBytes: number | null;
  referer: string | null;
  tabTitle: string | null;
  detectedAt: number;
  isMediaStream: boolean;
}

export interface ScannedPageLink {
  url: string;
  fileName: string | null;
  mimeType: string | null;
  isMediaStream: boolean;
  isLikelyDownload: boolean;
}

export type ExtensionLanguage = "vi" | "en";
export type ExtensionTheme = "dark" | "light";

export interface ExtensionSettings {
  enabled: boolean;
  port: number;
  token: string;
  minSizeBytes: number;
  syncMinSizeFromDesktop: boolean;
  customAllowExtensions: string[];
  customDenyExtensions: string[];
  mutedDomains: string[];
  showVideoPill: boolean;
  language: ExtensionLanguage;
  theme: ExtensionTheme;
  interceptedCount: number;
}

export type ExtensionRuntimeMessage =
  | { type: "ALT_KEY_BYPASS"; timestamp: number }
  | { type: "GET_TAB_STREAMS"; tabId?: number; pageUrl?: string; pageTitle?: string }
  | { type: "CLEAR_TAB_STREAMS"; tabId: number }
  | {
      type: "TRIGGER_STREAM_DOWNLOAD";
      stream: Partial<SniffedStream> & { url: string };
      tabId?: number;
      incognito?: boolean;
      pageUrl?: string;
      pageTitle?: string;
    }
  | {
      type: "TRIGGER_URL_DOWNLOAD";
      url: string;
      tabId?: number;
      incognito?: boolean;
      fileName?: string | null;
      referer?: string | null;
      tabTitle?: string | null;
      isMediaStream?: boolean;
    }
  | { type: "TRIGGER_BATCH_SCAN"; tabId: number }
  | { type: "SCAN_TAB_LINKS_PREVIEW"; tabId: number }
  | {
      type: "SUBMIT_BATCH_LINKS";
      tabId: number;
      incognito?: boolean;
      pageUrl?: string | null;
      pageTitle?: string | null;
      links: ScannedPageLink[];
    }
  | { type: "MUTE_DOMAIN"; hostname: string; muted: boolean }
  | { type: "TRY_AUTO_PAIR" }
  | { type: "STREAMS_UPDATED"; streams: SniffedStream[] }
  | {
      type: "SHOW_TOAST";
      message: string;
      variant: "success" | "error" | "info";
    }
  | { type: "SCAN_PAGE_LINKS" };
