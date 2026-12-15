using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using Avalonia.Threading;
using MinDownloader.App.Models;

namespace MinDownloader.App.Services;

public sealed class MinCoreException(string message) : Exception(message);

/// <summary>
/// Zero-IPC in-process FFI bridge to the Rust `min_core.dll` engine.
/// All calls run asynchronously on the .NET ThreadPool; push events from Rust
/// are safely marshaled onto the Avalonia UI thread via `Dispatcher.UIThread.Post`.
/// </summary>
public sealed partial class MinCoreBridge : IDisposable
{
    private const string DllName = "min_core";

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate void NativeEventCallback(IntPtr eventNamePtr, IntPtr payloadJsonPtr);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "min_core_init")]
    private static extern IntPtr NativeInit(byte[] configUtf8, NativeEventCallback? callback);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "min_core_invoke")]
    private static extern IntPtr NativeInvoke(byte[] cmdUtf8, byte[] payloadUtf8);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "min_core_free_string")]
    private static extern void NativeFreeString(IntPtr ptr);

    [DllImport(DllName, CallingConvention = CallingConvention.Cdecl, EntryPoint = "min_core_shutdown")]
    private static extern void NativeShutdown();

    private NativeEventCallback? _pinnedCallback;
    private GCHandle _callbackHandle;
    private volatile bool _initialized;
    private volatile bool _disposed;
    private TelemetryFrame? _pendingTelemetry;
    private int _telemetryDispatchPending;

    public bool IsInitialized => _initialized;
    public string CoreVersion { get; private set; } = GetAssemblyVersion();

    public static string GetAssemblyVersion()
    {
        var ver = typeof(MinCoreBridge).Assembly.GetName().Version;
        return ver is not null ? $"{ver.Major}.{ver.Minor}.{Math.Max(0, ver.Build)}" : "1.1.3";
    }

    public event Action<string, string>? RawEventReceived;
    public event Action<TelemetryFrame>? TelemetryReceived;
    public event Action<CapturedEventEnvelope>? InterceptReceived;
    public event Action<PowerCountdownPayload>? PowerCountdownReceived;
    public event Action<TaskCompletedPayload>? TaskCompletedReceived;
    public event Action<AppSettings>? SettingsChangedReceived;
    public event Action<QueueCompletedPayload>? QueueCompletedReceived;
    public event Action<UpdateInfo>? UpdateAvailableReceived;
    public event Action<UpdateProgressEvent>? UpdateProgressReceived;

    public void Initialize(string? dbPath = null, string? appVersion = null, bool enableTelemetry = true, bool enableRpc = true, bool enableClipboard = true)
    {
        if (_initialized) return;

        _disposed = false;
        _pinnedCallback = OnNativeEvent;
        _callbackHandle = GCHandle.Alloc(_pinnedCallback);

        try
        {
            var cfgObj = new
            {
                dbPath,
                appVersion = appVersion ?? GetAssemblyVersion(),
                enableRpc,
                enableClipboard,
                enableTelemetry
            };

            string cfgJson = JsonSerializer.Serialize(cfgObj, MinJson.Options);
            IntPtr ptr = NativeInit(ToNullTerminatedUtf8(cfgJson), _pinnedCallback);
            string raw = ReadAndFree(ptr);

            using var doc = JsonDocument.Parse(raw);
            if (!doc.RootElement.TryGetProperty("ok", out var okProp) || !okProp.GetBoolean())
            {
                string err = doc.RootElement.TryGetProperty("error", out var errProp)
                    ? errProp.GetString() ?? "Unknown init error"
                    : "min_core_init failed";
                throw new MinCoreException(err);
            }

            if (doc.RootElement.TryGetProperty("data", out var dataProp) &&
                dataProp.TryGetProperty("version", out var verProp) &&
                verProp.GetString() is { Length: > 0 } ver)
            {
                CoreVersion = ver;
            }

            _initialized = true;
        }
        catch
        {
            if (_callbackHandle.IsAllocated)
            {
                _callbackHandle.Free();
            }
            _pinnedCallback = null;
            throw;
        }
    }

    private void OnNativeEvent(IntPtr eventNamePtr, IntPtr payloadJsonPtr)
    {
        if (_disposed) return;
        string? eventName = Marshal.PtrToStringUTF8(eventNamePtr);
        string? payload = Marshal.PtrToStringUTF8(payloadJsonPtr);
        if (string.IsNullOrEmpty(eventName) || payload is null) return;

        // Parse off-UI thread where possible so UI thread only handles ViewModel diffing!
        try
        {
            switch (eventName)
            {
                case CoreEvents.Telemetry:
                    var frame = JsonSerializer.Deserialize<TelemetryFrame>(payload, MinJson.Options);
                    if (frame is not null)
                    {
                        // Coalesce high-frequency frames so UI thread never accumulates a backlog
                        Interlocked.Exchange(ref _pendingTelemetry, frame);
                        if (Interlocked.CompareExchange(ref _telemetryDispatchPending, 1, 0) == 0)
                        {
                            Dispatcher.UIThread.Post(() =>
                            {
                                Interlocked.Exchange(ref _telemetryDispatchPending, 0);
                                var latest = Interlocked.Exchange(ref _pendingTelemetry, null);
                                if (latest is not null && !_disposed)
                                {
                                    TelemetryReceived?.Invoke(latest);
                                }
                            }, DispatcherPriority.Render);
                        }
                    }
                    break;
                case CoreEvents.InterceptDownload:
                    var cap = JsonSerializer.Deserialize<CapturedEventEnvelope>(payload, MinJson.Options);
                    if (cap is not null)
                        Dispatcher.UIThread.Post(() => InterceptReceived?.Invoke(cap));
                    break;
                case CoreEvents.PowerCountdown:
                    var pwr = JsonSerializer.Deserialize<PowerCountdownPayload>(payload, MinJson.Options);
                    if (pwr is not null)
                        Dispatcher.UIThread.Post(() => PowerCountdownReceived?.Invoke(pwr));
                    break;
                case CoreEvents.TaskCompleted:
                    var tc = JsonSerializer.Deserialize<TaskCompletedPayload>(payload, MinJson.Options);
                    if (tc is not null)
                        Dispatcher.UIThread.Post(() => TaskCompletedReceived?.Invoke(tc));
                    break;
                case CoreEvents.SettingsChanged:
                    var st = JsonSerializer.Deserialize<AppSettings>(payload, MinJson.Options);
                    if (st is not null)
                        Dispatcher.UIThread.Post(() => SettingsChangedReceived?.Invoke(st));
                    break;
                case CoreEvents.QueueCompleted:
                    var qc = JsonSerializer.Deserialize<QueueCompletedPayload>(payload, MinJson.Options);
                    if (qc is not null)
                        Dispatcher.UIThread.Post(() => QueueCompletedReceived?.Invoke(qc));
                    break;
                case CoreEvents.UpdateAvailable:
                    var upd = JsonSerializer.Deserialize<UpdateInfo>(payload, MinJson.Options);
                    if (upd is not null)
                        Dispatcher.UIThread.Post(() => UpdateAvailableReceived?.Invoke(upd));
                    break;
                case CoreEvents.UpdateProgress:
                    var prog = JsonSerializer.Deserialize<UpdateProgressEvent>(payload, MinJson.Options);
                    if (prog is not null)
                        Dispatcher.UIThread.Post(() => UpdateProgressReceived?.Invoke(prog));
                    break;
            }
        }
        catch
        {
            // Swallow malformed single event frames without crashing background Rust threads
        }

        if (RawEventReceived is not null)
        {
            Dispatcher.UIThread.Post(() => RawEventReceived?.Invoke(eventName, payload));
        }
    }

    public Task<T> InvokeAsync<T>(string cmd, object? args = null)
    {
        return Task.Run(() => InvokeSync<T>(cmd, args));
    }

    public Task InvokeVoidAsync(string cmd, object? args = null)
    {
        return Task.Run(() => InvokeSync<JsonElement?>(cmd, args));
    }

    public T InvokeSync<T>(string cmd, object? args = null)
    {
        if (!_initialized)
            throw new MinCoreException("MinCoreBridge is not initialized.");

        string payloadJson = args is null
            ? "{}"
            : JsonSerializer.Serialize(args, MinJson.Options);

        IntPtr ptr = NativeInvoke(ToNullTerminatedUtf8(cmd), ToNullTerminatedUtf8(payloadJson));
        string raw = ReadAndFree(ptr);

        using var doc = JsonDocument.Parse(raw);
        if (!doc.RootElement.TryGetProperty("ok", out var okProp) || !okProp.GetBoolean())
        {
            string err = doc.RootElement.TryGetProperty("error", out var errProp)
                ? errProp.GetString() ?? $"Command `{cmd}` failed"
                : $"Command `{cmd}` failed";
            throw new MinCoreException(err);
        }

        if (!doc.RootElement.TryGetProperty("data", out var dataElem))
            return default!;

        if (dataElem.ValueKind == JsonValueKind.Null)
            return default!;

        return dataElem.Deserialize<T>(MinJson.Options)!;
    }

    // Strongly-typed convenience wrappers for every core command
    public Task<List<DownloadTaskSnapshot>> ListDownloadsAsync() => InvokeAsync<List<DownloadTaskSnapshot>>("list_downloads");
    public Task<TelemetryFrame> GetTelemetryFrameAsync() => InvokeAsync<TelemetryFrame>("get_telemetry_frame");
    public Task<AppSettings> GetSettingsAsync() => InvokeAsync<AppSettings>("get_settings");
    public Task<AppSettings> UpdateSettingsAsync(AppSettings settings) => InvokeAsync<AppSettings>("update_settings", new { settings });
    public Task<List<DownloadQueue>> ListQueuesAsync() => InvokeAsync<List<DownloadQueue>>("list_queues");
    public Task<RpcBridgeStatus> GetRpcBridgeStatusAsync() => InvokeAsync<RpcBridgeStatus>("get_rpc_bridge_status");
    public Task<DiskFreeResult> GetDiskFreeBytesAsync(string? path = null) => InvokeAsync<DiskFreeResult>("get_disk_free_bytes", new { path });
    public Task<ProbeUrlResult> ProbeUrlAsync(ProbeUrlRequest req) => InvokeAsync<ProbeUrlResult>("probe_url", new { req });
    public Task<DownloadTaskSnapshot> AddDownloadAsync(AddDownloadRequest req) => InvokeAsync<DownloadTaskSnapshot>("add_download", new { req });
    public Task<List<DownloadTaskSnapshot>> AddBatchDownloadsAsync(List<AddDownloadRequest> reqs) => InvokeAsync<List<DownloadTaskSnapshot>>("add_batch_downloads", new { reqs });
    public Task<List<BatchPreviewItem>> ExpandBatchPatternAsync(BatchExpandRequest req) => InvokeAsync<List<BatchPreviewItem>>("expand_batch_pattern", new { req });
    public Task<DownloadTaskSnapshot> PauseDownloadAsync(string taskId) => InvokeAsync<DownloadTaskSnapshot>("pause_download", new { taskId });
    public Task<DownloadTaskSnapshot> ResumeDownloadAsync(string taskId) => InvokeAsync<DownloadTaskSnapshot>("resume_download", new { taskId });
    public Task PauseAllAsync() => InvokeVoidAsync("pause_all");
    public Task ResumeAllAsync() => InvokeVoidAsync("resume_all");
    public Task DeleteDownloadAsync(string taskId, bool deleteFile) => InvokeVoidAsync("delete_download", new { taskId, deleteFile });
    public Task<DownloadTaskSnapshot> RefreshDownloadUrlAsync(string taskId, string newUrl, string? cookies = null, string? referer = null)
        => InvokeAsync<DownloadTaskSnapshot>("refresh_download_url", new { taskId, newUrl, cookies, referer });
    public Task<DownloadTaskSnapshot> SetTaskSpeedLimitAsync(string taskId, ulong? speedLimitBps)
        => InvokeAsync<DownloadTaskSnapshot>("set_task_speed_limit", new { taskId, speedLimitBps });
    public Task<DownloadTaskSnapshot> SetTaskMaxConnectionsAsync(string taskId, ushort maxConnections)
        => InvokeAsync<DownloadTaskSnapshot>("set_task_max_connections", new { taskId, maxConnections });
    public Task<DownloadTaskSnapshot> UpdateTaskPropertiesAsync(UpdateTaskPropertiesRequest req)
        => InvokeAsync<DownloadTaskSnapshot>("update_task_properties", new { req });
    public Task<DownloadTaskSnapshot> AssignTaskToQueueAsync(string taskId, string? queueId)
        => InvokeAsync<DownloadTaskSnapshot>("assign_task_to_queue", new { taskId, queueId });
    public Task<DownloadQueue> ReorderQueueTasksAsync(string queueId, List<string> taskIds)
        => InvokeAsync<DownloadQueue>("reorder_queue_tasks", new { queueId, taskIds });
    public Task<CountActionResult> ClearCompletedTasksAsync()
        => InvokeAsync<CountActionResult>("clear_completed_tasks");
    public Task<CountActionResult> RetryFailedTasksAsync()
        => InvokeAsync<CountActionResult>("retry_failed_tasks");
    public Task<CountActionResult> CleanupOrphanTempFilesAsync()
        => InvokeAsync<CountActionResult>("cleanup_orphan_temp_files");
    public Task<ChecksumVerifyResult> VerifyTaskChecksumAsync(string taskId, string algo, string? expected = null)
        => InvokeAsync<ChecksumVerifyResult>("verify_task_checksum", new { taskId, algo, expected });
    public Task<List<ConnectionLogEntry>> GetTaskLogsAsync(string taskId) => InvokeAsync<List<ConnectionLogEntry>>("get_task_logs", new { taskId });
    public Task OpenTaskFileAsync(string taskId) => InvokeVoidAsync("open_task_file", new { taskId });
    public Task OpenTaskFolderAsync(string taskId) => InvokeVoidAsync("open_task_folder", new { taskId });
    public Task<MediaProbeResult> ProbeMediaUrlAsync(string url, string? cookies = null, string? referer = null, List<SniffedSubtitleHint>? sniffedSubtitles = null)
        => InvokeAsync<MediaProbeResult>("probe_media_url", new { url, cookies, referer, sniffedSubtitles });
    public Task<BinaryToolStatus> GetBinaryToolsStatusAsync() => InvokeAsync<BinaryToolStatus>("get_binary_tools_status");
    public Task<BinaryToolStatus> InstallYtdlpAsync() => InvokeAsync<BinaryToolStatus>("install_ytdlp");
    public Task<BinaryToolStatus> UpdateYtdlpAsync() => InvokeAsync<BinaryToolStatus>("update_ytdlp");
    public Task<BinaryToolStatus> InstallFfmpegAsync() => InvokeAsync<BinaryToolStatus>("install_ffmpeg");
    public Task<AppSettings> RegenerateRpcTokenAsync() => InvokeAsync<AppSettings>("regenerate_rpc_token");
    public Task<List<DownloadTaskSnapshot>> ImportLinksAsync(string format, string content, string? saveDir = null, string? queueId = null, bool startImmediately = false)
        => InvokeAsync<List<DownloadTaskSnapshot>>("import_links", new { format, content, saveDir, queueId, startImmediately });
    public Task<ExportTasksResult> ExportTasksAsync(string format, List<string>? taskIds = null)
        => InvokeAsync<ExportTasksResult>("export_tasks", new { format, taskIds });
    public Task BackupDatabaseAsync(string destPath) => InvokeVoidAsync("backup_database", new { destPath });
    public Task VacuumDatabaseAsync() => InvokeVoidAsync("vacuum_database");
    public Task<DefenderScanResult> ScanTaskWithDefenderAsync(string taskId) => InvokeAsync<DefenderScanResult>("scan_task_with_defender", new { taskId });
    public Task<ExtractArchiveResult> ExtractTaskArchiveAsync(string taskId) => InvokeAsync<ExtractArchiveResult>("extract_task_archive", new { taskId });
    public Task TestNotificationAsync() => InvokeVoidAsync("test_notification");
    public Task<DownloadQueue> SaveQueueAsync(DownloadQueue queue) => InvokeAsync<DownloadQueue>("save_queue", new { queue });
    public Task DeleteQueueAsync(string queueId) => InvokeVoidAsync("delete_queue", new { queueId });
    public Task StartQueueAsync(string queueId) => InvokeVoidAsync("start_queue", new { queueId });
    public Task StopQueueAsync(string queueId) => InvokeVoidAsync("stop_queue", new { queueId });
    public Task CancelPowerActionAsync() => InvokeVoidAsync("cancel_power_action");
    public Task<string?> GetExtensionInstallDirAsync() => InvokeAsync<string?>("get_extension_install_dir");
    public Task<CaptureSessionSnapshot?> GetCaptureSessionAsync(string captureId) => InvokeAsync<CaptureSessionSnapshot?>("get_capture_session", new { captureId });
    public Task DismissCaptureSessionAsync(string captureId) => InvokeVoidAsync("dismiss_capture_session", new { captureId });
    public Task CaptureExternalUrlAsync(string url, string source = "dropzone", bool? isMediaStream = null)
        => InvokeVoidAsync("capture_external_url", new { url, source, isMediaStream });
    public Task<UpdateInfo> CheckForUpdateAsync(bool manual = true) => InvokeAsync<UpdateInfo>("check_for_update", new { manual });
    public Task InstallAvailableUpdateAsync() => InvokeVoidAsync("install_available_update");
    public Task<AppSettings> SkipUpdateVersionAsync(string version) => InvokeAsync<AppSettings>("skip_update_version", new { version });
    public Task OpenReleasePageAsync(string? url = null) => InvokeVoidAsync("open_release_page", new { url });

    private static byte[] ToNullTerminatedUtf8(string value)
    {
        int count = Encoding.UTF8.GetByteCount(value);
        byte[] buf = new byte[count + 1];
        Encoding.UTF8.GetBytes(value, 0, value.Length, buf, 0);
        buf[count] = 0;
        return buf;
    }

    private static string ReadAndFree(IntPtr ptr)
    {
        if (ptr == IntPtr.Zero) return """{"ok":false,"error":"Null pointer returned from min_core"}""";
        try
        {
            return Marshal.PtrToStringUTF8(ptr) ?? """{"ok":false,"error":"Empty UTF-8 response"}""";
        }
        finally
        {
            NativeFreeString(ptr);
        }
    }

    public void Shutdown()
    {
        if (!_initialized || _disposed) return;
        _disposed = true;
        _initialized = false;
        try
        {
            NativeShutdown();
        }
        catch
        {
            // Ignore shutdown errors on app exit
        }
        if (_callbackHandle.IsAllocated)
        {
            _callbackHandle.Free();
        }
    }

    public void Dispose() => Shutdown();
}
