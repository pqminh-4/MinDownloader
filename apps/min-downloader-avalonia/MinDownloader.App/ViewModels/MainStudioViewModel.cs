using System.Collections.ObjectModel;
using Avalonia.Threading;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using MinDownloader.App.Models;
using MinDownloader.App.Services;
using MinDownloader.App.Utils;

namespace MinDownloader.App.ViewModels;

public sealed record ToastNotification(string Id, string Message, bool IsError);
public sealed record PaletteEntry(string Id, string Title, string Subtitle, string Badge, string ActionKey, string? TaskId = null);

public sealed partial class MainStudioViewModel : ObservableObject
{
    private readonly MinCoreBridge _bridge;
    private readonly Dictionary<string, DownloadItemViewModel> _taskMap = new();
    private readonly List<DownloadItemViewModel> _allOrdered = [];
    private readonly SpeedHistorySampler _speedSampler = new(capacity: 60, bucketIntervalMs: 1000);

    public static IReadOnlyList<string> ChecksumAlgorithms { get; } = ["sha256", "blake3", "md5", "sha1", "sha512", "crc32"];

    public ObservableCollection<DownloadItemViewModel> FilteredTasks { get; } = [];
    public ObservableCollection<DownloadQueue> Queues { get; } = [];
    public ObservableCollection<ConnectionLogEntry> SelectedTaskLogs { get; } = [];
    public ObservableCollection<ToastNotification> Toasts { get; } = [];
    public ObservableCollection<PaletteEntry> PaletteResults { get; } = [];

    // Navigation, Filtering & Sorting
    [ObservableProperty] private string _activeCategory = "all";
    [ObservableProperty] private string _statusFilter = "all"; // all | active | paused | failed | queued | completed
    [ObservableProperty] private string _sortBy = "date";      // date | name | size | progress | speed | status
    [ObservableProperty] private bool _sortDescending = true;
    [ObservableProperty] private string? _activeQueueId;
    [ObservableProperty] private string _searchQuery = string.Empty;
    [ObservableProperty] private string _paletteQuery = string.Empty;
    [ObservableProperty] private int _paletteSelectedIndex;

    // Category & Status Counts
    [ObservableProperty] private int _countAll;
    [ObservableProperty] private int _countActive;
    [ObservableProperty] private int _countCompleted;
    [ObservableProperty] private int _countPaused;
    [ObservableProperty] private int _countFailed;
    [ObservableProperty] private int _countQueued;
    [ObservableProperty] private int _countPrograms;
    [ObservableProperty] private int _countCompressed;
    [ObservableProperty] private int _countVideo;
    [ObservableProperty] private int _countMusic;
    [ObservableProperty] private int _countDocuments;
    [ObservableProperty] private int _countOther;

    // Telemetry & Right Sidebar
    [ObservableProperty] private bool _isRightPanelVisible = true;
    [ObservableProperty] private string _inspectorTab = "segments"; // segments | logs | checksum
    [ObservableProperty] private ulong _totalSpeedBps;
    [ObservableProperty] private ulong _peakSpeedBps;
    [ObservableProperty] private int _activeTaskCount;
    [ObservableProperty] private int _activeThreadsCount;
    [ObservableProperty] private int _totalThreadsBudget;
    [ObservableProperty] private IReadOnlyList<double> _speedHistory = [];
    [ObservableProperty] private string _diskFreePathLabel = "Ổ đĩa";
    [ObservableProperty] private string _diskFreeValueLabel = "—";
    [ObservableProperty] private DownloadItemViewModel? _selectedTask;

    // Checksum panel state
    [ObservableProperty] private string _checksumAlgo = "sha256";
    [ObservableProperty] private string _expectedChecksum = string.Empty;
    [ObservableProperty] private bool _isVerifyingChecksum;

    // App Settings & Status
    [ObservableProperty] private AppSettings _settings = new();
    [ObservableProperty] private bool _rpcRunning;
    [ObservableProperty] private string _rpcPortDisplay = ":46890";
    [ObservableProperty] private bool _isDarkTheme;
    [ObservableProperty] private string _language = "vi";

    // Banners & Overlays
    [ObservableProperty] private PowerCountdownPayload? _powerCountdown;
    [ObservableProperty] private UpdateInfo? _availableUpdate;
    [ObservableProperty] private string? _clipboardBannerUrl;
    [ObservableProperty] private bool _clipboardBannerIsMedia;
    [ObservableProperty] private bool _isCommandPaletteOpen;
    [ObservableProperty] private bool _isDragOver;

    // Selection Bar
    [ObservableProperty] private int _checkedCount;

    public bool HasCheckedItems => CheckedCount > 0;
    public bool HasNoFilteredTasks => FilteredTasks.Count == 0;
    public bool HasSelectedTask => SelectedTask is not null;
    public bool HasActiveUpdate => AvailableUpdate is { Available: true };
    public bool HasPowerCountdown => PowerCountdown is { Cancelled: false, RemainingSeconds: > 0 };
    public bool HasClipboardBanner => !string.IsNullOrWhiteSpace(ClipboardBannerUrl);
    public string ClipboardBannerActionLabel => ClipboardBannerIsMedia
        ? LocalizationService.Instance["App.GrabMedia"]
        : LocalizationService.Instance["App.DownloadNow"];
    public bool IsSegmentsTab => InspectorTab == "segments";
    public bool IsLogsTab => InspectorTab == "logs";
    public bool IsChecksumTab => InspectorTab == "checksum";
    public bool IsSpeedLimitActive => Settings.SpeedLimiterEnabled && Settings.GlobalSpeedLimitBps is > 0;
    public bool HasCompletedTasks => CountCompleted > 0;
    public bool HasFailedTasks => CountFailed > 0;
    public string SortDirectionSymbol => SortDescending ? "↓" : "↑";

    public string SpeedLimitLabel => IsSpeedLimitActive
        ? Formatters.FormatSpeed(Settings.GlobalSpeedLimitBps!.Value)
        : LocalizationService.Instance["Topbar.Unlimited"];

    public string PeakSpeedDisplay => PeakSpeedBps > 0 ? Formatters.FormatSpeed(PeakSpeedBps) : "0 MB/s";
    public string ThreadsRatioDisplay => $"{ActiveThreadsCount} / {Math.Max(ActiveThreadsCount, TotalThreadsBudget)}";

    public string HeaderSubtitle
    {
        get
        {
            var lang = LocalizationService.Instance.Language;
            if (ActiveTaskCount > 0)
            {
                if (ActiveThreadsCount <= 1)
                {
                    return lang == "vi"
                        ? $"{ActiveTaskCount} tệp đang tải · 1 luồng đơn"
                        : $"{ActiveTaskCount} active download · 1 single stream";
                }
                return lang == "vi"
                    ? $"{ActiveTaskCount} tệp đang tải · {ActiveThreadsCount} luồng song song"
                    : $"{ActiveTaskCount} active downloads · {ActiveThreadsCount} parallel streams";
            }
            return lang == "vi"
                ? $"{CountAll} tác vụ trong thư viện · Sẵn sàng nhận liên kết"
                : $"{CountAll} tasks in library · Ready for links";
        }
    }

    public string ActiveSectionTitle
    {
        get
        {
            var loc = LocalizationService.Instance;
            if (!string.IsNullOrEmpty(ActiveQueueId))
            {
                var q = Queues.FirstOrDefault(x => x.Id == ActiveQueueId);
                if (q is not null) return q.Name;
            }
            return ActiveCategory switch
            {
                "active" => loc["Sidebar.CatActive"],
                "completed" => loc["Sidebar.CatCompleted"],
                "programs" => loc["Sidebar.CatPrograms"],
                "compressed" => loc["Sidebar.CatCompressed"],
                "video" => loc["Sidebar.CatVideo"],
                "music" => loc["Sidebar.CatMusic"],
                "documents" => loc["Sidebar.CatDocuments"],
                "other" => loc["Sidebar.CatOther"],
                _ => loc["List.SectionTitle"]
            };
        }
    }

    // UI callbacks wired by App / WindowCoordinator
    public event Action<string?, DownloadTaskSnapshot?>? OpenAddDialogRequested;
    public event Action<CapturedEventEnvelope>? OpenAddWithEnvelopeRequested;
    public event Action<DownloadTaskSnapshot>? OpenEditPropertiesRequested;
    public event Action<string?>? OpenMediaDialogRequested;
    public event Action<ExtensionInterceptPayload>? OpenMediaWithPayloadRequested;
    public event Action? OpenBatchDialogRequested;
    public event Action? OpenQueueDialogRequested;
    public event Action? OpenSettingsDialogRequested;
    public event Action? OpenUpdateDialogRequested;
    public event Action<List<DownloadItemViewModel>>? OpenDeleteConfirmRequested;
    public event Action<string>? OpenTransferPopupRequested;
    public event Action? ToggleMiniDropzoneRequested;
    public event Action<string>? CopyTextToClipboardRequested;

    public MainStudioViewModel(MinCoreBridge bridge)
    {
        _bridge = bridge;
        SpeedHistory = _speedSampler.Snapshot();

        _bridge.TelemetryReceived += OnTelemetryFrame;
        _bridge.SettingsChangedReceived += HandleBridgeSettingsChanged;
        _bridge.PowerCountdownReceived += OnPowerCountdown;
        _bridge.UpdateAvailableReceived += OnUpdateAvailable;
        _bridge.TaskCompletedReceived += OnTaskCompleted;
        _bridge.QueueCompletedReceived += OnQueueCompleted;

        LocalizationService.Instance.PropertyChanged += (_, _) => RefreshAllLocalizedText();
        ThemeService.Instance.ThemeChanged += dark =>
        {
            IsDarkTheme = dark;
            foreach (var item in _allOrdered) item.RefreshLocalizedStrings();
        };
    }

    public async Task InitializeAsync()
    {
        try
        {
            var settingsTask = _bridge.GetSettingsAsync();
            var tasksTask = _bridge.ListDownloadsAsync();
            var queuesTask = _bridge.ListQueuesAsync();
            var rpcTask = _bridge.GetRpcBridgeStatusAsync();

            await Task.WhenAll(settingsTask, tasksTask, queuesTask, rpcTask);

            ApplySettingsLocally(settingsTask.Result);
            ApplyTaskSnapshots(tasksTask.Result);

            Queues.Clear();
            foreach (var q in queuesTask.Result) Queues.Add(q);

            var rpc = rpcTask.Result;
            RpcRunning = rpc.Running;
            RpcPortDisplay = $":{(rpc.BoundPort ?? rpc.ConfiguredPort)}";

            await RefreshDiskFreeAsync();

            // Background startup update check if enabled
            if (Settings.AutoCheckUpdates)
            {
                _ = Task.Run(async () =>
                {
                    await Task.Delay(3500);
                    try
                    {
                        var upd = await _bridge.CheckForUpdateAsync(manual: false);
                        if (upd.Available)
                        {
                            Dispatcher.UIThread.Post(() => OnUpdateAvailable(upd));
                        }
                    }
                    catch { /* Silent background check */ }
                });
            }
        }
        catch (Exception ex)
        {
            ShowToast($"Không thể khởi tạo dữ liệu: {ex.Message}", isError: true);
        }
    }

    public async Task RefreshDiskFreeAsync()
    {
        try
        {
            var res = await _bridge.GetDiskFreeBytesAsync(Settings.DefaultSaveDir);
            string root = Path.GetPathRoot(res.Path) ?? "C:\\";
            DiskFreePathLabel = LocalizationService.Instance.Language == "vi"
                ? $"Ổ đĩa {root} còn trống"
                : $"Drive {root} free";
            DiskFreeValueLabel = res.FreeBytes is > 0 ? Formatters.FormatBytes(res.FreeBytes.Value) : "—";
        }
        catch { }
    }

    public async Task RefreshQueuesAsync()
    {
        try
        {
            var list = await _bridge.ListQueuesAsync();
            Queues.Clear();
            foreach (var q in list) Queues.Add(q);
        }
        catch { }
    }

    public void ApplyTelemetryFrame(TelemetryFrame frame) => OnTelemetryFrame(frame);

    private void OnTelemetryFrame(TelemetryFrame frame)
    {
        TotalSpeedBps = frame.TotalDownloadSpeedBps;
        if (frame.TotalDownloadSpeedBps > PeakSpeedBps)
        {
            PeakSpeedBps = frame.TotalDownloadSpeedBps;
            OnPropertyChanged(nameof(PeakSpeedDisplay));
        }
        ActiveTaskCount = frame.ActiveTaskCount;

        SpeedHistory = _speedSampler.Record(frame.TotalDownloadSpeedBps, Environment.TickCount64);

        ApplyTaskSnapshots(frame.Tasks);

        // Update logs for selected task if present in frame
        if (SelectedTask is not null && frame.RecentLogs.TryGetValue(SelectedTask.Id, out var logs))
        {
            SyncLogs(logs);
        }

        OnPropertyChanged(nameof(HeaderSubtitle));
        OnPropertyChanged(nameof(ThreadsRatioDisplay));
    }

    /// <summary>
    /// Keyed in-place diffing: existing items mutate ONLY changed properties;
    /// list structure only re-filters when items are added/removed or status changes affect filters.
    /// </summary>
    public void ApplyTaskSnapshots(List<DownloadTaskSnapshot> snapshots)
    {
        bool structuralChange = false;
        var seen = new HashSet<string>(snapshots.Count);

        int cAll = snapshots.Count;
        int cActive = 0, cComp = 0, cPaused = 0, cFailed = 0, cQueued = 0;
        int cProg = 0, cZip = 0, cVid = 0, cMus = 0, cDoc = 0, cOth = 0;
        int threadsOpen = 0, threadsBudget = 0;

        foreach (var snap in snapshots)
        {
            seen.Add(snap.Id);

            if (snap.Status is "downloading" or "probing" or "queued" or "merging_media" or "verifying_checksum")
            {
                cActive++;
                threadsOpen += snap.ActiveConnections;
                threadsBudget += snap.MaxConnections;
            }
            if (snap.Status == "completed") cComp++;
            else if (snap.Status == "paused") cPaused++;
            else if (snap.Status == "failed") cFailed++;
            else if (snap.Status == "queued") cQueued++;

            switch (snap.Category)
            {
                case "programs": cProg++; break;
                case "compressed": cZip++; break;
                case "video": cVid++; break;
                case "music": cMus++; break;
                case "documents": cDoc++; break;
                default: cOth++; break;
            }

            if (_taskMap.TryGetValue(snap.Id, out var existing))
            {
                string prevStatus = existing.Status;
                string? prevQueue = existing.QueueId;
                existing.ApplySnapshot(snap);
                if (prevStatus != existing.Status || prevQueue != existing.QueueId)
                {
                    structuralChange = true;
                }
            }
            else
            {
                var vm = new DownloadItemViewModel(snap);
                vm.PropertyChanged += (_, e) =>
                {
                    if (e.PropertyName == nameof(DownloadItemViewModel.IsChecked))
                        RecalculateCheckedCount();
                };
                _taskMap[snap.Id] = vm;
                _allOrdered.Add(vm);
                structuralChange = true;
            }
        }

        // Remove deleted tasks
        if (_taskMap.Count > seen.Count)
        {
            var toRemove = _taskMap.Keys.Where(k => !seen.Contains(k)).ToList();
            foreach (var id in toRemove)
            {
                if (_taskMap.Remove(id, out var removed))
                {
                    _allOrdered.Remove(removed);
                    if (SelectedTask?.Id == id) SelectedTask = null;
                    structuralChange = true;
                }
            }
        }

        CountAll = cAll;
        CountActive = cActive;
        CountCompleted = cComp;
        CountPaused = cPaused;
        CountFailed = cFailed;
        CountQueued = cQueued;
        CountPrograms = cProg;
        CountCompressed = cZip;
        CountVideo = cVid;
        CountMusic = cMus;
        CountDocuments = cDoc;
        CountOther = cOth;
        ActiveThreadsCount = threadsOpen;
        TotalThreadsBudget = threadsBudget;
        OnPropertyChanged(nameof(HasCompletedTasks));
        OnPropertyChanged(nameof(HasFailedTasks));

        if (structuralChange || SortBy is "speed" or "progress")
        {
            RebuildFilteredList();
        }

        if (SelectedTask is null && FilteredTasks.Count > 0)
        {
            SelectTask(FilteredTasks[0]);
        }
    }

    partial void OnSearchQueryChanged(string value) => RebuildFilteredList();
    partial void OnStatusFilterChanged(string value) => RebuildFilteredList();
    partial void OnSortByChanged(string value) => RebuildFilteredList();
    partial void OnSortDescendingChanged(bool value)
    {
        OnPropertyChanged(nameof(SortDirectionSymbol));
        RebuildFilteredList();
    }
    partial void OnPaletteQueryChanged(string value) => RebuildPaletteResults();
    partial void OnIsCommandPaletteOpenChanged(bool value)
    {
        if (value)
        {
            PaletteQuery = string.Empty;
            RebuildPaletteResults();
        }
    }
    partial void OnClipboardBannerIsMediaChanged(bool value) => OnPropertyChanged(nameof(ClipboardBannerActionLabel));
    partial void OnActiveCategoryChanged(string value)
    {
        OnPropertyChanged(nameof(ActiveSectionTitle));
        RebuildFilteredList();
    }
    partial void OnActiveQueueIdChanged(string? value)
    {
        OnPropertyChanged(nameof(ActiveSectionTitle));
        RebuildFilteredList();
    }
    partial void OnInspectorTabChanged(string value)
    {
        OnPropertyChanged(nameof(IsSegmentsTab));
        OnPropertyChanged(nameof(IsLogsTab));
        OnPropertyChanged(nameof(IsChecksumTab));
        if (value == "logs" && SelectedTask is not null)
        {
            _ = LoadSelectedTaskLogsAsync(SelectedTask.Id);
        }
    }
    partial void OnAvailableUpdateChanged(UpdateInfo? value) => OnPropertyChanged(nameof(HasActiveUpdate));
    partial void OnPowerCountdownChanged(PowerCountdownPayload? value) => OnPropertyChanged(nameof(HasPowerCountdown));
    partial void OnClipboardBannerUrlChanged(string? value) => OnPropertyChanged(nameof(HasClipboardBanner));
    partial void OnCheckedCountChanged(int value) => OnPropertyChanged(nameof(HasCheckedItems));

    public void RebuildFilteredList()
    {
        string q = SearchQuery.Trim();
        var matching = new List<DownloadItemViewModel>(_allOrdered.Count);

        foreach (var item in _allOrdered)
        {
            if (!string.IsNullOrEmpty(ActiveQueueId))
            {
                if (item.QueueId != ActiveQueueId) continue;
            }
            else
            {
                bool catMatch = ActiveCategory switch
                {
                    "active" => item.Status is "downloading" or "probing" or "queued" or "merging_media" or "verifying_checksum",
                    "completed" => item.Status == "completed",
                    "programs" or "compressed" or "video" or "music" or "documents" or "other" => item.Category == ActiveCategory,
                    _ => true
                };
                if (!catMatch) continue;
            }

            if (!string.IsNullOrEmpty(StatusFilter) && StatusFilter != "all")
            {
                bool statusMatch = StatusFilter switch
                {
                    "active" => item.Status is "downloading" or "probing" or "merging_media" or "verifying_checksum",
                    "paused" => item.Status == "paused",
                    "failed" => item.Status == "failed",
                    "queued" => item.Status == "queued",
                    "completed" => item.Status == "completed",
                    _ => true
                };
                if (!statusMatch) continue;
            }

            if (!string.IsNullOrEmpty(q))
            {
                bool textMatch =
                    item.FileName.Contains(q, StringComparison.OrdinalIgnoreCase) ||
                    item.Url.Contains(q, StringComparison.OrdinalIgnoreCase) ||
                    item.Domain.Contains(q, StringComparison.OrdinalIgnoreCase) ||
                    (item.ComputedChecksum?.Contains(q, StringComparison.OrdinalIgnoreCase) ?? false);
                if (!textMatch) continue;
            }

            matching.Add(item);
        }

        // Apply active sort criterion
        int dir = SortDescending ? -1 : 1;
        matching.Sort((a, b) =>
        {
            int cmp = SortBy switch
            {
                "name" => string.Compare(a.FileName, b.FileName, StringComparison.OrdinalIgnoreCase),
                "size" => (a.TotalBytes ?? a.DownloadedBytes).CompareTo(b.TotalBytes ?? b.DownloadedBytes),
                "progress" => a.ProgressRatio.CompareTo(b.ProgressRatio),
                "speed" => a.SpeedBps.CompareTo(b.SpeedBps),
                "status" => string.Compare(a.Status, b.Status, StringComparison.Ordinal),
                _ => a.CreatedAtMs.CompareTo(b.CreatedAtMs)
            };
            if (cmp != 0) return cmp * dir;
            return b.CreatedAtMs.CompareTo(a.CreatedAtMs);
        });

        // Minimal diff update on ObservableCollection to prevent scroll-jump flicker
        if (FilteredTasks.Count == matching.Count)
        {
            bool identical = true;
            for (int i = 0; i < matching.Count; i++)
            {
                if (!ReferenceEquals(FilteredTasks[i], matching[i])) { identical = false; break; }
            }
            if (identical)
            {
                OnPropertyChanged(nameof(HasNoFilteredTasks));
                return;
            }
        }

        FilteredTasks.Clear();
        foreach (var m in matching) FilteredTasks.Add(m);
        OnPropertyChanged(nameof(HasNoFilteredTasks));
        RecalculateCheckedCount();
    }

    private void RecalculateCheckedCount()
    {
        int c = 0;
        foreach (var item in _allOrdered)
            if (item.IsChecked) c++;
        CheckedCount = c;
    }

    public DownloadItemViewModel? GetTaskById(string taskId) =>
        _taskMap.TryGetValue(taskId, out var vm) ? vm : null;

    public void SelectTask(DownloadItemViewModel? item)
    {
        if (ReferenceEquals(SelectedTask, item)) return;
        if (SelectedTask is not null) SelectedTask.IsSelected = false;
        SelectedTask = item;
        if (SelectedTask is not null)
        {
            SelectedTask.IsSelected = true;
            ExpectedChecksum = SelectedTask.Snapshot.ExpectedChecksum ?? string.Empty;
            if (!string.IsNullOrEmpty(SelectedTask.ChecksumAlgo))
                ChecksumAlgo = SelectedTask.ChecksumAlgo;
            _ = LoadSelectedTaskLogsAsync(SelectedTask.Id);
        }
        else
        {
            SelectedTaskLogs.Clear();
        }
        OnPropertyChanged(nameof(HasSelectedTask));
    }

    private async Task LoadSelectedTaskLogsAsync(string taskId)
    {
        try
        {
            var logs = await _bridge.GetTaskLogsAsync(taskId);
            if (SelectedTask?.Id == taskId)
            {
                SyncLogs(logs);
            }
        }
        catch { }
    }

    private void SyncLogs(List<ConnectionLogEntry> logs)
    {
        int start = Math.Max(0, logs.Count - 80);
        int targetCount = logs.Count - start;
        if (SelectedTaskLogs.Count == targetCount && targetCount > 0)
        {
            var newest = logs[^1];
            var currentFirst = SelectedTaskLogs[0];
            if (currentFirst.TimestampMs == newest.TimestampMs &&
                currentFirst.SegmentIndex == newest.SegmentIndex &&
                currentFirst.Message == newest.Message)
            {
                return;
            }
        }

        SelectedTaskLogs.Clear();
        for (int i = logs.Count - 1; i >= start; i--)
        {
            SelectedTaskLogs.Add(logs[i]);
        }
    }

    private void HandleBridgeSettingsChanged(AppSettings updated) => ApplySettingsLocally(updated);

    private void ApplySettingsLocally(AppSettings s)
    {
        Settings = s;
        Language = s.Language;
        LocalizationService.Instance.Language = s.Language;
        ThemeService.Instance.ApplyTheme(s.Theme);
        IsDarkTheme = ThemeService.Instance.IsDarkEffective;
        RpcPortDisplay = $":{s.RpcPort}";
        OnPropertyChanged(nameof(IsSpeedLimitActive));
        OnPropertyChanged(nameof(SpeedLimitLabel));
        _ = RefreshDiskFreeAsync();
    }

    private void OnPowerCountdown(PowerCountdownPayload payload)
    {
        PowerCountdown = (payload.Cancelled || payload.RemainingSeconds <= 0) ? null : payload;
    }

    private void OnUpdateAvailable(UpdateInfo info)
    {
        AvailableUpdate = info.Available ? info : null;
    }

    private void OnTaskCompleted(TaskCompletedPayload payload)
    {
        var msg = LocalizationService.Instance.Language == "vi"
            ? $"Hoàn tất: {payload.FileName}"
            : $"Completed: {payload.FileName}";
        ShowToast(msg, isError: false);
        _ = RefreshDiskFreeAsync();
    }

    private void OnQueueCompleted(QueueCompletedPayload payload)
    {
        var msg = LocalizationService.Instance.Language == "vi"
            ? $"Hàng đợi '{payload.QueueName}' đã tải xong!"
            : $"Queue '{payload.QueueName}' finished!";
        ShowToast(msg, isError: false);
        _ = RefreshQueuesAsync();
    }

    public void ShowClipboardBanner(string url, bool isMedia)
    {
        ClipboardBannerUrl = url;
        ClipboardBannerIsMedia = isMedia;
    }

    public void ShowToast(string message, bool isError = false)
    {
        var toast = new ToastNotification(Guid.NewGuid().ToString("N"), message, isError);
        Toasts.Add(toast);
        while (Toasts.Count > 3) Toasts.RemoveAt(0);

        _ = Task.Run(async () =>
        {
            await Task.Delay(isError ? 5200 : 3400);
            Dispatcher.UIThread.Post(() => Toasts.Remove(toast));
        });
    }

    private void RefreshAllLocalizedText()
    {
        foreach (var item in _allOrdered) item.RefreshLocalizedStrings();
        OnPropertyChanged(nameof(ActiveSectionTitle));
        OnPropertyChanged(nameof(HeaderSubtitle));
        OnPropertyChanged(nameof(SpeedLimitLabel));
        _ = RefreshDiskFreeAsync();
    }

    // ==================== COMMANDS ====================

    [RelayCommand]
    public void SelectCategory(string category)
    {
        ActiveQueueId = null;
        ActiveCategory = category;
    }

    [RelayCommand]
    public void SelectQueue(string queueId)
    {
        ActiveQueueId = ActiveQueueId == queueId ? null : queueId;
    }

    [RelayCommand]
    public void SetInspectorTab(string tab) => InspectorTab = tab;

    [RelayCommand]
    public void ToggleRightPanel() => IsRightPanelVisible = !IsRightPanelVisible;

    [RelayCommand]
    public void OpenAddUrl() => OpenAddDialogRequested?.Invoke(null, null);

    [RelayCommand]
    public void OpenMediaGrabber() => OpenMediaDialogRequested?.Invoke(null);

    [RelayCommand]
    public void OpenBatchModal() => OpenBatchDialogRequested?.Invoke();

    [RelayCommand]
    public void OpenQueueModal() => OpenQueueDialogRequested?.Invoke();

    [RelayCommand]
    public void OpenSettingsModal() => OpenSettingsDialogRequested?.Invoke();

    [RelayCommand]
    public void OpenUpdateModal() => OpenUpdateDialogRequested?.Invoke();

    [RelayCommand]
    public void ToggleMiniDropzone() => ToggleMiniDropzoneRequested?.Invoke();

    [RelayCommand]
    public void ToggleCommandPalette() => IsCommandPaletteOpen = !IsCommandPaletteOpen;

    [RelayCommand]
    public async Task ToggleThemeOneClickAsync()
    {
        string next = ThemeService.Instance.ComputeNextOneClickTheme();
        await SetThemeAsync(next);
    }

    public async Task SetThemeAsync(string themeMode)
    {
        ThemeService.Instance.ApplyTheme(themeMode);
        IsDarkTheme = ThemeService.Instance.IsDarkEffective;
        try
        {
            var updated = Settings with { Theme = themeMode };
            await _bridge.UpdateSettingsAsync(updated);
        }
        catch { }
    }

    [RelayCommand]
    public async Task ToggleLanguageAsync()
    {
        string next = Language == "vi" ? "en" : "vi";
        LocalizationService.Instance.Language = next;
        Language = next;
        try
        {
            var updated = Settings with { Language = next };
            await _bridge.UpdateSettingsAsync(updated);
        }
        catch { }
    }

    [RelayCommand]
    public async Task ToggleSpeedLimitPresetAsync(string? mbpsStr)
    {
        bool enable;
        ulong? limitBps;
        if (string.IsNullOrWhiteSpace(mbpsStr) || mbpsStr == "0")
        {
            enable = false;
            limitBps = null;
        }
        else if (double.TryParse(mbpsStr, System.Globalization.CultureInfo.InvariantCulture, out double mbps) && mbps > 0)
        {
            enable = true;
            limitBps = (ulong)(mbps * 1024.0 * 1024.0);
        }
        else
        {
            enable = !Settings.SpeedLimiterEnabled;
            limitBps = Settings.GlobalSpeedLimitBps ?? (10UL * 1024 * 1024);
        }

        try
        {
            var updated = Settings with { SpeedLimiterEnabled = enable, GlobalSpeedLimitBps = limitBps };
            await _bridge.UpdateSettingsAsync(updated);
            ShowToast(enable
                ? $"Giới hạn tốc độ: {Formatters.FormatSpeed(limitBps ?? 0)}"
                : "Đã tắt giới hạn tốc độ (MAX)");
        }
        catch (Exception ex) { ShowToast(ex.Message, isError: true); }
    }

    [RelayCommand]
    public async Task PauseAllAsync()
    {
        try { await _bridge.PauseAllAsync(); }
        catch (Exception ex) { ShowToast(ex.Message, isError: true); }
    }

    [RelayCommand]
    public async Task ResumeAllAsync()
    {
        try { await _bridge.ResumeAllAsync(); }
        catch (Exception ex) { ShowToast(ex.Message, isError: true); }
    }

    [RelayCommand]
    public async Task ToggleTaskPauseResumeAsync(DownloadItemViewModel? item)
    {
        if (item is null) return;
        try
        {
            if (item.CanPause)
                await _bridge.PauseDownloadAsync(item.Id);
            else
                await _bridge.ResumeDownloadAsync(item.Id);
        }
        catch (Exception ex) { ShowToast(ex.Message, isError: true); }
    }

    [RelayCommand]
    public async Task OpenTaskFileAsync(DownloadItemViewModel? item)
    {
        if (item is null) return;
        try { await _bridge.OpenTaskFileAsync(item.Id); }
        catch (Exception ex) { ShowToast(ex.Message, isError: true); }
    }

    [RelayCommand]
    public async Task OpenTaskFolderAsync(DownloadItemViewModel? item)
    {
        if (item is null) return;
        try { await _bridge.OpenTaskFolderAsync(item.Id); }
        catch (Exception ex) { ShowToast(ex.Message, isError: true); }
    }

    [RelayCommand]
    public void OpenTransferPopup(DownloadItemViewModel? item)
    {
        if (item is null) return;
        OpenTransferPopupRequested?.Invoke(item.Id);
    }

    [RelayCommand]
    public void RequestRefreshUrl(DownloadItemViewModel? item)
    {
        if (item is null) return;
        OpenAddDialogRequested?.Invoke(item.Url, item.Snapshot);
    }

    [RelayCommand]
    public void RequestDeleteTask(DownloadItemViewModel? item)
    {
        if (item is null) return;
        OpenDeleteConfirmRequested?.Invoke([item]);
    }

    [RelayCommand]
    public async Task BulkResumeAsync()
    {
        var items = _allOrdered.Where(x => x.IsChecked && x.CanResume).ToList();
        foreach (var it in items)
        {
            try { await _bridge.ResumeDownloadAsync(it.Id); } catch { }
        }
    }

    [RelayCommand]
    public async Task BulkPauseAsync()
    {
        var items = _allOrdered.Where(x => x.IsChecked && x.CanPause).ToList();
        foreach (var it in items)
        {
            try { await _bridge.PauseDownloadAsync(it.Id); } catch { }
        }
    }

    [RelayCommand]
    public void BulkDelete()
    {
        var items = _allOrdered.Where(x => x.IsChecked).ToList();
        if (items.Count > 0) OpenDeleteConfirmRequested?.Invoke(items);
    }

    [RelayCommand]
    public void ClearSelection()
    {
        foreach (var it in _allOrdered) it.IsChecked = false;
        RecalculateCheckedCount();
    }

    [RelayCommand]
    public void SelectAllFiltered()
    {
        foreach (var it in FilteredTasks) it.IsChecked = true;
        RecalculateCheckedCount();
    }

    public async Task ExecuteDeleteTasksAsync(List<DownloadItemViewModel> targets, bool deleteFromDisk)
    {
        foreach (var item in targets)
        {
            try
            {
                await _bridge.DeleteDownloadAsync(item.Id, deleteFromDisk);
            }
            catch (Exception ex)
            {
                ShowToast(ex.Message, isError: true);
            }
        }
        ClearSelection();
        var fresh = await _bridge.ListDownloadsAsync();
        ApplyTaskSnapshots(fresh);
        await RefreshDiskFreeAsync();
    }

    [RelayCommand]
    public async Task ToggleQueueRunAsync(DownloadQueue? queue)
    {
        if (queue is null) return;
        try
        {
            if (queue.IsRunning)
                await _bridge.StopQueueAsync(queue.Id);
            else
                await _bridge.StartQueueAsync(queue.Id);
            await RefreshQueuesAsync();
        }
        catch (Exception ex) { ShowToast(ex.Message, isError: true); }
    }

    [RelayCommand]
    public async Task VerifySelectedChecksumAsync()
    {
        if (SelectedTask is null || IsVerifyingChecksum) return;
        IsVerifyingChecksum = true;
        try
        {
            string? expected = string.IsNullOrWhiteSpace(ExpectedChecksum) ? null : ExpectedChecksum.Trim();
            var res = await _bridge.VerifyTaskChecksumAsync(SelectedTask.Id, ChecksumAlgo, expected);
            ShowToast(res.Matched switch
            {
                true => $"Hash {res.Algorithm.ToUpperInvariant()} khớp tuyệt đối!",
                false => $"Cảnh báo: Mã hash {res.Algorithm.ToUpperInvariant()} KHÔNG KHỚP!",
                null => $"Đã tính xong {res.Algorithm.ToUpperInvariant()}: {res.ComputedChecksum[..Math.Min(16, res.ComputedChecksum.Length)]}..."
            }, isError: res.Matched == false);
        }
        catch (Exception ex)
        {
            ShowToast(ex.Message, isError: true);
        }
        finally
        {
            IsVerifyingChecksum = false;
        }
    }

    [RelayCommand]
    public async Task CancelPowerCountdownAsync()
    {
        try
        {
            await _bridge.CancelPowerActionAsync();
            PowerCountdown = null;
            ShowToast("Đã hủy lệnh hẹn giờ nguồn điện.");
        }
        catch (Exception ex) { ShowToast(ex.Message, isError: true); }
    }

    [RelayCommand]
    public void AcceptClipboardDownload()
    {
        var url = ClipboardBannerUrl;
        bool isMedia = ClipboardBannerIsMedia;
        ClipboardBannerUrl = null;
        if (string.IsNullOrWhiteSpace(url)) return;
        if (isMedia)
            OpenMediaDialogRequested?.Invoke(url);
        else
            OpenAddDialogRequested?.Invoke(url, null);
    }

    [RelayCommand]
    public void DismissClipboardBanner() => ClipboardBannerUrl = null;

    [RelayCommand]
    public async Task CheckUpdateManuallyAsync()
    {
        try
        {
            var info = await _bridge.CheckForUpdateAsync(manual: true);
            AvailableUpdate = info.Available ? info : null;
            if (info.Available)
            {
                OpenUpdateDialogRequested?.Invoke();
            }
            else
            {
                ShowToast(LocalizationService.Instance["Updater.UpToDate"]);
            }
        }
        catch (Exception ex)
        {
            ShowToast($"Lỗi kiểm tra cập nhật: {ex.Message}", isError: true);
        }
    }

    [RelayCommand]
    public void SetStatusFilter(string filter) => StatusFilter = filter;

    [RelayCommand]
    public void SetSortBy(string sortKey)
    {
        if (SortBy == sortKey)
            SortDescending = !SortDescending;
        else
        {
            SortBy = sortKey;
            SortDescending = sortKey != "name";
        }
    }

    [RelayCommand]
    public void ToggleSortDirection() => SortDescending = !SortDescending;

    [RelayCommand]
    public void OpenEditProperties(DownloadItemViewModel? item)
    {
        if (item is null) return;
        OpenEditPropertiesRequested?.Invoke(item.Snapshot);
    }

    [RelayCommand]
    public void CopyTaskUrl(DownloadItemViewModel? item)
    {
        if (item is null) return;
        CopyTextToClipboardRequested?.Invoke(item.Url);
        ShowToast(LocalizationService.Instance.Language == "vi" ? "Đã sao chép URL!" : "URL copied!");
    }

    [RelayCommand]
    public async Task ClearCompletedAsync()
    {
        try
        {
            var res = await _bridge.ClearCompletedTasksAsync();
            var fresh = await _bridge.ListDownloadsAsync();
            ApplyTaskSnapshots(fresh);
            ShowToast(LocalizationService.Instance.Language == "vi"
                ? $"Đã dọn {res.RemovedCount} tác vụ hoàn tất."
                : $"Cleared {res.RemovedCount} completed tasks.");
        }
        catch (Exception ex) { ShowToast(ex.Message, isError: true); }
    }

    [RelayCommand]
    public async Task RetryFailedAsync()
    {
        try
        {
            var res = await _bridge.RetryFailedTasksAsync();
            ShowToast(LocalizationService.Instance.Language == "vi"
                ? $"Đã thử lại {res.RetriedCount} tác vụ bị lỗi."
                : $"Retried {res.RetriedCount} failed tasks.");
        }
        catch (Exception ex) { ShowToast(ex.Message, isError: true); }
    }

    public async Task AssignTaskToQueueAsync(DownloadItemViewModel? item, string? queueId)
    {
        if (item is null) return;
        try
        {
            await _bridge.AssignTaskToQueueAsync(item.Id, queueId);
            await RefreshQueuesAsync();
            ShowToast(LocalizationService.Instance.Language == "vi"
                ? "Đã cập nhật hàng đợi cho tác vụ."
                : "Updated task queue assignment.");
        }
        catch (Exception ex) { ShowToast(ex.Message, isError: true); }
    }

    [RelayCommand]
    public async Task ScanTaskWithDefenderAsync(DownloadItemViewModel? item)
    {
        if (item is null) return;
        try
        {
            ShowToast(LocalizationService.Instance.Language == "vi"
                ? $"Đang quét {item.FileName} bằng Windows Defender..."
                : $"Scanning {item.FileName} with Windows Defender...");
            var res = await _bridge.ScanTaskWithDefenderAsync(item.Id);
            ShowToast(res.Clean ? $"Defender: {res.Message}" : $"CẢNH BÁO Defender: {res.Message}", isError: !res.Clean);
        }
        catch (Exception ex) { ShowToast(ex.Message, isError: true); }
    }

    [RelayCommand]
    public async Task ExtractTaskArchiveAsync(DownloadItemViewModel? item)
    {
        if (item is null) return;
        try
        {
            var res = await _bridge.ExtractTaskArchiveAsync(item.Id);
            ShowToast(LocalizationService.Instance.Language == "vi"
                ? $"Đã giải nén vào: {res.ExtractedDir}"
                : $"Extracted to: {res.ExtractedDir}");
        }
        catch (Exception ex) { ShowToast(ex.Message, isError: true); }
    }

    public async Task<int> ImportLinksContentAsync(string format, string content, bool startImmediately = false)
    {
        var added = await _bridge.ImportLinksAsync(format, content, Settings.DefaultSaveDir, null, startImmediately);
        var fresh = await _bridge.ListDownloadsAsync();
        ApplyTaskSnapshots(fresh);
        ShowToast(LocalizationService.Instance.Language == "vi"
            ? $"Đã nhập {added.Count} liên kết từ tệp {format.ToUpperInvariant()}."
            : $"Imported {added.Count} links from {format.ToUpperInvariant()}.");
        return added.Count;
    }

    public async Task<ExportTasksResult> ExportTasksContentAsync(string format)
    {
        var checkedIds = _allOrdered.Where(x => x.IsChecked).Select(x => x.Id).ToList();
        return await _bridge.ExportTasksAsync(format, checkedIds.Count > 0 ? checkedIds : null);
    }

    public void RebuildPaletteResults()
    {
        var loc = LocalizationService.Instance;
        var q = PaletteQuery.Trim();
        var items = new List<PaletteEntry>
        {
            new("act-add", loc["Topbar.AddUrl"], "HTTP/HTTPS multi-segment download", "Ctrl+N", "add"),
            new("act-media", loc["Topbar.MediaGrabber"], "YouTube / HLS / Playlist / Subtitles", "Ctrl+M", "media"),
            new("act-batch", loc["Topbar.BatchUrl"], "Wildcard [01-20] / Import list", "Ctrl+B", "batch"),
            new("act-queue", loc["Topbar.Scheduler"], "Manage download queues & schedules", "Queue", "queue"),
            new("act-settings", loc["Topbar.Settings"], "Proxy, Categories, Extension, DB", "Ctrl+,", "settings"),
            new("act-resume", loc["Topbar.ResumeAll"], "Resume all paused downloads", "All", "resume_all"),
            new("act-pause", loc["Topbar.PauseAll"], "Pause all active downloads", "All", "pause_all"),
            new("act-retry", loc["Action.RetryFailed"], "Retry all failed downloads", "Retry", "retry_failed"),
            new("act-clear", loc["Action.ClearCompleted"], "Remove completed entries from list", "Clean", "clear_completed"),
            new("act-theme", loc["Topbar.ThemeToggleTip"], "Light / Dark theme switch", "Theme", "theme"),
            new("act-mini", loc["Topbar.MiniWidget"], "Show / Hide floating dropzone", "Widget", "mini"),
            new("act-update", loc["Tray.CheckUpdate"], "Check GitHub for new releases", "Update", "update"),
        };

        foreach (var t in _allOrdered.Take(50))
        {
            items.Add(new PaletteEntry(
                $"task-{t.Id}",
                t.FileName,
                $"{t.Domain} · {t.SizeSummary}",
                t.StatusPillText,
                "select_task",
                t.Id));
        }

        PaletteResults.Clear();
        foreach (var it in items)
        {
            if (string.IsNullOrEmpty(q) ||
                it.Title.Contains(q, StringComparison.OrdinalIgnoreCase) ||
                it.Subtitle.Contains(q, StringComparison.OrdinalIgnoreCase) ||
                it.Badge.Contains(q, StringComparison.OrdinalIgnoreCase))
            {
                PaletteResults.Add(it);
                if (PaletteResults.Count >= 12) break;
            }
        }
        PaletteSelectedIndex = PaletteResults.Count > 0 ? 0 : -1;
    }

    [RelayCommand]
    public void ExecutePaletteEntry(PaletteEntry? entry)
    {
        if (entry is null) return;
        IsCommandPaletteOpen = false;
        switch (entry.ActionKey)
        {
            case "add": OpenAddUrl(); break;
            case "media": OpenMediaGrabber(); break;
            case "batch": OpenBatchModal(); break;
            case "queue": OpenQueueModal(); break;
            case "settings": OpenSettingsModal(); break;
            case "resume_all": _ = ResumeAllAsync(); break;
            case "pause_all": _ = PauseAllAsync(); break;
            case "retry_failed": _ = RetryFailedAsync(); break;
            case "clear_completed": _ = ClearCompletedAsync(); break;
            case "theme": _ = ToggleThemeOneClickAsync(); break;
            case "mini": ToggleMiniDropzone(); break;
            case "update": _ = CheckUpdateManuallyAsync(); break;
            case "select_task":
                if (entry.TaskId is not null && _taskMap.TryGetValue(entry.TaskId, out var task))
                {
                    SelectCategory("all");
                    StatusFilter = "all";
                    SelectTask(task);
                }
                break;
        }
    }

    public void TriggerNonStandaloneCapture(CapturedEventEnvelope envelope)
    {
        if (envelope.Payload.IsMediaStream == true)
            OpenMediaWithPayloadRequested?.Invoke(envelope.Payload);
        else
            OpenAddWithEnvelopeRequested?.Invoke(envelope);
    }

    public void HandleDroppedText(string rawText)
    {
        var url = Formatters.ExtractFirstHttpUrl(rawText);
        if (url is not null)
        {
            if (Formatters.IsLikelyMediaUrl(url))
                OpenMediaDialogRequested?.Invoke(url);
            else
                OpenAddDialogRequested?.Invoke(url, null);
        }
    }

    public async Task HandleDroppedFilesAsync(IEnumerable<string> paths)
    {
        foreach (var path in paths)
        {
            if (!File.Exists(path)) continue;
            var ext = Path.GetExtension(path).TrimStart('.').ToLowerInvariant();
            if (ext is not ("txt" or "ef2" or "json")) continue;
            try
            {
                var content = await File.ReadAllTextAsync(path);
                await ImportLinksContentAsync(ext, content, startImmediately: false);
            }
            catch (Exception ex)
            {
                ShowToast(ex.Message, isError: true);
            }
        }
    }
}
