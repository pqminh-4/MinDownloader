using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using MinDownloader.App.Models;
using MinDownloader.App.Services;
using MinDownloader.App.Utils;

namespace MinDownloader.App.ViewModels;

public sealed partial class MiniDropzoneViewModel : ObservableObject, IDisposable
{
    private readonly MinCoreBridge _bridge;
    private readonly SpeedHistorySampler _speedSampler = new(capacity: 30, bucketIntervalMs: 1000);

    [ObservableProperty] private ulong _totalSpeedBps;
    [ObservableProperty] private string _speedLabel = "0 KB/s";
    [ObservableProperty] private int _activeCount;
    [ObservableProperty] private string _statusSubtext = "Sẵn sàng nhận liên kết";
    [ObservableProperty] private double _aggregateProgress;
    [ObservableProperty] private bool _isDragHover;
    [ObservableProperty] private IReadOnlyList<double> _speedHistory = [];

    public event Action? HideRequested;
    public event Action? OpenMainRequested;

    public MiniDropzoneViewModel(MinCoreBridge bridge)
    {
        _bridge = bridge;
        SpeedHistory = _speedSampler.Snapshot();
        _bridge.TelemetryReceived += OnTelemetryFrame;
    }

    private void OnTelemetryFrame(TelemetryFrame frame)
    {
        TotalSpeedBps = frame.TotalDownloadSpeedBps;
        SpeedLabel = frame.TotalDownloadSpeedBps > 0 ? Formatters.FormatSpeed(frame.TotalDownloadSpeedBps) : "0 KB/s";
        ActiveCount = frame.ActiveTaskCount;

        SpeedHistory = _speedSampler.Record(frame.TotalDownloadSpeedBps, Environment.TickCount64);

        ulong sumDone = 0, sumTotal = 0;
        foreach (var t in frame.Tasks)
        {
            if (t.Status is "downloading" or "merging_media" or "verifying_checksum")
            {
                sumDone += t.DownloadedBytes;
                sumTotal += t.TotalBytes ?? t.DownloadedBytes;
            }
        }
        AggregateProgress = sumTotal > 0 ? Math.Clamp((double)sumDone / sumTotal, 0, 1) : 0;

        var loc = LocalizationService.Instance;
        StatusSubtext = ActiveCount > 0
            ? $"{ActiveCount} {loc["Mini.ActiveUnit"]} · {AggregateProgress * 100:F0}%"
            : loc["Mini.IdleReady"];
    }

    public async Task CaptureUrlAsync(string rawText)
    {
        var url = Formatters.ExtractFirstHttpUrl(rawText);
        if (url is null) return;
        try
        {
            await _bridge.CaptureExternalUrlAsync(url, "dropzone");
        }
        catch { }
    }

    [RelayCommand]
    public void Hide() => HideRequested?.Invoke();

    [RelayCommand]
    public void OpenMain() => OpenMainRequested?.Invoke();

    public void Dispose()
    {
        _bridge.TelemetryReceived -= OnTelemetryFrame;
    }
}
