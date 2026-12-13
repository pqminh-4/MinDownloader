using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using MinDownloader.App.Models;
using MinDownloader.App.Services;
using MinDownloader.App.Utils;

namespace MinDownloader.App.ViewModels;

public sealed partial class TransferPopupViewModel : ObservableObject, IDisposable
{
    private readonly MinCoreBridge _bridge;
    private readonly string _taskId;
    private readonly Queue<double> _speedRing = new(50);
    private bool _postCompletionTriggered;

    [ObservableProperty] private DownloadItemViewModel? _task;
    [ObservableProperty] private string _activeTab = "status"; // status | logs | speed | post
    [ObservableProperty] private bool _isPinned;
    [ObservableProperty] private string _speedLimitMbpsText = "";
    [ObservableProperty] private bool _autoOpenFile;
    [ObservableProperty] private bool _autoOpenFolder;
    [ObservableProperty] private bool _autoCloseOnComplete;
    [ObservableProperty] private IReadOnlyList<double> _speedHistory = [];
    [ObservableProperty] private string? _statusNotice;
    [ObservableProperty] private string _windowTitle = "Min Downloader Transfer";
    [ObservableProperty] private ulong _peakSpeedBps;

    public ObservableCollection<ConnectionLogEntry> Logs { get; } = [];

    public bool IsStatusTab => ActiveTab == "status";
    public bool IsLogsTab => ActiveTab == "logs";
    public bool IsSpeedTab => ActiveTab == "speed";
    public bool IsPostTab => ActiveTab == "post";
    public string PeakSpeedDisplay => PeakSpeedBps > 0 ? $"Đỉnh: {Formatters.FormatSpeed(PeakSpeedBps)}" : "Đỉnh: 0 KB/s";
    public string SpeedLimitBadge => Task?.SpeedLimitBps is > 0 ? Formatters.FormatSpeed(Task.SpeedLimitBps.Value) : "MAX";

    public event Action<TaskbarProgressState, ulong, ulong>? TaskbarProgressUpdated;
    public event Action? CloseRequested;
    public event Action? OpenMainStudioRequested;

    public TransferPopupViewModel(MinCoreBridge bridge, string taskId, bool defaultAutoClose)
    {
        _bridge = bridge;
        _taskId = taskId;
        _autoCloseOnComplete = defaultAutoClose;

        for (int i = 0; i < 40; i++) _speedRing.Enqueue(0);
        SpeedHistory = _speedRing.ToArray();

        _bridge.TelemetryReceived += OnTelemetryFrame;
        ThemeService.Instance.ThemeChanged += OnThemeChanged;
        _ = LoadInitialAsync();
    }

    private void OnThemeChanged(bool _) => Task?.RefreshLocalizedStrings();

    private async Task LoadInitialAsync()
    {
        try
        {
            var tasks = await _bridge.ListDownloadsAsync();
            var found = tasks.FirstOrDefault(t => t.Id == _taskId);
            if (found is not null)
            {
                ApplySnapshot(found);
                var logs = await _bridge.GetTaskLogsAsync(_taskId);
                SyncLogs(logs);
            }
        }
        catch { }
    }

    private void OnTelemetryFrame(TelemetryFrame frame)
    {
        var found = frame.Tasks.FirstOrDefault(t => t.Id == _taskId);
        if (found is null)
        {
            if (Task is not null)
            {
                StatusNotice = LocalizationService.Instance.Language == "vi"
                    ? "Tác vụ này đã bị xóa khỏi danh sách."
                    : "This task was removed from the list.";
            }
            return;
        }
        ApplySnapshot(found);
        if (frame.RecentLogs.TryGetValue(_taskId, out var logs))
        {
            SyncLogs(logs);
        }
    }

    private void ApplySnapshot(DownloadTaskSnapshot snap)
    {
        string? prevStatus = Task?.Status;
        if (Task is null)
        {
            Task = new DownloadItemViewModel(snap);
            if (snap.SpeedLimitBps is > 0)
            {
                SpeedLimitMbpsText = Formatters.FormatInvariantDouble(snap.SpeedLimitBps.Value / (1024.0 * 1024.0));
            }
        }
        else
        {
            Task.ApplySnapshot(snap);
        }

        WindowTitle = snap.Status == "downloading" && snap.SpeedBps > 0
            ? $"{Task.ProgressPercentText} · {Task.SpeedText} — {snap.FileName}"
            : $"{Task.ProgressPercentText} — {snap.FileName}";

        if (_speedRing.Count >= 40) _speedRing.Dequeue();
        _speedRing.Enqueue(snap.SpeedBps / (1024.0 * 1024.0));
        SpeedHistory = _speedRing.ToArray();
        if (snap.SpeedBps > PeakSpeedBps)
        {
            PeakSpeedBps = snap.SpeedBps;
            OnPropertyChanged(nameof(PeakSpeedDisplay));
        }
        OnPropertyChanged(nameof(SpeedLimitBadge));

        // Update Win32 ITaskbarList3 progress
        var tbState = snap.Status switch
        {
            "completed" => TaskbarProgressState.NoProgress,
            "paused" => TaskbarProgressState.Paused,
            "failed" => TaskbarProgressState.Error,
            "probing" or "merging_media" or "verifying_checksum" => TaskbarProgressState.Indeterminate,
            "downloading" => TaskbarProgressState.Normal,
            _ => TaskbarProgressState.NoProgress
        };
        ulong total = snap.TotalBytes ?? 100;
        ulong done = snap.TotalBytes is > 0 ? snap.DownloadedBytes : (ulong)(Task.ProgressRatio * 100);
        TaskbarProgressUpdated?.Invoke(tbState, done, Math.Max(1UL, total));

        // Handle transition to Completed
        if (prevStatus is not null && prevStatus != "completed" && snap.Status == "completed" && !_postCompletionTriggered)
        {
            _postCompletionTriggered = true;
            _ = HandlePostCompletionAsync();
        }
    }

    private async Task HandlePostCompletionAsync()
    {
        try
        {
            if (AutoOpenFile) await _bridge.OpenTaskFileAsync(_taskId);
            if (AutoOpenFolder) await _bridge.OpenTaskFolderAsync(_taskId);

            if (AutoCloseOnComplete)
            {
                await System.Threading.Tasks.Task.Delay(1200);
                CloseRequested?.Invoke();
            }
        }
        catch { }
    }

    private void SyncLogs(List<ConnectionLogEntry> items)
    {
        int start = Math.Max(0, items.Count - 60);
        int targetCount = items.Count - start;
        if (Logs.Count == targetCount && targetCount > 0 && Logs[0].TimestampMs == items[^1].TimestampMs && Logs[0].Message == items[^1].Message)
            return;
        Logs.Clear();
        for (int i = items.Count - 1; i >= start; i--)
            Logs.Add(items[i]);
    }

    partial void OnActiveTabChanged(string value)
    {
        OnPropertyChanged(nameof(IsStatusTab));
        OnPropertyChanged(nameof(IsLogsTab));
        OnPropertyChanged(nameof(IsSpeedTab));
        OnPropertyChanged(nameof(IsPostTab));
    }

    [RelayCommand]
    public void SetTab(string tab) => ActiveTab = tab;

    [RelayCommand]
    public void TogglePin() => IsPinned = !IsPinned;

    [RelayCommand]
    public void OpenMainStudio() => OpenMainStudioRequested?.Invoke();

    [RelayCommand]
    public void ClosePopup() => CloseRequested?.Invoke();

    [RelayCommand]
    public async Task TogglePauseResumeAsync()
    {
        if (Task is null) return;
        try
        {
            if (Task.CanPause) await _bridge.PauseDownloadAsync(_taskId);
            else await _bridge.ResumeDownloadAsync(_taskId);
        }
        catch (Exception ex) { StatusNotice = ex.Message; }
    }

    [RelayCommand]
    public async Task OpenFileAsync()
    {
        try { await _bridge.OpenTaskFileAsync(_taskId); }
        catch (Exception ex) { StatusNotice = ex.Message; }
    }

    [RelayCommand]
    public async Task OpenFolderAsync()
    {
        try { await _bridge.OpenTaskFolderAsync(_taskId); }
        catch (Exception ex) { StatusNotice = ex.Message; }
    }

    [RelayCommand]
    public async Task ApplySpeedLimitAsync(string? presetMbps)
    {
        string raw = presetMbps ?? SpeedLimitMbpsText;
        ulong? limitBps = null;
        if (!string.IsNullOrWhiteSpace(raw) &&
            Formatters.TryParseInvariantDouble(raw, out double mbps) &&
            mbps > 0)
        {
            limitBps = (ulong)(mbps * 1024.0 * 1024.0);
            SpeedLimitMbpsText = Formatters.FormatInvariantDouble(mbps);
        }
        else
        {
            SpeedLimitMbpsText = string.Empty;
        }

        try
        {
            await _bridge.SetTaskSpeedLimitAsync(_taskId, limitBps);
            StatusNotice = limitBps is > 0
                ? $"Giới hạn tốc độ: {Formatters.FormatSpeed(limitBps.Value)}"
                : "Đã đặt tốc độ không giới hạn (MAX)";
        }
        catch (Exception ex) { StatusNotice = ex.Message; }
    }

    public void ApplyShowcaseSnapshot(DownloadTaskSnapshot snap)
    {
        double[] wave =
        [
            46, 51, 55, 60, 58, 64, 68, 72, 74, 73,
            76, 79, 81, 84, 83, 86, 88, 90, 92, 94.2,
            91, 89, 87, 85, 86, 84, 83, 82, 84, 86,
            88, 85, 84, 83, 81, 82, 83, 82.8, 82.6, 82.4
        ];
        _speedRing.Clear();
        foreach (var v in wave) _speedRing.Enqueue(v);
        PeakSpeedBps = (ulong)(94.2 * 1024 * 1024);
        ApplySnapshot(snap);
        SpeedHistory = _speedRing.ToArray();
        OnPropertyChanged(nameof(PeakSpeedDisplay));
        OnPropertyChanged(nameof(SpeedLimitBadge));
    }

    public void Dispose()
    {
        _bridge.TelemetryReceived -= OnTelemetryFrame;
        ThemeService.Instance.ThemeChanged -= OnThemeChanged;
    }
}
