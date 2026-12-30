import type { BatchPreviewItem, DownloadCategory, DownloadTaskSnapshot } from "../types/ipc";

const BYTE_UNITS = ["B", "KB", "MB", "GB", "TB", "PB"] as const;

function detectUiLang(): "vi" | "en" {
  if (typeof document !== "undefined" && document.documentElement.lang === "en") {
    return "en";
  }
  return "vi";
}

function humanizeIpcError(raw: string, lang: "vi" | "en" = detectUiLang()): string {
  const clean = raw.trim();
  if (!clean) return clean;
  const lower = clean.toLowerCase();

  // Keep already-localized Vietnamese backend messages crisp and intact
  if (/[àáảãạăắằẳẵặâấầẩẫậđèéẻẽẹêếềểễệìíỉĩịòóỏõọôốồổỗộơớờởỡợùúủũụưứừửữựỳýỷỹỵ]/i.test(clean)) {
    return clean;
  }

  const pick = (viMsg: string, enMsg: string) =>
    `${lang === "en" ? enMsg : viMsg} (${clean})`;

  if (lower.includes("dns error") || lower.includes("failed to lookup address") || lower.includes("no such host")) {
    return pick(
      "Không thể phân giải tên miền máy chủ (lỗi DNS / mất kết nối mạng).",
      "Unable to resolve host domain (DNS / network error)."
    );
  }
  if (lower.includes("timed out") || lower.includes("timeout")) {
    return pick(
      "Kết nối tới máy chủ bị quá thời gian chờ (Timeout) — vui lòng kiểm tra mạng hoặc Proxy.",
      "Server connection timed out — check your network or proxy settings."
    );
  }
  if (lower.includes("connection refused") || lower.includes("actively refused")) {
    return pick(
      "Máy chủ từ chối kết nối (Connection Refused) — kiểm tra lại URL hoặc cổng Proxy.",
      "Connection refused by remote host — verify the URL or proxy port."
    );
  }
  if (lower.includes("certificate") || lower.includes("invalid peer certificate") || lower.includes("tls")) {
    return pick(
      "Lỗi xác thực chứng chỉ SSL/TLS — nếu dùng mạng doanh nghiệp, hãy thêm CA (.pem) trong Cài đặt → Mạng & Bảo mật.",
      "SSL/TLS certificate verification failed — add a custom CA (.pem) in Settings → Network & Security if behind a corporate proxy."
    );
  }
  if (lower.includes("http 401") || lower.includes("http 403") || lower.includes("403 forbidden")) {
    return pick(
      "Máy chủ từ chối quyền truy cập (HTTP 401/403) — liên kết có thể đã hết hạn hoặc cần Cookie / Basic Auth.",
      "Access denied by server (HTTP 401/403) — the link may have expired or require Cookies / Basic Auth."
    );
  }
  if (lower.includes("http 404") || lower.includes("404 not found")) {
    return pick(
      "Không tìm thấy tệp trên máy chủ (HTTP 404) — liên kết có thể đã bị xóa.",
      "File not found on server (HTTP 404) — the link may have been removed."
    );
  }
  if (lower.includes("http 429") || lower.includes("too many requests")) {
    return pick(
      "Máy chủ giới hạn tần suất (HTTP 429) — hãy giảm số luồng kết nối và thử lại sau ít phút.",
      "Server rate-limited the request (HTTP 429) — lower max connections and retry shortly."
    );
  }
  if (lower.includes("no space left") || lower.includes("os error 112") || lower.includes("disk full")) {
    return pick(
      "Ổ đĩa không đủ dung lượng trống để lưu tệp tải xuống.",
      "Not enough free disk space to save the download."
    );
  }
  if (lower.includes("os error 32") || lower.includes("being used by another process")) {
    return pick(
      "Tệp đang được chương trình khác mở hoặc khóa (hãy đóng trình phát/Explorer rồi thử lại).",
      "The file is currently locked by another process (close media players/Explorer and try again)."
    );
  }
  if (lower.includes("permission denied") || lower.includes("access is denied") || lower.includes("os error 5")) {
    return pick(
      "Không đủ quyền ghi/xóa tại thư mục đích — hãy chọn thư mục khác hoặc kiểm tra quyền Windows.",
      "Permission denied at destination folder — choose another folder or check Windows permissions."
    );
  }
  return clean;
}

export function formatIpcError(
  err: unknown,
  fallback: string,
  lang?: "vi" | "en"
): string {
  if (typeof err === "string" && err.trim()) {
    return humanizeIpcError(err, lang);
  }
  if (err instanceof Error && err.message.trim()) {
    return humanizeIpcError(err.message, lang);
  }
  if (
    err &&
    typeof err === "object" &&
    "message" in err &&
    typeof (err as { message?: unknown }).message === "string"
  ) {
    const msg = ((err as { message: string }).message || "").trim();
    if (msg) return humanizeIpcError(msg, lang);
  }
  return fallback;
}

export function formatBytes(bytes: number | null | undefined, decimals = 2): string {
  if (bytes === null || bytes === undefined || !Number.isFinite(bytes) || bytes < 0) {
    return "—";
  }
  if (bytes === 0) {
    return "0 B";
  }
  if (bytes < 1) {
    return `${Math.round(bytes)} B`;
  }
  const k = 1024;
  const dm = Math.max(0, decimals);
  const unitIdx = Math.max(
    0,
    Math.min(Math.floor(Math.log(bytes) / Math.log(k)), BYTE_UNITS.length - 1)
  );
  const value = bytes / Math.pow(k, unitIdx);
  if (unitIdx === 0) {
    return `${Math.round(value)} B`;
  }
  return `${value.toFixed(dm)} ${BYTE_UNITS[unitIdx]}`;
}

export function formatSpeedParts(bps: number | null | undefined): {
  value: string;
  unit: string;
} {
  if (bps === null || bps === undefined || !Number.isFinite(bps) || bps <= 0) {
    return { value: "0.0", unit: "KB/s" };
  }
  const k = 1024;
  if (bps < k) {
    return { value: Math.round(bps).toString(), unit: "B/s" };
  }
  if (bps < k * k) {
    return { value: (bps / k).toFixed(1), unit: "KB/s" };
  }
  if (bps < k * k * k) {
    return { value: (bps / (k * k)).toFixed(1), unit: "MB/s" };
  }
  return { value: (bps / (k * k * k)).toFixed(2), unit: "GB/s" };
}

export function formatSpeed(bps: number | null | undefined, showDashOnZero = false): string {
  if (bps === null || bps === undefined || !Number.isFinite(bps) || bps <= 0) {
    return showDashOnZero ? "—" : "0.0 KB/s";
  }
  const { value, unit } = formatSpeedParts(bps);
  return `${value} ${unit}`;
}

export function formatEta(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || !Number.isFinite(seconds) || seconds < 0) {
    return "—";
  }
  const total = Math.ceil(seconds);
  if (total === 0) {
    return "00:00s";
  }
  const hrs = Math.floor(total / 3600);
  const mins = Math.floor((total % 3600) / 60);
  const secs = total % 60;
  const pad = (n: number) => n.toString().padStart(2, "0");

  if (hrs > 99) {
    return ">99h";
  }
  if (hrs > 0) {
    return `${pad(hrs)}:${pad(mins)}:${pad(secs)}`;
  }
  if (mins > 0) {
    return `${pad(mins)}:${pad(secs)}m`;
  }
  return `00:${pad(secs)}s`;
}

export function formatEtaClock(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || !Number.isFinite(seconds) || seconds < 0) {
    return "--:--:--";
  }
  const total = Math.max(0, Math.ceil(seconds));
  const hrs = Math.floor(total / 3600);
  const mins = Math.floor((total % 3600) / 60);
  const secs = total % 60;
  const pad = (n: number) => n.toString().padStart(2, "0");
  return `${pad(hrs)}:${pad(mins)}:${pad(secs)}`;
}

export function formatDuration(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || !Number.isFinite(seconds) || seconds < 0) {
    return "--:--";
  }
  const total = Math.floor(seconds);
  const hrs = Math.floor(total / 3600);
  const mins = Math.floor((total % 3600) / 60);
  const secs = total % 60;
  const pad = (n: number) => n.toString().padStart(2, "0");
  return hrs > 0 ? `${hrs}:${pad(mins)}:${pad(secs)}` : `${pad(mins)}:${pad(secs)}`;
}

export function computeProgressPercent(
  downloadedBytes: number,
  totalBytes: number | null | undefined
): number {
  if (!totalBytes || totalBytes <= 0 || !Number.isFinite(downloadedBytes)) {
    return 0;
  }
  const pct = (downloadedBytes / totalBytes) * 100;
  return Math.max(0, Math.min(100, pct));
}

export function extractDomain(rawUrl: string): string {
  if (!rawUrl) return "local";
  try {
    const parsed = new URL(rawUrl.trim());
    return parsed.hostname.replace(/^www\./i, "") || "unknown";
  } catch {
    return rawUrl.split("/")[2] || "unknown";
  }
}

export function inferFileNameFromUrl(rawUrl: string): string {
  try {
    const parsed = new URL(rawUrl.trim());
    const segments = parsed.pathname.split("/").filter(Boolean);
    const last = segments[segments.length - 1];
    if (last) {
      const decoded = decodeURIComponent(last);
      if (decoded.length > 0 && decoded.length <= 220) {
        return decoded;
      }
    }
  } catch {
    // fallback below
  }
  return "download-file.bin";
}

const EXT_CATEGORY_MAP: Record<string, DownloadCategory> = {
  zip: "compressed",
  rar: "compressed",
  "7z": "compressed",
  tar: "compressed",
  gz: "compressed",
  tgz: "compressed",
  bz2: "compressed",
  xz: "compressed",
  zst: "compressed",

  exe: "programs",
  msi: "programs",
  iso: "programs",
  dmg: "programs",
  pkg: "programs",
  deb: "programs",
  rpm: "programs",
  appimage: "programs",
  apk: "programs",
  bin: "programs",

  mp4: "video",
  mkv: "video",
  webm: "video",
  mov: "video",
  avi: "video",
  flv: "video",
  ts: "video",
  m4v: "video",
  m3u8: "video",

  mp3: "music",
  flac: "music",
  wav: "music",
  m4a: "music",
  aac: "music",
  ogg: "music",
  opus: "music",
  alac: "music",

  pdf: "documents",
  doc: "documents",
  docx: "documents",
  xls: "documents",
  xlsx: "documents",
  ppt: "documents",
  pptx: "documents",
  epub: "documents",
  txt: "documents",
  csv: "documents",
  md: "documents",
};

export function inferCategoryFromFileName(fileName: string): DownloadCategory {
  const cleaned = fileName.trim().toLowerCase();
  const dotIdx = cleaned.lastIndexOf(".");
  if (dotIdx === -1 || dotIdx === cleaned.length - 1) {
    return "other";
  }
  const ext = cleaned.slice(dotIdx + 1);
  return EXT_CATEGORY_MAP[ext] ?? "other";
}

export function bpsToMbpsString(bps: number | null | undefined): string {
  if (!bps || bps <= 0) return "";
  const mbps = bps / (1024 * 1024);
  return Number.isInteger(mbps) ? mbps.toString() : mbps.toFixed(1);
}

export function parseMbpsToBps(input: string): number | null {
  const cleaned = input.trim();
  if (!cleaned) return null;
  const val = Number.parseFloat(cleaned);
  if (!Number.isFinite(val) || val <= 0) return null;
  return Math.round(val * 1024 * 1024);
}

/**
 * Expands numeric `[01-20]` / `[1-010]` / `[1-10:2]` / `[10-01]` or same-case alphabetic
 * `[a-f]` / `[A-Z]` wildcard ranges across single or multi-line URLs.
 * Caps output at 1,000 unique items to match Rust backend.
 */
export function expandWildcardPatternClient(pattern: string): BatchPreviewItem[] {
  const MAX_ITEMS = 1000;
  const trimmed = pattern.trim();
  if (!trimmed) return [];

  const lines = trimmed
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => l.length > 0 && !l.startsWith("#"));

  const rangeRe = /\[(\d{1,9}-\d{1,9}(?::\d{1,6})?|[a-z]-[a-z]|[A-Z]-[A-Z])\]/g;
  const seen = new Set<string>();
  const results: BatchPreviewItem[] = [];

  for (const line of lines) {
    if (results.length >= MAX_ITEMS) break;

    const tokens: ({ kind: "lit"; val: string } | { kind: "choices"; vals: string[] })[] = [];
    let lastEnd = 0;
    let match: RegExpExecArray | null;
    rangeRe.lastIndex = 0;

    while ((match = rangeRe.exec(line)) !== null) {
      if (match.index > lastEnd) {
        tokens.push({ kind: "lit", val: line.slice(lastEnd, match.index) });
      }
      const inner = match[1];
      const [rangePart, stepPart] = inner.split(":");
      const [startRaw, endRaw] = rangePart.split("-");

      if (/^\d+$/.test(startRaw)) {
        const start = Number.parseInt(startRaw, 10);
        const end = Number.parseInt(endRaw, 10);
        const step = Math.max(1, stepPart ? Number.parseInt(stepPart, 10) : 1);
        const padWidth =
          (startRaw.length > 1 && startRaw.startsWith("0")) ||
          (endRaw.length > 1 && endRaw.startsWith("0"))
            ? Math.max(startRaw.length, endRaw.length)
            : 0;

        const vals: string[] = [];
        const ascending = start <= end;
        for (
          let n = start;
          (ascending ? n <= end : n >= end) && vals.length < MAX_ITEMS;
          n += ascending ? step : -step
        ) {
          vals.push(padWidth > 0 ? n.toString().padStart(padWidth, "0") : n.toString());
        }
        tokens.push({ kind: "choices", vals });
      } else {
        const startCode = startRaw.charCodeAt(0);
        const endCode = endRaw.charCodeAt(0);
        const vals: string[] = [];
        const ascending = startCode <= endCode;
        for (
          let code = startCode;
          ascending ? code <= endCode : code >= endCode;
          code += ascending ? 1 : -1
        ) {
          vals.push(String.fromCharCode(code));
        }
        tokens.push({ kind: "choices", vals });
      }

      lastEnd = match.index + match[0].length;
    }

    if (lastEnd < line.length) {
      tokens.push({ kind: "lit", val: line.slice(lastEnd) });
    }

    let expanded: string[] = [""];
    const limit = MAX_ITEMS - results.length;
    for (const tok of tokens) {
      if (tok.kind === "lit") {
        expanded = expanded.map((base) => base + tok.val);
      } else {
        const next: string[] = [];
        outer: for (const base of expanded) {
          for (const choice of tok.vals) {
            if (next.length >= limit) break outer;
            next.push(base + choice);
          }
        }
        expanded = next;
      }
    }

    for (const url of expanded) {
      if (results.length >= MAX_ITEMS) break;
      if (!/^https?:\/\//i.test(url) || seen.has(url)) continue;
      seen.add(url);
      const suggestedFileName = inferFileNameFromUrl(url);
      results.push({
        url,
        suggestedFileName,
        category: inferCategoryFromFileName(suggestedFileName),
      });
    }
  }

  return results;
}

export function filterTasks(
  tasks: DownloadTaskSnapshot[],
  options: {
    category: "all" | "active" | "completed" | DownloadCategory;
    queueId: string | null;
    searchQuery: string;
  }
): DownloadTaskSnapshot[] {
  const query = options.searchQuery.trim().toLowerCase();

  return tasks.filter((task) => {
    if (options.queueId && task.queueId !== options.queueId) {
      return false;
    }

    if (options.category === "active") {
      const isActive =
        task.status === "downloading" ||
        task.status === "probing" ||
        task.status === "merging_media" ||
        task.status === "verifying_checksum";
      if (!isActive) return false;
    } else if (options.category === "completed") {
      if (task.status !== "completed") return false;
    } else if (options.category !== "all") {
      if (task.category !== options.category) return false;
    }

    if (query) {
      const haystack = `${task.fileName} ${task.url} ${task.expectedChecksum ?? ""} ${
        task.computedChecksum ?? ""
      }`.toLowerCase();
      if (!haystack.includes(query)) return false;
    }

    return true;
  });
}

export function localizeDefaultQueueName(name: string, lang: "vi" | "en"): string {
  const trimmed = name.trim();
  if (trimmed === "Hàng đợi Chính" || trimmed === "Main Queue") {
    return lang === "en" ? "Main Queue" : "Hàng đợi Chính";
  }
  if (trimmed === "Tải đêm 00:00 - 06:00" || trimmed === "Night Queue 00:00 - 06:00") {
    return lang === "en" ? "Night Queue 00:00 - 06:00" : "Tải đêm 00:00 - 06:00";
  }
  if (trimmed === "Hàng đợi Đêm" || trimmed === "Night Queue") {
    return lang === "en" ? "Night Queue" : "Hàng đợi Đêm";
  }
  if (trimmed === "Hàng đợi Lập lịch" || trimmed === "Scheduled Queue") {
    return lang === "en" ? "Scheduled Queue" : "Hàng đợi Lập lịch";
  }
  return name;
}

export type TransferStreamMode = "hls" | "single" | "range";

/**
 * Classifies how a task transfers bytes so UI surfaces render accurate stream badges
 * (`HLS / Media`, `Single Stream`, or `Range`) even when `segments` is empty or the task failed at 0%.
 */
export function resolveTransferStreamMode(
  task: Pick<DownloadTaskSnapshot, "isMediaStream" | "resumable" | "maxConnections">
): TransferStreamMode {
  if (task.isMediaStream) {
    return "hls";
  }
  if (!task.resumable || task.maxConnections <= 1) {
    return "single";
  }
  return "range";
}
