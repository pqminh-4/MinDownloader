import type { ExtensionLanguage } from "./types";

export interface I18nStrings {
  appName: string;
  bridgeConnected: string;
  bridgeOffline: string;
  bridgeOfflineHint: string;
  bridgeAuthError: string;
  bridgeAuthErrorHint: string;
  autoCaptureTitle: string;
  autoCaptureHint: string;
  muteDomainTitle: string;
  muteDomainUnavailable: string;
  quickUrlPlaceholder: string;
  quickUrlSubmit: string;
  batchScanBtn: string;
  batchScanTooltip: string;
  streamsSectionTitle: string;
  streamsEmpty: string;
  streamGrabBtn: string;
  streamSentBtn: string;
  tasksSectionTitle: string;
  tasksEmpty: string;
  resumeAll: string;
  pauseAll: string;
  settingsSummary: string;
  portLabel: string;
  tokenLabel: string;
  tokenPlaceholder: string;
  minSizeLabel: string;
  videoPillToggleLabel: string;
  saveSettingsBtn: string;
  pingSuccessToast: string;
  pingFailToast: string;
  pingAuthFailToast: string;
  invalidUrlToast: string;
  actionPause: string;
  actionResume: string;
  actionCancel: string;
  actionOpenFolder: string;
  capturedCountLabel: string;
  themeToggleTooltip: string;
  ctxDownloadLink: string;
  ctxDownloadBatch: string;
  pillDownloadVideo: string;
  pillSelectQuality: string;
  pillMuteDomain: string;
  pillHideNow: string;
  toastSentSingle: string;
  toastSentBatch: string;
  toastDesktopOffline: string;
  toastAuthFailed: string;
  toastNoLinksFound: string;
  toastDomainMuted: string;
  clearStreamsBtn: string;
  batchPickerTitle: string;
  batchFilterPlaceholder: string;
  batchSelectAll: string;
  batchSelectNone: string;
  batchSendSelected: string;
  batchCloseBtn: string;
  customAllowLabel: string;
  customDenyLabel: string;
  tabTransfers: string;
  tabMedia: string;
  tabSettings: string;
  openDesktopTooltip: string;
  videoPillHint: string;
  altBypassPillLabel: string;
  altBypassPillTooltip: string;
}

export const STRINGS: Record<ExtensionLanguage, I18nStrings> = {
  vi: {
    appName: "Min Downloader",
    bridgeConnected: "Đã kết nối",
    bridgeOffline: "Desktop đang tắt",
    bridgeOfflineHint: "Tải xuống tự động chuyển về trình duyệt gốc",
    bridgeAuthError: "Cần ghép đôi X-Min-Token",
    bridgeAuthErrorHint: "Chép X-Min-Token từ Cài đặt → Extension Hub trên Desktop rồi dán bên dưới",
    autoCaptureTitle: "Tự bắt tải xuống",
    autoCaptureHint: "Giữ phím Alt để bỏ qua (Alt-Bypass)",
    muteDomainTitle: "Tắt trên tên miền này",
    muteDomainUnavailable: "Trang hệ thống trình duyệt",
    quickUrlPlaceholder: "Dán URL tệp hoặc video (YouTube, HLS, ISO...)",
    quickUrlSubmit: "Tải ngay",
    batchScanBtn: "Batch",
    batchScanTooltip: "Tải tất cả liên kết trên trang hiện tại",
    streamsSectionTitle: "Luồng Video / Audio trên tab",
    streamsEmpty: "Chưa phát hiện luồng HLS / DASH / MP4 trên tab này",
    streamGrabBtn: "Tải",
    streamSentBtn: "Đã gửi ✓",
    tasksSectionTitle: "Tác vụ đang chạy",
    tasksEmpty: "Không có tác vụ đang tải trên Desktop",
    resumeAll: "Tiếp tục tất cả",
    pauseAll: "Tạm dừng tất cả",
    settingsSummary: "Cấu hình kết nối Local Bridge",
    portLabel: "Cổng RPC",
    tokenLabel: "Mã X-Min-Token",
    tokenPlaceholder: "Dán X-Min-Token từ Cài đặt Desktop...",
    minSizeLabel: "Kích thước bắt tối thiểu (MB)",
    videoPillToggleLabel: "Hiện nút Tải Video nổi trên trình phát",
    saveSettingsBtn: "Lưu & Kiểm tra kết nối",
    pingSuccessToast: "Đã lưu · Kết nối Desktop thành công ✓",
    pingFailToast: "Đã lưu · Không tìm thấy Min Downloader Desktop",
    pingAuthFailToast: "Sai mã X-Min-Token (HTTP 401) — hãy chép lại từ Cài đặt Desktop",
    invalidUrlToast: "URL phải bắt đầu bằng http:// hoặc https://",
    actionPause: "Tạm dừng",
    actionResume: "Tiếp tục",
    actionCancel: "Xóa khỏi hàng đợi",
    actionOpenFolder: "Mở thư mục",
    capturedCountLabel: "Đã bắt",
    themeToggleTooltip: "Chuyển giao diện Sáng / Tối",
    ctxDownloadLink: "Tải liên kết bằng Min Downloader",
    ctxDownloadBatch: "Tải tất cả liên kết trên trang (Min Batch)",
    pillDownloadVideo: "Tải Video · Min Downloader",
    pillSelectQuality: "Chọn luồng phát hiện trên trang",
    pillMuteDomain: "Tắt trên",
    pillHideNow: "Ẩn nút này",
    toastSentSingle: "Đã gửi sang Min Downloader ✓",
    toastSentBatch: "Đã gửi {count} liên kết sang Min Downloader ✓",
    toastDesktopOffline: "Min Downloader Desktop đang tắt — hãy mở ứng dụng",
    toastAuthFailed: "Sai mã X-Min-Token — mở Popup tiện ích để dán mã từ Desktop",
    toastNoLinksFound: "Không tìm thấy liên kết tải hợp lệ trên trang",
    toastDomainMuted: "Đã tắt tự động bắt trên {domain}",
    clearStreamsBtn: "Xóa",
    batchPickerTitle: "Chọn liên kết cần tải",
    batchFilterPlaceholder: "Lọc theo tên tệp hoặc đuôi (.zip, .mp4)...",
    batchSelectAll: "Chọn hết",
    batchSelectNone: "Bỏ chọn",
    batchSendSelected: "Tải ({count})",
    batchCloseBtn: "Đóng",
    customAllowLabel: "Đuôi tệp bổ sung (cách nhau dấu phẩy)",
    customDenyLabel: "Đuôi tệp bỏ qua (cách nhau dấu phẩy)",
    tabTransfers: "Đang tải",
    tabMedia: "Bắt Media",
    tabSettings: "Cài đặt",
    openDesktopTooltip: "Mở cửa sổ Min Downloader Desktop",
    videoPillHint: "Hiện thanh nổi Aether Studio trên trình phát web",
    altBypassPillLabel: "Alt-Bypass bật",
    altBypassPillTooltip: "Giữ phím Alt khi nhấp vào liên kết để tải bằng trình duyệt gốc",
  },
  en: {
    appName: "Min Downloader",
    bridgeConnected: "Connected",
    bridgeOffline: "Desktop Offline",
    bridgeOfflineHint: "Downloads gracefully fall back to browser",
    bridgeAuthError: "Pairing Required (X-Min-Token)",
    bridgeAuthErrorHint: "Copy X-Min-Token from Desktop Settings → Extension Hub and paste below",
    autoCaptureTitle: "Auto-capture downloads",
    autoCaptureHint: "Hold Alt to bypass (Alt-Bypass)",
    muteDomainTitle: "Mute current domain",
    muteDomainUnavailable: "Internal browser page",
    quickUrlPlaceholder: "Paste file or video URL (YouTube, HLS, ISO...)",
    quickUrlSubmit: "Download",
    batchScanBtn: "Batch",
    batchScanTooltip: "Download all links on current page",
    streamsSectionTitle: "Detected Media Streams",
    streamsEmpty: "No HLS / DASH / MP4 streams detected on this tab",
    streamGrabBtn: "Grab",
    streamSentBtn: "Sent ✓",
    tasksSectionTitle: "Active Desktop Tasks",
    tasksEmpty: "No active downloads in Min Downloader Desktop",
    resumeAll: "Resume all",
    pauseAll: "Pause all",
    settingsSummary: "Local Bridge Configuration",
    portLabel: "RPC Port",
    tokenLabel: "X-Min-Token",
    tokenPlaceholder: "Paste X-Min-Token from Desktop Settings...",
    minSizeLabel: "Minimum capture size (MB)",
    videoPillToggleLabel: "Show floating Video Download pill",
    saveSettingsBtn: "Save & Test Connection",
    pingSuccessToast: "Saved · Desktop Bridge online ✓",
    pingFailToast: "Saved · Min Downloader Desktop is offline",
    pingAuthFailToast: "Invalid X-Min-Token (HTTP 401) — copy it from Desktop Settings",
    invalidUrlToast: "URL must start with http:// or https://",
    actionPause: "Pause",
    actionResume: "Resume",
    actionCancel: "Remove from queue",
    actionOpenFolder: "Open folder",
    capturedCountLabel: "Captured",
    themeToggleTooltip: "Toggle Dark / Light theme",
    ctxDownloadLink: "Download with Min Downloader",
    ctxDownloadBatch: "Download all links on page (Min Batch)",
    pillDownloadVideo: "Download Video · Min Downloader",
    pillSelectQuality: "Select detected media stream",
    pillMuteDomain: "Mute on",
    pillHideNow: "Hide pill",
    toastSentSingle: "Sent to Min Downloader ✓",
    toastSentBatch: "Sent {count} links to Min Downloader ✓",
    toastDesktopOffline: "Min Downloader Desktop is offline — launch app first",
    toastAuthFailed: "Invalid X-Min-Token — open the extension popup to paste token from Desktop",
    toastNoLinksFound: "No downloadable links found on this page",
    toastDomainMuted: "Muted Min Downloader on {domain}",
    clearStreamsBtn: "Clear",
    batchPickerTitle: "Select links to download",
    batchFilterPlaceholder: "Filter by filename or ext (.zip, .mp4)...",
    batchSelectAll: "All",
    batchSelectNone: "None",
    batchSendSelected: "Download ({count})",
    batchCloseBtn: "Close",
    customAllowLabel: "Extra extensions to capture (comma-separated)",
    customDenyLabel: "Extensions to ignore (comma-separated)",
    tabTransfers: "Active",
    tabMedia: "Media Grab",
    tabSettings: "Settings",
    openDesktopTooltip: "Focus Min Downloader Desktop",
    videoPillHint: "Show floating Aether Studio pill over web video players",
    altBypassPillLabel: "Alt-Bypass On",
    altBypassPillTooltip: "Hold Alt while clicking a link to fall back to the browser downloader",
  },
};

export function t(lang: ExtensionLanguage): I18nStrings {
  return STRINGS[lang] ?? STRINGS.vi;
}

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined || !Number.isFinite(bytes) || bytes < 0) {
    return "—";
  }
  if (bytes === 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let idx = 0;
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024;
    idx++;
  }
  const decimals = idx === 0 ? 0 : value >= 100 ? 0 : 1;
  return `${value.toFixed(decimals)} ${units[idx]}`;
}

export function formatSpeed(bps: number | null | undefined): string {
  if (!bps || !Number.isFinite(bps) || bps <= 0) {
    return "0.0 KB/s";
  }
  return `${formatBytes(bps)}/s`;
}
