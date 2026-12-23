//! Application messages, signals, navigation enums, and multi-window roles.

use std::path::PathBuf;
use std::time::Instant;

use iced::window;
use min_core::models::{
    AppSettings, BatchPreviewItem, BinaryToolStatus, ChecksumAlgorithm, ChecksumVerifyResult,
    DownloadCategory, DownloadQueue, DownloadTaskSnapshot, DuplicateUrlPolicy, MediaProbeResult,
    PostQueueAction, ProbeUrlResult, ProxyMode, ProxyProtocol, TaskPostAction, TelemetryFrame,
    UpdateInfo, UpdateProgressEvent,
};
use min_core::runtime::CapturedEventEnvelope;
use min_core::scheduler::{PowerCountdownPayload, QueueCompletedPayload};
use minstudio_ui::{BackdropBlurMode, BackdropStatus, GlassSettings, ThemeMode};

use crate::tray::TrayAction;

#[derive(Debug, Clone)]
pub enum AppSignal {
    Telemetry(TelemetryFrame),
    Intercepted(Box<CapturedEventEnvelope>),
    InterceptBatch { added: usize, skipped: usize },
    ShowMainWindow,
    TaskCompleted { file_name: String },
    PowerCountdown(PowerCountdownPayload),
    QueueCompleted(QueueCompletedPayload),
    UpdateAvailable(UpdateInfo),
    UpdateProgress(UpdateProgressEvent),
    SettingsChanged(Box<AppSettings>),
    Tray(TrayAction),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowRole {
    Main,
    Capture(String),
    Transfer(String),
    Dropzone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterView {
    All,
    Active,
    Completed,
    MediaGrabber,
    Batch,
    Queues,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusFilter {
    All,
    Downloading,
    Paused,
    Queued,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Created,
    Name,
    Size,
    Progress,
    Speed,
    Status,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Engine,
    Categories,
    Media,
    Extension,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaFormatFilter {
    All,
    Video,
    Audio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureMode {
    Direct,
    Media,
}

#[derive(Debug, Clone)]
pub enum Message {
    // Window & Daemon lifecycle
    WindowOpened(window::Id),
    WindowCloseRequested(window::Id),
    WindowClosed(window::Id),
    DragWindow(window::Id),
    MinimizeWindow(window::Id),
    ToggleMaximize(window::Id),
    BackdropApplied(window::Id, BackdropStatus),
    TaskbarSynced,
    ShowOrFocusMainWindow,
    ToggleMiniDropzone,
    OpenTransferWindow(String),
    ToggleTransferPin(window::Id),
    TransferToggleLogs(window::Id),
    TransferSetSpeedLimit(String, Option<u64>),
    TransferToggleAutoOpenFile(window::Id),
    TransferToggleAutoOpenFolder(window::Id),
    TransferToggleAutoClose(window::Id),
    RequestFullExit,
    ShutdownCompleted,

    // Theme & Glass Optics
    SetThemeMode(ThemeMode),
    ApplyGlassSettings(GlassSettings),
    SetBackdropFrost(f32),
    SetMenuExpandedFrost(f32),
    SetBackdropBlurMode(BackdropBlurMode),
    DockHover(bool),
    ToggleDockPin,
    DockAnimTick(Instant),
    CursorMoved(window::Id, [f32; 2]),
    WindowResized(window::Id, f32, f32),
    ToggleLanguage,

    // Navigation, Search, Filtering, Sorting & Multi-Select
    SelectFilter(FilterView),
    SetStatusFilter(StatusFilter),
    SetCategoryFilter(Option<DownloadCategory>),
    CycleSortColumn,
    ToggleSortAsc,
    OpenMediaFromHeader,
    SearchChanged(String),
    ToggleTaskChecked(String),
    SelectAllVisible,
    ClearSelection,
    BulkPauseSelected,
    BulkResumeSelected,
    BulkRequestDeleteSelected,

    // Keyboard Shortcuts & Drag-and-Drop
    KeyShortcut(ShortcutAction),
    FileHovered(window::Id),
    FilesHoveredLeft(window::Id),
    FileDropped(window::Id, PathBuf),
    DropzonePasteClipboard,

    // Inline Command Bar Quick Probe & Add
    UrlInputChanged(String),
    PasteUrlFromClipboard,
    ProbeUrl,
    ProbeCompleted(Result<ProbeUrlResult, String>),
    DismissProbe,
    QuickAddDownload,
    DownloadAdded(Result<DownloadTaskSnapshot, String>, bool),

    // Full Add Download / Edit Properties Modal (Tier 1)
    OpenAddDownloadModal(Option<String>),
    OpenEditPropertiesModal(String),
    CloseAddDownloadModal,
    AddFormUrlChanged(String),
    AddFormProbe,
    AddFormProbeDone(Result<ProbeUrlResult, String>),
    AddFormFileNameChanged(String),
    AddFormPickDir,
    AddFormDirPicked(Option<String>),
    AddFormSetConnections(u16),
    AddFormSpeedLimitChanged(String),
    AddFormSelectQueue(Option<String>),
    AddFormToggleStartNow,
    AddFormToggleAdvanced,
    AddFormRefererChanged(String),
    AddFormUserAgentChanged(String),
    AddFormCookiesChanged(String),
    AddFormAuthUserChanged(String),
    AddFormAuthPassChanged(String),
    AddFormChecksumChanged(String),
    AddFormChecksumAlgoChanged(ChecksumAlgorithm),
    AddFormPostActionChanged(TaskPostAction),
    AddFormSubmit,

    // Task & Queue Actions
    SelectTask(String),
    ToggleInspector,
    SetInspectorLogsTab(bool),
    OpenContextMenu(String),
    CloseContextMenu,
    PauseTask(String),
    ResumeTask(String),
    RequestDeleteTask(String),
    ToggleDeleteFilesFromDisk,
    ConfirmDelete,
    CancelDelete,
    RefreshTaskUrl(String),
    OpenTaskFile(String),
    OpenTaskFolder(String),
    CopyTaskUrl(String),
    ScanTaskDefender(String),
    ExtractTaskZip(String),
    PauseAll,
    ResumeAll,
    RetryFailed,
    ClearCompleted,
    CycleSpeedLimit,
    ActionDone(Result<String, String>),

    // Checksum Verification Modal (Tier 2)
    OpenChecksumModal(String),
    CloseChecksumModal,
    ChecksumAlgoSelected(ChecksumAlgorithm),
    ChecksumExpectedChanged(String),
    RunChecksumVerify,
    ChecksumVerified(Result<ChecksumVerifyResult, String>),
    CopyComputedChecksum,

    // Media Grabber Studio (Tier 1)
    MediaUrlChanged(String),
    MediaPasteUrl,
    MediaRefererChanged(String),
    MediaCookiesChanged(String),
    MediaToggleAuthDrawer,
    MediaAnalyze,
    MediaAnalyzed(Result<MediaProbeResult, String>),
    MediaSetFormatFilter(MediaFormatFilter),
    MediaSelectFormat(String),
    MediaTogglePlaylistItem(usize),
    MediaSelectAllPlaylist(bool),
    MediaToggleAudioTrack(String),
    MediaToggleSubtitleTrack(String),
    MediaSetStandaloneMode(String),
    MediaSetContainer(String),
    MediaToggleChapters,
    MediaPickSaveDir,
    MediaSaveDirPicked(Option<String>),
    MediaStartDownload,
    RefreshBinaryToolsStatus,
    BinaryToolsStatusLoaded(BinaryToolStatus),
    InstallYtDlp,
    UpdateYtDlp,
    InstallFfmpeg,
    BinaryInstallDone(Result<BinaryToolStatus, String>),

    // Batch Download & Import/Export (Tier 2)
    BatchPatternChanged(String),
    BatchRefererChanged(String),
    BatchCookiesChanged(String),
    BatchExpandPreview,
    BatchPreviewReady(Result<Vec<BatchPreviewItem>, String>),
    BatchToggleItem(usize),
    BatchSelectAll(bool),
    BatchToggleStartNow,
    BatchPickDir,
    BatchDirPicked(Option<String>),
    BatchSubmitSelected,
    ImportLinksPickFile,
    ImportLinksFilePicked(Option<(String, String)>),
    ExportLinks(String),
    ExportLinksDone(Result<String, String>),

    // Queue Manager & Scheduler (Tier 2)
    RefreshQueues,
    QueuesLoaded(Result<Vec<DownloadQueue>, String>),
    SelectQueueForEdit(String),
    CreateNewQueue,
    QueueNameChanged(String),
    QueueMaxConcurrentChanged(u16),
    QueueSpeedLimitChanged(String),
    QueueToggleSchedule,
    QueueStartTimeChanged(String),
    QueueStopTimeChanged(String),
    QueueToggleDay(u8),
    QueuePostActionChanged(PostQueueAction),
    SaveQueue,
    DeleteQueue(String),
    StartQueue(String),
    StopQueue(String),
    MoveQueueTask(String, usize, bool),
    CancelPowerCountdown,

    // Command Palette (Ctrl+K) (Tier 2)
    ToggleCommandPalette,
    CommandPaletteQueryChanged(String),
    CommandPaletteMove(isize),
    CommandPaletteExecute,
    CommandPaletteRunIndex(usize),

    // Standalone / In-App Capture Window (Tier 1 + Tier 3)
    CaptureSwitchMode(String, CaptureMode),
    CaptureProbeDone(String, Result<ProbeUrlResult, String>),
    CaptureMediaProbeDone(String, Result<MediaProbeResult, String>),
    CaptureFileNameChanged(String, String),
    CapturePickDir(String),
    CaptureDirPicked(String, Option<String>),
    CaptureSetConnections(String, u16),
    CaptureSelectFormat(String, String),
    CaptureStart(String, bool),
    CaptureDismiss(String),

    // Comprehensive 5-Section Settings (Tier 1 + Tier 2)
    SelectSettingsTab(SettingsTab),
    PickSaveDir,
    SaveDirPicked(Option<String>),
    CycleDefaultConnections,
    SettingsMinSplitMbChanged(String),
    SettingsAutoCaptureMbChanged(String),
    SettingsMaxRetriesChanged(String),
    SettingsConnectTimeoutChanged(String),
    SettingsReadTimeoutChanged(String),
    SettingsCycleDuplicatePolicy,
    SettingsDefaultUaChanged(String),
    SettingsToggleInsecureTls,
    SettingsGlobalLimitChanged(String),
    SettingsToggleSpeedLimiter,
    SettingsToggleBwSchedule,
    SettingsBwStartChanged(String),
    SettingsBwStopChanged(String),
    SettingsBwLimitChanged(String),
    SettingsBwToggleDay(u8),
    SettingsProxyModeChanged(ProxyMode),
    SettingsProxyProtocolChanged(ProxyProtocol),
    SettingsProxyHostChanged(String),
    SettingsProxyPortChanged(String),
    SettingsProxyUserChanged(String),
    SettingsProxyPassChanged(String),
    SettingsProxyBypassChanged(String),
    SettingsCatExtChanged(DownloadCategory, String),
    SettingsCatPickDir(DownloadCategory),
    SettingsCatDirPicked(DownloadCategory, Option<String>),
    SettingsRpcPortChanged(String),
    CopyRpcToken,
    RegenerateRpcToken,
    OpenExtensionFolder,
    SettingsToggleClipboardMonitor,
    SettingsToggleClipboardPopup,
    SettingsToggleSkipCaptureDialog,
    SettingsToggleStandaloneCapture,
    SettingsToggleAutoOpenTransfer,
    SettingsToggleAutoCloseTransfer,
    SettingsToggleCloseToTray,
    SettingsToggleLaunchStartup,
    SettingsToggleStartMinimized,
    SettingsToggleShowMiniWidget,
    SettingsToggleAutoCheckUpdates,
    SettingsToggleNotifications,
    SettingsToggleSound,
    SettingsTestNotification,
    SettingsToggleAutoExtract,
    SettingsToggleDefenderScan,
    SettingsBackupDb,
    SettingsBackupDbPicked(Option<PathBuf>),
    SettingsVacuumDb,
    SettingsCleanupOrphans,
    SiteRuleDomainChanged(String),
    SiteRuleUserChanged(String),
    SiteRulePassChanged(String),
    SiteRuleAdd,
    SiteRuleDelete(String),
    SaveSettings,
    SettingsSaved(Result<AppSettings, String>),

    // Ed25519 Auto-Updater + Modal (Tier 2)
    OpenUpdateModal,
    CloseUpdateModal,
    CheckForUpdate { manual: bool },
    UpdateChecked(Result<UpdateInfo, String>, bool),
    SkipUpdateVersion,
    OpenReleasePage,
    InstallUpdate,
    UpdateInstallFinished(Result<(), String>),

    // Core / Tray / Toast ticks
    CoreEvent(AppSignal),
    ToastTick,
    DismissToast(u64),
    NoOp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    CommandPalette,
    NewDownload,
    MediaGrabber,
    BatchDownload,
    Queues,
    Settings,
    FocusSearch,
    SelectAll,
    TogglePauseSelected,
    OpenSelected,
    DeleteSelected,
    Escape,
}

#[allow(dead_code)]
pub fn next_duplicate_policy(p: DuplicateUrlPolicy) -> DuplicateUrlPolicy {
    match p {
        DuplicateUrlPolicy::AutoRename => DuplicateUrlPolicy::Skip,
        DuplicateUrlPolicy::Skip => DuplicateUrlPolicy::ResumeExisting,
        DuplicateUrlPolicy::ResumeExisting => DuplicateUrlPolicy::Overwrite,
        DuplicateUrlPolicy::Overwrite => DuplicateUrlPolicy::Prompt,
        DuplicateUrlPolicy::Prompt => DuplicateUrlPolicy::AutoRename,
    }
}
