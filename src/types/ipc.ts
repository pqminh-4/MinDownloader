// Shared IPC & Domain Contracts for Min Downloader (Frozen Contract v1.0)
// Matches src-tauri/src/models/mod.rs 1-to-1 via camelCase serde serialization.

export type TaskStatus =
  | "probing"
  | "queued"
  | "downloading"
  | "merging_media"
  | "verifying_checksum"
  | "paused"
  | "completed"
  | "failed";

export type DownloadCategory =
  | "compressed"
  | "programs"
  | "video"
  | "music"
  | "documents"
  | "other";

export type ChecksumAlgorithm =
  | "crc32"
  | "md5"
  | "sha1"
  | "sha256"
  | "sha512"
  | "blake3";

export type ProxyMode = "none" | "system" | "manual";
export type ProxyProtocol = "http" | "https" | "socks5";

export interface ProxySettings {
  mode: ProxyMode;
  protocol: ProxyProtocol;
  host: string;
  port: number;
  username: string | null;
  password: string | null;
  bypass: string[];
}

export type DuplicateUrlPolicy =
  | "auto_rename"
  | "prompt"
  | "overwrite"
  | "skip"
  | "resume_existing";

export type TaskPostAction =
  | "none"
  | "auto_extract"
  | "defender_scan"
  | "auto_extract_and_scan";

export interface BandwidthSchedule {
  enabled: boolean;
  startTime: string;
  stopTime: string;
  activeDays: number[];
  scheduledSpeedLimitBps: number | null;
}

export interface SiteRule {
  id: string;
  domainPattern: string;
  username: string | null;
  password: string | null;
  userAgent: string | null;
  customHeaders: Record<string, string> | null;
  maxConnections: number | null;
}

export interface PlaylistEntry {
  index: number;
  id: string;
  title: string;
  url: string;
  durationSeconds?: number | null;
  thumbnailUrl?: string | null;
}

export interface UpdateTaskPropertiesRequest {
  taskId: string;
  url?: string | null;
  fileName?: string | null;
  saveDir?: string | null;
  category?: DownloadCategory | null;
  maxConnections?: number | null;
  speedLimitBps?: number | null;
  referer?: string | null;
  userAgent?: string | null;
  cookies?: string | null;
  customHeaders?: Record<string, string> | null;
  checksumAlgo?: ChecksumAlgorithm | null;
  expectedChecksum?: string | null;
  postAction?: TaskPostAction | null;
}

export type SegmentState =
  | "idle"
  | "connecting"
  | "downloading"
  | "completed"
  | "retrying"
  | "failed";

export interface SegmentSnapshot {
  index: number;
  startByte: number;
  currentByte: number;
  endByte: number;
  speedBps: number;
  state: SegmentState;
  wasSplit: boolean;
}

export interface ConnectionLogEntry {
  timestampMs: number;
  segmentIndex: number;
  level: "info" | "warn" | "error";
  message: string;
}

export interface DownloadTaskSnapshot {
  id: string;
  url: string;
  finalUrl: string | null;
  fileName: string;
  saveDir: string;
  category: DownloadCategory;
  totalBytes: number | null;
  downloadedBytes: number;
  speedBps: number;
  etaSeconds: number | null;
  resumable: boolean;
  status: TaskStatus;
  queueId: string | null;
  activeConnections: number;
  maxConnections: number;
  segments: SegmentSnapshot[];
  speedLimitBps: number | null;
  checksumAlgo: ChecksumAlgorithm | null;
  expectedChecksum: string | null;
  computedChecksum: string | null;
  checksumVerified: boolean | null;
  isMediaStream: boolean;
  mediaFormatId: string | null;
  audioOnly?: boolean;
  embedSubtitles?: boolean;
  etag: string | null;
  lastModified: string | null;
  referer: string | null;
  userAgent: string | null;
  errorMessage: string | null;
  createdAtMs: number;
  completedAtMs: number | null;
  postAction?: TaskPostAction | null;
  avScanStatus?: string | null;
  extractedDir?: string | null;
  allowInsecureTls?: boolean;
}

export interface AddDownloadRequest {
  url: string;
  fileName?: string | null;
  saveDir?: string | null;
  category?: DownloadCategory | null;
  maxConnections?: number | null;
  startImmediately?: boolean | null;
  queueId?: string | null;
  speedLimitBps?: number | null;
  checksumAlgo?: ChecksumAlgorithm | null;
  expectedChecksum?: string | null;
  referer?: string | null;
  userAgent?: string | null;
  cookies?: string | null;
  customHeaders?: Record<string, string> | null;
  isMediaStream?: boolean | null;
  mediaFormatId?: string | null;
  audioOnly?: boolean | null;
  embedSubtitles?: boolean | null;
  selectedAudioTrackIds?: string[] | null;
  selectedSubtitleIds?: string[] | null;
  standaloneTrackMode?: "muxed" | "subtitle_only" | "audio_only" | null;
  outputContainer?: "mkv" | "mp4" | "m4a" | "mp3" | "srt" | null;
  embedChapters?: boolean | null;
  sniffedSubtitles?: SniffedSubtitleHint[] | null;
  postAction?: TaskPostAction | null;
  authUsername?: string | null;
  authPassword?: string | null;
  allowInsecureTls?: boolean | null;
  duplicateResolution?: "auto_rename" | "overwrite" | "resume_existing" | "skip" | null;
}

export interface ProbeUrlRequest {
  url: string;
  referer?: string | null;
  userAgent?: string | null;
  cookies?: string | null;
}

export interface ProbeUrlResult {
  url: string;
  finalUrl: string;
  suggestedFileName: string;
  contentType: string | null;
  totalBytes: number | null;
  resumable: boolean;
  category: DownloadCategory;
  defaultSaveDir: string;
  diskFreeBytes: number | null;
  etag: string | null;
  lastModified: string | null;
}

export interface BatchExpandRequest {
  pattern: string;
  referer?: string | null;
}

export interface BatchPreviewItem {
  url: string;
  suggestedFileName: string;
  category: DownloadCategory;
}

export interface MediaFormatOption {
  formatId: string;
  ext: string;
  resolution: string;
  fps: number | null;
  vcodec: string | null;
  acodec: string | null;
  filesizeApprox: number | null;
  isAudioOnly: boolean;
  hasAudio: boolean;
  hasVideo: boolean;
  label: string;
  streamUrl?: string | null;
}

export interface MediaAudioTrackOption {
  id: string;
  label: string;
  language: string | null;
  streamUrl: string;
  isDefault: boolean;
}

export interface MediaSubtitleTrackOption {
  id: string;
  label: string;
  language: string | null;
  url: string;
  format: string;
  isGeneratedBilingual?: boolean;
}

export interface MediaEpisodeChapter {
  number: number;
  title: string;
  startSeconds: number;
  durationSeconds: number;
}

export interface SniffedSubtitleHint {
  url: string;
  label?: string | null;
  lang?: string | null;
}

export interface MediaProbeResult {
  url: string;
  title: string;
  uploader: string | null;
  durationSeconds: number | null;
  thumbnailUrl: string | null;
  isPlaylist: boolean;
  playlistCount: number | null;
  formats: MediaFormatOption[];
  ytdlpAvailable: boolean;
  ffmpegAvailable: boolean;
  engineType?: "native_hls" | "ytdlp";
  masterUrl?: string | null;
  audioTracks?: MediaAudioTrackOption[];
  subtitleTracks?: MediaSubtitleTrackOption[];
  chapters?: MediaEpisodeChapter[];
  playlistEntries?: PlaylistEntry[];
  streamWarning?: string | null;
  streamDownloadable?: boolean | null;
}

export type PostQueueAction =
  | "none"
  | "notify"
  | "open_folder"
  | "sleep"
  | "shutdown";

export interface DownloadQueue {
  id: string;
  name: string;
  maxConcurrent: number;
  speedLimitBps: number | null;
  startTime: string | null; // "HH:MM"
  stopTime: string | null; // "HH:MM"
  activeDays: number[]; // 0=Sun..6=Sat
  enabledSchedule: boolean;
  postAction: PostQueueAction;
  isRunning: boolean;
  taskIds: string[];
}

export interface CategoryRule {
  category: DownloadCategory;
  extensions: string[];
  saveDir: string;
}

export interface AppSettings {
  language: "vi" | "en";
  theme: "dark" | "light" | "system";
  defaultSaveDir: string;
  defaultMaxConnections: number;
  minSplitSizeBytes: number;
  globalSpeedLimitBps: number | null;
  speedLimiterEnabled: boolean;
  clipboardMonitorEnabled: boolean;
  closeToTray: boolean;
  launchAtStartup: boolean;
  startMinimizedToTray: boolean;
  showMiniWidget: boolean;
  rpcPort: number;
  rpcToken: string;
  ffmpegPath: string | null;
  ytdlpPath: string | null;
  categoryRules: CategoryRule[];
  autoCaptureMinSizeBytes: number;
  autoCheckUpdates: boolean;
  skippedUpdateVersion: string | null;
  standaloneCaptureWindow: boolean;
  skipCaptureDialog: boolean;
  clipboardPopupEnabled: boolean;
  autoOpenTransferWindowManual: boolean;
  autoCloseTransferOnComplete: boolean;
  proxy: ProxySettings;
  maxRetries: number;
  retryBaseDelayMs: number;
  connectTimeoutSecs: number;
  readTimeoutSecs: number;
  duplicateUrlPolicy: DuplicateUrlPolicy;
  defaultUserAgent: string | null;
  allowInsecureTls: boolean;
  customCaCertPath: string | null;
  notificationsEnabled: boolean;
  completionSoundEnabled: boolean;
  bandwidthSchedule: BandwidthSchedule | null;
  siteRules: SiteRule[];
  autoExtractArchives: boolean;
  antivirusScanEnabled: boolean;
}

export interface TelemetryFrame {
  timestampMs: number;
  totalDownloadSpeedBps: number;
  activeTaskCount: number;
  tasks: DownloadTaskSnapshot[];
  recentLogs: Record<string, ConnectionLogEntry[]>;
}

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
  sniffedSubtitles?: SniffedSubtitleHint[] | null;
}

export type CaptureSource = "extension" | "clipboard" | "dropzone" | "manual";

export interface CaptureSessionSnapshot {
  captureId: string;
  source: CaptureSource;
  payload: ExtensionInterceptPayload;
  createdAtMs: number;
  initialError?: string | null;
}

export interface ChecksumVerifyResult {
  taskId: string;
  algorithm: ChecksumAlgorithm;
  computedChecksum: string;
  expectedChecksum: string | null;
  matched: boolean | null;
}

export interface BinaryToolStatus {
  ffmpegAvailable: boolean;
  ffmpegPath: string | null;
  ffmpegVersion: string | null;
  ytdlpAvailable: boolean;
  ytdlpPath: string | null;
  ytdlpVersion: string | null;
}

export interface RpcBridgeStatus {
  running: boolean;
  boundPort: number | null;
  configuredPort: number;
  error: string | null;
}

export interface NativeMessagingStatus {
  registered: boolean;
  hostName: string;
  chromiumManifestPath: string | null;
  firefoxManifestPath: string | null;
  allowedChromiumOrigins: string[];
  error: string | null;
}

export interface ExtensionPairRequestPayload {
  requestId: string;
  extensionOrigin: string;
  extensionId: string | null;
  browserName: string;
  expiresAtMs: number;
}

export interface PendingMainEventsPayload {
  focusTaskId: string | null;
  checkUpdateRequested: boolean;
  clipboardUrl: string | null;
  interceptPayload: ExtensionInterceptPayload | null;
  extensionPairRequest: ExtensionPairRequestPayload | null;
  powerCountdown: {
    action?: PostQueueAction;
    remainingSeconds?: number;
    cancelled?: boolean;
    active?: boolean;
    seconds?: number;
  } | null;
  updateAvailable: UpdateInfo | null;
}

export interface QueueCompletedPayload {
  queueId: string;
  queueName: string;
  postAction: PostQueueAction;
  completedCount: number;
}

export interface UpdateInfo {
  available: boolean;
  currentVersion: string;
  latestVersion: string | null;
  releaseNotes: string | null;
  publishedAt: string | null;
  releaseUrl: string;
  checkedAtMs: number;
}

export type UpdateProgressStage =
  | "idle"
  | "checking"
  | "downloading"
  | "verifying"
  | "pausing_tasks"
  | "installing"
  | "error";

export interface UpdateProgressEvent {
  stage: UpdateProgressStage;
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number;
  speedBps: number;
  message: string | null;
}

// Canonical Tauri Event Channels
export const IPC_EVENTS = {
  TELEMETRY: "min://telemetry",
  INTERCEPT_DOWNLOAD: "min://intercept-download",
  CLIPBOARD_URL: "min://clipboard-url",
  POWER_COUNTDOWN: "min://power-countdown",
  TASK_COMPLETED: "min://task-completed",
  SETTINGS_CHANGED: "min://settings-changed",
  QUEUE_COMPLETED: "min://queue-completed",
  UPDATE_AVAILABLE: "min://update-available",
  UPDATE_PROGRESS: "min://update-progress",
  CHECK_UPDATE_REQUESTED: "min://check-update-requested",
  FOCUS_TASK: "min://focus-task",
  EXTENSION_PAIR_REQUEST: "min://extension-pair-request",
} as const;

// Canonical Tauri Command Names
export const IPC_COMMANDS = {
  PROBE_URL: "probe_url",
  ADD_DOWNLOAD: "add_download",
  ADD_BATCH_DOWNLOADS: "add_batch_downloads",
  EXPAND_BATCH_PATTERN: "expand_batch_pattern",
  PAUSE_DOWNLOAD: "pause_download",
  RESUME_DOWNLOAD: "resume_download",
  PAUSE_ALL: "pause_all",
  RESUME_ALL: "resume_all",
  DELETE_DOWNLOAD: "delete_download",
  REFRESH_DOWNLOAD_URL: "refresh_download_url",
  SET_TASK_SPEED_LIMIT: "set_task_speed_limit",
  VERIFY_TASK_CHECKSUM: "verify_task_checksum",
  LIST_DOWNLOADS: "list_downloads",
  GET_TASK_LOGS: "get_task_logs",
  OPEN_TASK_FILE: "open_task_file",
  OPEN_TASK_FOLDER: "open_task_folder",
  PROBE_MEDIA_URL: "probe_media_url",
  GET_BINARY_TOOLS_STATUS: "get_binary_tools_status",
  INSTALL_YTDLP: "install_ytdlp",
  UPDATE_YTDLP: "update_ytdlp",
  INSTALL_FFMPEG: "install_ffmpeg",
  UPDATE_TASK_PROPERTIES: "update_task_properties",
  ASSIGN_TASK_TO_QUEUE: "assign_task_to_queue",
  SET_TASK_MAX_CONNECTIONS: "set_task_max_connections",
  CLEAR_COMPLETED_TASKS: "clear_completed_tasks",
  RETRY_FAILED_DOWNLOADS: "retry_failed_downloads",
  CLEANUP_ORPHAN_TEMP_FILES: "cleanup_orphan_temp_files",
  IMPORT_LINKS_FROM_FILE: "import_links_from_file",
  EXPORT_TASKS_TO_FILE: "export_tasks_to_file",
  BACKUP_DATABASE: "backup_database",
  VACUUM_DATABASE: "vacuum_database",
  LIST_QUEUES: "list_queues",
  SAVE_QUEUE: "save_queue",
  DELETE_QUEUE: "delete_queue",
  START_QUEUE: "start_queue",
  STOP_QUEUE: "stop_queue",
  CANCEL_POWER_ACTION: "cancel_power_action",
  GET_SETTINGS: "get_settings",
  UPDATE_SETTINGS: "update_settings",
  GET_RPC_BRIDGE_STATUS: "get_rpc_bridge_status",
  GET_EXTENSION_INSTALL_DIR: "get_extension_install_dir",
  GET_NATIVE_MESSAGING_STATUS: "get_native_messaging_status",
  REGISTER_NATIVE_MESSAGING_HOST: "register_native_messaging_host",
  APPROVE_EXTENSION_PAIRING: "approve_extension_pairing",
  REJECT_EXTENSION_PAIRING: "reject_extension_pairing",
  TOGGLE_MINI_WIDGET: "toggle_mini_widget",
  CONSUME_PENDING_MAIN_EVENTS: "consume_pending_main_events",
  OPEN_TRANSFER_WINDOW: "open_transfer_window",
  GET_CAPTURE_SESSION: "get_capture_session",
  DISMISS_CAPTURE_SESSION: "dismiss_capture_session",
  PROMOTE_CAPTURE_TO_TRANSFER: "promote_capture_to_transfer",
  CAPTURE_EXTERNAL_URL: "capture_external_url",
  REVEAL_MAIN_WINDOW: "reveal_main_window_cmd",
  CHECK_FOR_UPDATE: "check_for_update",
  INSTALL_AVAILABLE_UPDATE: "install_available_update",
  SKIP_UPDATE_VERSION: "skip_update_version",
  OPEN_RELEASE_PAGE: "open_release_page",
} as const;
