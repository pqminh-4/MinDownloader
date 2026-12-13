using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using MinDownloader.App.Models;
using MinDownloader.App.Services;
using MinDownloader.App.Utils;

namespace MinDownloader.App.ViewModels;

public sealed partial class CaptureWindowViewModel : ObservableObject
{
    private readonly MinCoreBridge _bridge;
    private readonly CapturedEventEnvelope _envelope;
    private bool _sessionDismissed;

    [ObservableProperty] private string _url;
    [ObservableProperty] private string _fileName = "";
    [ObservableProperty] private string _saveDir = "";
    [ObservableProperty] private string _category = "other";
    [ObservableProperty] private ushort _maxConnections = 16;
    [ObservableProperty] private string _speedLimitMbps = "";
    [ObservableProperty] private bool _isMediaMode;
    [ObservableProperty] private bool _isProbing;
    [ObservableProperty] private bool _isSubmitting;
    [ObservableProperty] private string? _errorMessage;
    [ObservableProperty] private string _sizeBadge = "—";
    [ObservableProperty] private string _diskFreeBadge = "—";
    [ObservableProperty] private bool _resumable = true;

    // Media fields
    [ObservableProperty] private MediaProbeResult? _mediaProbe;
    [ObservableProperty] private MediaFormatOption? _selectedFormat;
    [ObservableProperty] private bool _audioOnly;
    [ObservableProperty] private bool _embedSubtitles = true;
    [ObservableProperty] private bool _embedChapters = true;
    [ObservableProperty] private string _outputContainer = "mkv";

    public ObservableCollection<MediaFormatOption> MediaFormats { get; } = [];
    public string SourceBadge => _envelope.Source switch
    {
        "extension" => "Chrome / Edge",
        "clipboard" => "Clipboard",
        "dropzone" => "Mini Dropzone",
        _ => "Manual"
    };
    public string ResumableBadge => Resumable ? "Đa luồng HTTP 206" : "1 luồng tuần tự";
    public string DisplayFileName => string.IsNullOrWhiteSpace(FileName) ? "Đang phân tích liên kết..." : FileName;
    public bool IsConn4 => MaxConnections == 4;
    public bool IsConn8 => MaxConnections == 8;
    public bool IsConn16 => MaxConnections == 16;
    public bool IsConn32 => MaxConnections == 32;

    partial void OnFileNameChanged(string value) => OnPropertyChanged(nameof(DisplayFileName));
    partial void OnResumableChanged(bool value) => OnPropertyChanged(nameof(ResumableBadge));
    partial void OnMaxConnectionsChanged(ushort value)
    {
        OnPropertyChanged(nameof(IsConn4));
        OnPropertyChanged(nameof(IsConn8));
        OnPropertyChanged(nameof(IsConn16));
        OnPropertyChanged(nameof(IsConn32));
    }

    public event Action<string>? PromotedToTransfer;
    public event Action? Dismissed;

    public CaptureWindowViewModel(MinCoreBridge bridge, CapturedEventEnvelope envelope, AppSettings settings, bool autoProbe = true)
    {
        _bridge = bridge;
        _envelope = envelope;
        _isMediaMode = envelope.Payload.IsMediaStream == true;
        _url = _isMediaMode && !string.IsNullOrWhiteSpace(envelope.Payload.PageUrl)
            ? envelope.Payload.PageUrl!
            : envelope.Payload.Url;
        _fileName = envelope.Payload.FileName ?? string.Empty;
        _saveDir = settings.DefaultSaveDir;
        _maxConnections = settings.DefaultMaxConnections;

        if (autoProbe) _ = ProbeAsync();
    }

    partial void OnAudioOnlyChanged(bool value)
    {
        if (MediaFormats.Count == 0) return;
        if (value)
        {
            var audioFmt = MediaFormats.FirstOrDefault(f => f.IsAudioOnly);
            if (audioFmt is not null) SelectedFormat = audioFmt;
            OutputContainer = "m4a";
        }
        else
        {
            var videoFmt = MediaFormats.FirstOrDefault(f => !f.IsAudioOnly);
            if (videoFmt is not null) SelectedFormat = videoFmt;
            OutputContainer = "mkv";
        }
    }

    [RelayCommand]
    public async Task ProbeAsync()
    {
        if (string.IsNullOrWhiteSpace(Url)) return;
        IsProbing = true;
        ErrorMessage = null;
        try
        {
            if (IsMediaMode)
            {
                var res = await _bridge.ProbeMediaUrlAsync(
                    Url.Trim(),
                    _envelope.Payload.Cookies,
                    _envelope.Payload.Referer,
                    _envelope.Payload.SniffedSubtitles);
                MediaProbe = res;
                if (string.IsNullOrWhiteSpace(FileName) && !string.IsNullOrWhiteSpace(res.Title))
                    FileName = res.Title;
                MediaFormats.Clear();
                foreach (var fmt in res.Formats) MediaFormats.Add(fmt);
                SelectedFormat = MediaFormats.FirstOrDefault();
                SizeBadge = res.DurationSeconds is > 0 ? Formatters.FormatDuration(res.DurationSeconds) : "Stream";
            }
            else
            {
                var res = await _bridge.ProbeUrlAsync(new ProbeUrlRequest
                {
                    Url = Url.Trim(),
                    Referer = _envelope.Payload.Referer,
                    UserAgent = _envelope.Payload.UserAgent,
                    Cookies = _envelope.Payload.Cookies
                });
                if (!string.IsNullOrWhiteSpace(res.SuggestedFileName)) FileName = res.SuggestedFileName;
                if (!string.IsNullOrWhiteSpace(res.DefaultSaveDir)) SaveDir = res.DefaultSaveDir;
                Category = res.Category;
                Resumable = res.Resumable;
                SizeBadge = Formatters.FormatBytes(res.TotalBytes, "Unknown");
                DiskFreeBadge = Formatters.FormatBytes(res.DiskFreeBytes, "—");
            }
        }
        catch (Exception ex)
        {
            ErrorMessage = ex.Message;
        }
        finally
        {
            IsProbing = false;
        }
    }

    [RelayCommand]
    public async Task ToggleModeAsync()
    {
        IsMediaMode = !IsMediaMode;
        await ProbeAsync();
    }

    [RelayCommand]
    public async Task SetModeAsync(string mode)
    {
        bool wantMedia = string.Equals(mode, "media", StringComparison.OrdinalIgnoreCase);
        if (IsMediaMode == wantMedia) return;
        IsMediaMode = wantMedia;
        await ProbeAsync();
    }

    [RelayCommand]
    public void SetConnections(string countStr)
    {
        if (ushort.TryParse(countStr, out ushort n))
            MaxConnections = (ushort)Math.Clamp((int)n, 1, 32);
    }

    public void ApplyShowcasePreview()
    {
        Url = "https://cdn.epicgames.com/builds/unreal-engine-5.6-win64.zip";
        FileName = "unreal-engine-5.6-win64.zip";
        SaveDir = @"D:\Downloads\Compressed";
        Category = "compressed";
        Resumable = true;
        MaxConnections = 16;
        SizeBadge = "24.20 GB";
        DiskFreeBadge = "Trống 214.8 GB";
        IsProbing = false;
        ErrorMessage = null;
    }

    [RelayCommand]
    public Task DownloadNowAsync() => SubmitAsync(startImmediately: true);

    [RelayCommand]
    public Task DownloadLaterAsync() => SubmitAsync(startImmediately: false);

    private async Task SubmitAsync(bool startImmediately)
    {
        if (IsSubmitting || string.IsNullOrWhiteSpace(Url)) return;
        IsSubmitting = true;
        ErrorMessage = null;
        try
        {
            ulong? limitBps = null;
            if (Formatters.TryParseInvariantDouble(SpeedLimitMbps, out double mbps) && mbps > 0)
                limitBps = (ulong)(mbps * 1024 * 1024);

            var selectedSubIds = IsMediaMode && EmbedSubtitles && MediaProbe is not null
                ? MediaProbe.SubtitleTracks.Select(s => s.Id).ToList()
                : null;
            var selectedAudioIds = IsMediaMode && MediaProbe is not null && MediaProbe.AudioTracks.Count > 0
                ? MediaProbe.AudioTracks.Where(a => a.IsDefault).Select(a => a.Id).DefaultIfEmpty(MediaProbe.AudioTracks[0].Id).ToList()
                : null;

            var req = new AddDownloadRequest
            {
                Url = Url.Trim(),
                FileName = string.IsNullOrWhiteSpace(FileName) ? null : FileName.Trim(),
                SaveDir = string.IsNullOrWhiteSpace(SaveDir) ? null : SaveDir.Trim(),
                Category = Category,
                MaxConnections = MaxConnections,
                StartImmediately = startImmediately,
                SpeedLimitBps = limitBps,
                Referer = _envelope.Payload.Referer,
                UserAgent = _envelope.Payload.UserAgent,
                Cookies = _envelope.Payload.Cookies,
                IsMediaStream = IsMediaMode,
                MediaFormatId = IsMediaMode ? (AudioOnly && SelectedFormat is { IsAudioOnly: false } ? "bestaudio" : SelectedFormat?.FormatId) : null,
                AudioOnly = IsMediaMode ? AudioOnly : null,
                EmbedSubtitles = IsMediaMode ? EmbedSubtitles : null,
                EmbedChapters = IsMediaMode ? EmbedChapters : null,
                OutputContainer = IsMediaMode ? OutputContainer : null,
                SelectedAudioTrackIds = selectedAudioIds,
                SelectedSubtitleIds = selectedSubIds,
                SniffedSubtitles = IsMediaMode ? _envelope.Payload.SniffedSubtitles : null
            };

            var created = await _bridge.AddDownloadAsync(req);
            DismissSessionOnce();

            if (startImmediately)
                PromotedToTransfer?.Invoke(created.Id);
            else
                Dismissed?.Invoke();
        }
        catch (Exception ex)
        {
            ErrorMessage = ex.Message;
        }
        finally
        {
            IsSubmitting = false;
        }
    }

    public void DismissSessionOnce()
    {
        if (_sessionDismissed) return;
        _sessionDismissed = true;
        if (!string.IsNullOrEmpty(_envelope.CaptureId))
            _ = _bridge.DismissCaptureSessionAsync(_envelope.CaptureId);
    }

    [RelayCommand]
    public void Cancel()
    {
        DismissSessionOnce();
        Dismissed?.Invoke();
    }
}
