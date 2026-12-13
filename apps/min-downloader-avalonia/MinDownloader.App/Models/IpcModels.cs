using System.Text.Json;
using System.Text.Json.Serialization;

namespace MinDownloader.App.Models;

public static class MinJson
{
    public static readonly JsonSerializerOptions Options = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        PropertyNameCaseInsensitive = true,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull
    };
}

public static class CoreEvents
{
    public const string Telemetry = "min://telemetry";
    public const string InterceptDownload = "min://intercept-download";
    public const string ClipboardUrl = "min://clipboard-url";
    public const string PowerCountdown = "min://power-countdown";
    public const string TaskCompleted = "min://task-completed";
    public const string SettingsChanged = "min://settings-changed";
    public const string QueueCompleted = "min://queue-completed";
    public const string UpdateAvailable = "min://update-available";
    public const string UpdateProgress = "min://update-progress";
    public const string CheckUpdateRequested = "min://check-update-requested";
    public const string FocusTask = "min://focus-task";
}

public sealed record SegmentSnapshot
{
    public ushort Index { get; init; }
    public ulong StartByte { get; init; }
    public ulong CurrentByte { get; init; }
    public ulong EndByte { get; init; }
    public ulong SpeedBps { get; init; }
    public string State { get; init; } = "idle";
    public bool WasSplit { get; init; }
}

public sealed record ConnectionLogEntry
{
    public long TimestampMs { get; init; }
    public ushort SegmentIndex { get; init; }
    public string Level { get; init; } = "info";
    public string Message { get; init; } = string.Empty;
}

public sealed record DownloadTaskSnapshot
{
    public string Id { get; init; } = string.Empty;
    public string Url { get; init; } = string.Empty;
    public string? FinalUrl { get; init; }
    public string FileName { get; init; } = string.Empty;
    public string SaveDir { get; init; } = string.Empty;
    public string Category { get; init; } = "other";
    public ulong? TotalBytes { get; init; }
    public ulong DownloadedBytes { get; init; }
    public ulong SpeedBps { get; init; }
    public ulong? EtaSeconds { get; init; }
    public bool Resumable { get; init; }
    public string Status { get; init; } = "queued";
    public string? QueueId { get; init; }
    public ushort ActiveConnections { get; init; }
    public ushort MaxConnections { get; init; }
    public List<SegmentSnapshot> Segments { get; init; } = [];
    public ulong? SpeedLimitBps { get; init; }
    public string? ChecksumAlgo { get; init; }
    public string? ExpectedChecksum { get; init; }
    public string? ComputedChecksum { get; init; }
    public bool? ChecksumVerified { get; init; }
    public bool IsMediaStream { get; init; }
    public string? MediaFormatId { get; init; }
    public bool AudioOnly { get; init; }
    public bool EmbedSubtitles { get; init; }
    public string? Etag { get; init; }
    public string? LastModified { get; init; }
    public string? Referer { get; init; }
    public string? UserAgent { get; init; }
    public string? ErrorMessage { get; init; }
    public long CreatedAtMs { get; init; }
    public long? CompletedAtMs { get; init; }
    public string? PostAction { get; init; }
    public string? AvScanStatus { get; init; }
    public string? ExtractedDir { get; init; }
}

public sealed record TelemetryFrame
{
    public long TimestampMs { get; init; }
    public ulong TotalDownloadSpeedBps { get; init; }
    public int ActiveTaskCount { get; init; }
    public List<DownloadTaskSnapshot> Tasks { get; init; } = [];
    public Dictionary<string, List<ConnectionLogEntry>> RecentLogs { get; init; } = [];
}

public sealed record AddDownloadRequest
{
    public string Url { get; init; } = string.Empty;
    public string? FileName { get; init; }
    public string? SaveDir { get; init; }
    public string? Category { get; init; }
    public ushort? MaxConnections { get; init; }
    public bool? StartImmediately { get; init; }
    public string? QueueId { get; init; }
    public ulong? SpeedLimitBps { get; init; }
    public string? ChecksumAlgo { get; init; }
    public string? ExpectedChecksum { get; init; }
    public string? Referer { get; init; }
    public string? UserAgent { get; init; }
    public string? Cookies { get; init; }
    public Dictionary<string, string>? CustomHeaders { get; init; }
    public bool? IsMediaStream { get; init; }
    public string? MediaFormatId { get; init; }
    public bool? AudioOnly { get; init; }
    public bool? EmbedSubtitles { get; init; }
    public List<string>? SelectedAudioTrackIds { get; init; }
    public List<string>? SelectedSubtitleIds { get; init; }
    public string? StandaloneTrackMode { get; init; }
    public string? OutputContainer { get; init; }
    public bool? EmbedChapters { get; init; }
    public List<SniffedSubtitleHint>? SniffedSubtitles { get; init; }
    public string? PostAction { get; init; }
    public string? AuthUsername { get; init; }
    public string? AuthPassword { get; init; }
    public bool? AllowInsecureTls { get; init; }
}

public sealed record UpdateTaskPropertiesRequest
{
    public string TaskId { get; init; } = string.Empty;
    public string? Url { get; init; }
    public string? FileName { get; init; }
    public string? SaveDir { get; init; }
    public string? Category { get; init; }
    public ushort? MaxConnections { get; init; }
    public ulong? SpeedLimitBps { get; init; }
    public string? Referer { get; init; }
    public string? UserAgent { get; init; }
    public string? Cookies { get; init; }
    public Dictionary<string, string>? CustomHeaders { get; init; }
    public string? ChecksumAlgo { get; init; }
    public string? ExpectedChecksum { get; init; }
    public string? PostAction { get; init; }
}

public sealed record ProbeUrlRequest
{
    public string Url { get; init; } = string.Empty;
    public string? Referer { get; init; }
    public string? UserAgent { get; init; }
    public string? Cookies { get; init; }
}

public sealed record ProbeUrlResult
{
    public string Url { get; init; } = string.Empty;
    public string FinalUrl { get; init; } = string.Empty;
    public string SuggestedFileName { get; init; } = string.Empty;
    public string? ContentType { get; init; }
    public ulong? TotalBytes { get; init; }
    public bool Resumable { get; init; }
    public string Category { get; init; } = "other";
    public string DefaultSaveDir { get; init; } = string.Empty;
    public ulong? DiskFreeBytes { get; init; }
    public string? Etag { get; init; }
    public string? LastModified { get; init; }
}

public sealed record BatchExpandRequest
{
    public string Pattern { get; init; } = string.Empty;
    public string? Referer { get; init; }
}

public sealed record BatchPreviewItem
{
    public string Url { get; init; } = string.Empty;
    public string SuggestedFileName { get; init; } = string.Empty;
    public string Category { get; init; } = "other";
}

public sealed record MediaFormatOption
{
    public string FormatId { get; init; } = string.Empty;
    public string Ext { get; init; } = string.Empty;
    public string Resolution { get; init; } = string.Empty;
    public float? Fps { get; init; }
    public string? Vcodec { get; init; }
    public string? Acodec { get; init; }
    public ulong? FilesizeApprox { get; init; }
    public bool IsAudioOnly { get; init; }
    public bool HasAudio { get; init; }
    public bool HasVideo { get; init; }
    public string Label { get; init; } = string.Empty;
    public string? StreamUrl { get; init; }
}

public sealed record MediaAudioTrackOption
{
    public string Id { get; init; } = string.Empty;
    public string Label { get; init; } = string.Empty;
    public string? Language { get; init; }
    public string StreamUrl { get; init; } = string.Empty;
    public bool IsDefault { get; init; }
}

public sealed record MediaSubtitleTrackOption
{
    public string Id { get; init; } = string.Empty;
    public string Label { get; init; } = string.Empty;
    public string? Language { get; init; }
    public string Url { get; init; } = string.Empty;
    public string Format { get; init; } = "srt";
    public bool IsGeneratedBilingual { get; init; }
}

public sealed record MediaEpisodeChapter
{
    public uint Number { get; init; }
    public string Title { get; init; } = string.Empty;
    public double StartSeconds { get; init; }
    public double DurationSeconds { get; init; }
}

public sealed record SniffedSubtitleHint
{
    public string Url { get; init; } = string.Empty;
    public string? Label { get; init; }
    public string? Lang { get; init; }
}

public sealed record PlaylistEntry
{
    public uint Index { get; init; }
    public string Id { get; init; } = string.Empty;
    public string Title { get; init; } = string.Empty;
    public string Url { get; init; } = string.Empty;
    public ulong? DurationSeconds { get; init; }
    public string? ThumbnailUrl { get; init; }
}

public sealed record MediaProbeResult
{
    public string Url { get; init; } = string.Empty;
    public string Title { get; init; } = string.Empty;
    public string? Uploader { get; init; }
    public ulong? DurationSeconds { get; init; }
    public string? ThumbnailUrl { get; init; }
    public bool IsPlaylist { get; init; }
    public uint? PlaylistCount { get; init; }
    public List<MediaFormatOption> Formats { get; init; } = [];
    public bool YtdlpAvailable { get; init; }
    public bool FfmpegAvailable { get; init; }
    public string? EngineType { get; init; }
    public string? MasterUrl { get; init; }
    public List<MediaAudioTrackOption> AudioTracks { get; init; } = [];
    public List<MediaSubtitleTrackOption> SubtitleTracks { get; init; } = [];
    public List<MediaEpisodeChapter> Chapters { get; init; } = [];
    public List<PlaylistEntry> PlaylistEntries { get; init; } = [];
}

public sealed record DownloadQueue
{
    public string Id { get; init; } = string.Empty;
    public string Name { get; init; } = string.Empty;
    public ushort MaxConcurrent { get; init; } = 4;
    public ulong? SpeedLimitBps { get; init; }
    public string? StartTime { get; init; }
    public string? StopTime { get; init; }
    public List<byte> ActiveDays { get; init; } = [];
    public bool EnabledSchedule { get; init; }
    public string PostAction { get; init; } = "none";
    public bool IsRunning { get; init; }
    public List<string> TaskIds { get; init; } = [];
}

public sealed record CategoryRule
{
    public string Category { get; init; } = "other";
    public List<string> Extensions { get; init; } = [];
    public string SaveDir { get; init; } = string.Empty;
}

public sealed record ProxySettings
{
    public string Mode { get; init; } = "none";
    public string Protocol { get; init; } = "http";
    public string Host { get; init; } = string.Empty;
    public ushort Port { get; init; }
    public string? Username { get; init; }
    public string? Password { get; init; }
    public List<string> Bypass { get; init; } = [];
}

public sealed record BandwidthSchedule
{
    public bool Enabled { get; init; }
    public string StartTime { get; init; } = "09:00";
    public string StopTime { get; init; } = "18:00";
    public List<byte> ActiveDays { get; init; } = [0, 1, 2, 3, 4, 5, 6];
    public ulong? ScheduledSpeedLimitBps { get; init; }
}

public sealed record SiteRule
{
    public string Id { get; init; } = string.Empty;
    public string DomainPattern { get; init; } = string.Empty;
    public string? Username { get; init; }
    public string? Password { get; init; }
    public string? UserAgent { get; init; }
    public Dictionary<string, string>? CustomHeaders { get; init; }
    public ushort? MaxConnections { get; init; }
}

public sealed record AppSettings
{
    public string Language { get; init; } = "vi";
    public string Theme { get; init; } = "system";
    public string DefaultSaveDir { get; init; } = string.Empty;
    public ushort DefaultMaxConnections { get; init; } = 16;
    public ulong MinSplitSizeBytes { get; init; } = 1_048_576;
    public ulong? GlobalSpeedLimitBps { get; init; }
    public bool SpeedLimiterEnabled { get; init; }
    public bool ClipboardMonitorEnabled { get; init; } = true;
    public bool CloseToTray { get; init; } = true;
    public bool LaunchAtStartup { get; init; }
    public bool StartMinimizedToTray { get; init; } = true;
    public bool ShowMiniWidget { get; init; }
    public ushort RpcPort { get; init; } = 46890;
    public string RpcToken { get; init; } = string.Empty;
    public string? FfmpegPath { get; init; }
    public string? YtdlpPath { get; init; }
    public List<CategoryRule> CategoryRules { get; init; } = [];
    public ulong AutoCaptureMinSizeBytes { get; init; } = 1_048_576;
    public bool AutoCheckUpdates { get; init; } = true;
    public string? SkippedUpdateVersion { get; init; }
    public bool StandaloneCaptureWindow { get; init; } = true;
    public bool SkipCaptureDialog { get; init; }
    public bool ClipboardPopupEnabled { get; init; } = true;
    public bool AutoOpenTransferWindowManual { get; init; }
    public bool AutoCloseTransferOnComplete { get; init; }
    public ProxySettings Proxy { get; init; } = new();
    public uint MaxRetries { get; init; } = 5;
    public ulong RetryBaseDelayMs { get; init; } = 250;
    public ulong ConnectTimeoutSecs { get; init; } = 20;
    public ulong ReadTimeoutSecs { get; init; } = 30;
    public string DuplicateUrlPolicy { get; init; } = "auto_rename";
    public string? DefaultUserAgent { get; init; }
    public bool AllowInsecureTls { get; init; }
    public string? CustomCaCertPath { get; init; }
    public bool NotificationsEnabled { get; init; } = true;
    public bool CompletionSoundEnabled { get; init; } = true;
    public BandwidthSchedule? BandwidthSchedule { get; init; }
    public List<SiteRule> SiteRules { get; init; } = [];
    public bool AutoExtractArchives { get; init; }
    public bool AntivirusScanEnabled { get; init; }
}

public sealed record ExtensionInterceptPayload
{
    public string Url { get; init; } = string.Empty;
    public string? PageUrl { get; init; }
    public string? FileName { get; init; }
    public ulong? FileSize { get; init; }
    public string? MimeType { get; init; }
    public string? Referer { get; init; }
    public string? UserAgent { get; init; }
    public string? Cookies { get; init; }
    public string? TabTitle { get; init; }
    public bool? IsMediaStream { get; init; }
    public List<SniffedSubtitleHint>? SniffedSubtitles { get; init; }
}

public sealed record CapturedEventEnvelope
{
    public string CaptureId { get; init; } = string.Empty;
    public string Source { get; init; } = "extension";
    public ExtensionInterceptPayload Payload { get; init; } = new();
    public string? QuickStartTaskId { get; init; }
}

public sealed record CaptureSessionSnapshot
{
    public string CaptureId { get; init; } = string.Empty;
    public string Source { get; init; } = "extension";
    public ExtensionInterceptPayload Payload { get; init; } = new();
    public long CreatedAtMs { get; init; }
    public string? InitialError { get; init; }
}

public sealed record ChecksumVerifyResult
{
    public string TaskId { get; init; } = string.Empty;
    public string Algorithm { get; init; } = "sha256";
    public string ComputedChecksum { get; init; } = string.Empty;
    public string? ExpectedChecksum { get; init; }
    public bool? Matched { get; init; }
}

public sealed record BinaryToolStatus
{
    public bool FfmpegAvailable { get; init; }
    public string? FfmpegPath { get; init; }
    public string? FfmpegVersion { get; init; }
    public bool YtdlpAvailable { get; init; }
    public string? YtdlpPath { get; init; }
    public string? YtdlpVersion { get; init; }
}

public sealed record RpcBridgeStatus
{
    public bool Running { get; init; }
    public ushort? BoundPort { get; init; }
    public ushort ConfiguredPort { get; init; }
    public string? Error { get; init; }
}

public sealed record UpdateInfo
{
    public bool Available { get; init; }
    public string CurrentVersion { get; init; } = string.Empty;
    public string? LatestVersion { get; init; }
    public string? ReleaseNotes { get; init; }
    public string? PublishedAt { get; init; }
    public string ReleaseUrl { get; init; } = string.Empty;
    public long CheckedAtMs { get; init; }
}

public sealed record UpdateProgressEvent
{
    public string Stage { get; init; } = string.Empty;
    public ulong DownloadedBytes { get; init; }
    public ulong? TotalBytes { get; init; }
    public double Percent { get; init; }
    public ulong SpeedBps { get; init; }
    public string? Message { get; init; }
}

public sealed record PowerCountdownPayload
{
    public string Action { get; init; } = "shutdown";
    public int RemainingSeconds { get; init; }
    public bool Cancelled { get; init; }
}

public sealed record TaskCompletedPayload
{
    public string TaskId { get; init; } = string.Empty;
    public string FileName { get; init; } = string.Empty;
}

public sealed record QueueCompletedPayload
{
    public string QueueId { get; init; } = string.Empty;
    public string QueueName { get; init; } = string.Empty;
    public string PostAction { get; init; } = "notify";
    public int CompletedCount { get; init; }
}

public sealed record CountActionResult
{
    public int RemovedCount { get; init; }
    public int RetriedCount { get; init; }
}

public sealed record ExportTasksResult
{
    public string Format { get; init; } = "txt";
    public string Content { get; init; } = string.Empty;
    public int Count { get; init; }
}

public sealed record DefenderScanResult
{
    public bool Clean { get; init; }
    public string Message { get; init; } = string.Empty;
}

public sealed record ExtractArchiveResult
{
    public string ExtractedDir { get; init; } = string.Empty;
}

public sealed record DiskFreeResult
{
    public string Path { get; init; } = string.Empty;
    public ulong? FreeBytes { get; init; }
}
