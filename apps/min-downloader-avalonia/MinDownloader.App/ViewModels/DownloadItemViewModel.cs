using System.Collections.ObjectModel;
using Avalonia.Media;
using CommunityToolkit.Mvvm.ComponentModel;
using MinDownloader.App.Models;
using MinDownloader.App.Services;
using MinDownloader.App.Utils;

namespace MinDownloader.App.ViewModels;

public sealed partial class SegmentTileViewModel : ObservableObject
{
    private static readonly IBrush BrushDone = new SolidColorBrush(Color.Parse("#10B981"));
    private static readonly IBrush BrushError = new SolidColorBrush(Color.Parse("#EF4444"));
    private static readonly IBrush BrushSplit = new SolidColorBrush(Color.Parse("#F59E0B"));
    private static readonly IBrush BrushActive = new SolidColorBrush(Color.Parse("#2563EB"));
    private static readonly IBrush BrushIdle = new SolidColorBrush(Color.Parse("#94A3B8"));

    public ushort Index { get; init; }
    public string Label => $"#{(Index + 1):D2}";

    [ObservableProperty] private double _percent;
    [ObservableProperty] private string _percentText = "0%";
    [ObservableProperty] private string _state = "idle";
    [ObservableProperty] private bool _wasSplit;
    [ObservableProperty] private string _speedText = "0 KB/s";
    [ObservableProperty] private string _rangeText = "";

    public IBrush AccentBrush => State switch
    {
        "completed" => BrushDone,
        "failed" or "retrying" => BrushError,
        _ when WasSplit => BrushSplit,
        "downloading" or "connecting" => BrushActive,
        _ => BrushIdle
    };

    public double BarWidthFraction => Math.Clamp(Percent / 100.0, 0.0, 1.0);

    public void UpdateFrom(SegmentSnapshot seg)
    {
        double len = seg.EndByte >= seg.StartByte ? (double)(seg.EndByte - seg.StartByte + 1) : 1.0;
        double done = seg.CurrentByte >= seg.StartByte ? (double)(seg.CurrentByte - seg.StartByte) : 0.0;
        double pct = seg.State == "completed" ? 100.0 : Math.Clamp((done / len) * 100.0, 0.0, 100.0);
        double rounded = Math.Round(pct);

        bool accentDirty = false;
        if (Math.Abs(Percent - rounded) > 0.1)
        {
            Percent = rounded;
            PercentText = $"{rounded:F0}%";
            OnPropertyChanged(nameof(BarWidthFraction));
        }
        if (State != seg.State)
        {
            State = seg.State;
            accentDirty = true;
        }
        if (WasSplit != seg.WasSplit)
        {
            WasSplit = seg.WasSplit;
            accentDirty = true;
        }
        string spd = Formatters.FormatSpeed(seg.SpeedBps);
        if (SpeedText != spd) SpeedText = spd;

        string rng = $"{Formatters.FormatBytes(seg.StartByte)} - {Formatters.FormatBytes(seg.EndByte)}";
        if (RangeText != rng) RangeText = rng;

        if (accentDirty) OnPropertyChanged(nameof(AccentBrush));
    }
}

/// <summary>
/// In-place diffed download row ViewModel.
/// Only changed properties trigger UI notifications — idle rows emit ZERO PropertyChanged events on telemetry ticks!
/// </summary>
public sealed partial class DownloadItemViewModel : ObservableObject
{
    private static readonly IBrush PillBgAmber = new SolidColorBrush(Color.Parse("#2AF59E0B"));
    private static readonly IBrush PillBgBlue = new SolidColorBrush(Color.Parse("#293B82F6"));
    private static readonly IBrush PillBgPurple = new SolidColorBrush(Color.Parse("#2B8B5CF6"));
    private static readonly IBrush PillBgRed = new SolidColorBrush(Color.Parse("#2BEF4444"));
    private static readonly IBrush PillBgGreen = new SolidColorBrush(Color.Parse("#2410B981"));
    private static readonly IBrush PillBgSlate = new SolidColorBrush(Color.Parse("#2464748B"));

    private static readonly IBrush FgAmberDark = new SolidColorBrush(Color.Parse("#FBBF24"));
    private static readonly IBrush FgAmberLight = new SolidColorBrush(Color.Parse("#D97706"));
    private static readonly IBrush FgBlueDark = new SolidColorBrush(Color.Parse("#60A5FA"));
    private static readonly IBrush FgBlueLight = new SolidColorBrush(Color.Parse("#2563EB"));
    private static readonly IBrush FgPurpleDark = new SolidColorBrush(Color.Parse("#C4B5FD"));
    private static readonly IBrush FgPurpleLight = new SolidColorBrush(Color.Parse("#7C3AED"));
    private static readonly IBrush FgRedDark = new SolidColorBrush(Color.Parse("#F87171"));
    private static readonly IBrush FgRedLight = new SolidColorBrush(Color.Parse("#DC2626"));
    private static readonly IBrush FgGreenDark = new SolidColorBrush(Color.Parse("#34D399"));
    private static readonly IBrush FgGreenLight = new SolidColorBrush(Color.Parse("#059669"));
    private static readonly IBrush FgSlateDark = new SolidColorBrush(Color.Parse("#94A3B8"));
    private static readonly IBrush FgSlateLight = new SolidColorBrush(Color.Parse("#64748B"));

    public string Id { get; }
    public DownloadTaskSnapshot Snapshot { get; private set; }

    [ObservableProperty] private string _url = string.Empty;
    [ObservableProperty] private string _domain = string.Empty;
    [ObservableProperty] private string _fileName = string.Empty;
    [ObservableProperty] private string _saveDir = string.Empty;
    [ObservableProperty] private string _category = "other";
    [ObservableProperty] private ulong? _totalBytes;
    [ObservableProperty] private ulong _downloadedBytes;
    [ObservableProperty] private ulong _speedBps;
    [ObservableProperty] private ulong? _etaSeconds;
    [ObservableProperty] private bool _resumable;
    [ObservableProperty] private string _status = "queued";
    [ObservableProperty] private string? _queueId;
    [ObservableProperty] private ushort _activeConnections;
    [ObservableProperty] private ushort _maxConnections;
    [ObservableProperty] private ulong? _speedLimitBps;
    [ObservableProperty] private bool _isMediaStream;
    [ObservableProperty] private string? _checksumAlgo;
    [ObservableProperty] private string? _computedChecksum;
    [ObservableProperty] private bool? _checksumVerified;
    [ObservableProperty] private string? _errorMessage;
    [ObservableProperty] private long _createdAtMs;
    [ObservableProperty] private string? _postAction;
    [ObservableProperty] private string? _avScanStatus;
    [ObservableProperty] private string? _extractedDir;

    [ObservableProperty] private bool _isChecked;
    [ObservableProperty] private bool _isSelected;
    [ObservableProperty] private double _progressRatio;
    [ObservableProperty] private string _progressPercentText = "0%";
    [ObservableProperty] private string _sizeSummary = "—";
    [ObservableProperty] private string _speedText = "—";
    [ObservableProperty] private string _etaText = "—";
    [ObservableProperty] private string _connectionsText = "0";
    [ObservableProperty] private bool _hasDynamicSplit;
    [ObservableProperty] private IReadOnlyList<SegmentSnapshot> _segments = [];

    public ObservableCollection<SegmentTileViewModel> SegmentTiles { get; } = [];

    public DownloadItemViewModel(DownloadTaskSnapshot initial)
    {
        Id = initial.Id;
        Snapshot = initial;
        ApplySnapshot(initial, force: true);
    }

    public bool IsDownloading => Status is "downloading" or "probing" or "merging_media" or "verifying_checksum";
    public bool IsPaused => Status == "paused";
    public bool IsCompleted => Status == "completed";
    public bool IsFailed => Status == "failed";
    public bool IsIndeterminate => Status is "probing" or "merging_media" or "verifying_checksum";
    public bool CanPause => IsDownloading;
    public bool CanResume => Status is "paused" or "queued" or "failed";
    public bool HasSpeed => IsDownloading && SpeedBps > 0;
    public bool IsSingleStream => !IsMediaStream && (MaxConnections <= 1 || !Resumable || Segments.Count <= 1);
    public bool ShowSegmentMatrix => !IsMediaStream && Segments.Count > 1;
    public bool ShowSingleStreamCard => !ShowSegmentMatrix;
    public double ProgressPercentNumeric => Math.Clamp(ProgressRatio * 100.0, 0.0, 100.0);
    public bool ShowSegmentRibbon => Status is "downloading" or "paused" or "failed" or "merging_media" or "verifying_checksum" || Segments.Count > 1;
    public bool HasChecksumBadge => ChecksumVerified is not null;
    public bool HasMediaBadge => IsMediaStream;
    public bool HasSplitBadge => IsDownloading && HasDynamicSplit;
    public bool HasError => !string.IsNullOrWhiteSpace(ErrorMessage) && Status == "failed";
    public bool IsZipFile => FileName.EndsWith(".zip", StringComparison.OrdinalIgnoreCase);

    public string StreamModeBadge
    {
        get
        {
            var lang = LocalizationService.Instance.Language;
            if (IsMediaStream) return "HLS / Media";
            if (IsSingleStream) return lang == "vi" ? "Đơn luồng" : "Single";
            return "Range";
        }
    }

    public IBrush StreamModeBadgeBg => IsMediaStream
        ? PillBgPurple
        : IsSingleStream
            ? PillBgBlue
            : PillBgGreen;

    public IBrush StreamModeBadgeFg
    {
        get
        {
            bool dark = ThemeService.Instance.IsDarkEffective;
            if (IsMediaStream) return dark ? FgPurpleDark : FgPurpleLight;
            if (IsSingleStream) return dark ? FgBlueDark : FgBlueLight;
            return dark ? FgGreenDark : FgGreenLight;
        }
    }

    public string StreamModeTitle
    {
        get
        {
            var lang = LocalizationService.Instance.Language;
            if (IsMediaStream)
                return lang == "vi" ? "Luồng phát trực tuyến HLS / Media" : "Continuous HLS / Media Stream";
            return lang == "vi" ? "Chế độ Đơn luồng (Không tách đoạn)" : "Single-Stream Mode (No Split)";
        }
    }

    public string StreamModeDescription
    {
        get
        {
            var lang = LocalizationService.Instance.Language;
            if (IsMediaStream)
            {
                return lang == "vi"
                    ? "Tải trực tiếp các mảnh luồng media và tự động ghép FFmpeg lossless — không chia 16 ô phân đoạn giả."
                    : "Downloads media stream chunks directly and remuxes losslessly via FFmpeg without synthetic byte-range splits.";
            }
            return lang == "vi"
                ? "Tự động phát hiện máy chủ chỉ hỗ trợ 1 luồng đồng thời — tải xuyên suốt liên tục không tách phân đoạn."
                : "Auto-detected single-connection server — streaming continuously without segment splitting.";
        }
    }
    public bool HasAvBadge => !string.IsNullOrWhiteSpace(AvScanStatus);
    public bool HasExtractedDir => !string.IsNullOrWhiteSpace(ExtractedDir);

    public string ChecksumVerdictBadge => ChecksumVerified switch
    {
        true => LocalizationService.Instance["Checksum.Match"],
        false => LocalizationService.Instance["Checksum.Mismatch"],
        null when !string.IsNullOrWhiteSpace(ComputedChecksum) => LocalizationService.Instance["Checksum.Computed"],
        _ => string.Empty
    };

    public string StatusPillText
    {
        get
        {
            var loc = LocalizationService.Instance;
            return Status switch
            {
                "probing" => loc["Status.Probing"],
                "queued" => loc["Status.Queued"],
                "downloading" when HasDynamicSplit => loc.Language == "vi" ? "Chẻ luồng" : "Splitting",
                "downloading" when ActiveConnections >= 8 => loc.Language == "vi" ? "Siêu tốc" : "Turbo",
                "downloading" => loc["Status.Downloading"],
                "merging_media" => loc["Status.Merging"],
                "verifying_checksum" => loc["Status.Verifying"],
                "paused" => loc["Status.Paused"],
                "completed" when ChecksumVerified == true => loc["Status.HashMatch"],
                "completed" when ChecksumVerified == false => loc["Status.HashMismatch"],
                "completed" => loc["Status.Completed"],
                "failed" => loc["Status.Failed"],
                _ => Status
            };
        }
    }

    public IBrush StatusPillBackground => Status switch
    {
        "downloading" when HasDynamicSplit => PillBgAmber,
        "downloading" => PillBgBlue,
        "merging_media" or "verifying_checksum" => PillBgPurple,
        "paused" => PillBgAmber,
        "completed" when ChecksumVerified == false => PillBgRed,
        "completed" => PillBgGreen,
        "failed" => PillBgRed,
        _ => PillBgSlate
    };

    public IBrush StatusPillForeground
    {
        get
        {
            bool dark = ThemeService.Instance.IsDarkEffective;
            return Status switch
            {
                "downloading" when HasDynamicSplit => dark ? FgAmberDark : FgAmberLight,
                "downloading" => dark ? FgBlueDark : FgBlueLight,
                "merging_media" or "verifying_checksum" => dark ? FgPurpleDark : FgPurpleLight,
                "paused" => dark ? FgAmberDark : FgAmberLight,
                "completed" when ChecksumVerified == false => dark ? FgRedDark : FgRedLight,
                "completed" => dark ? FgGreenDark : FgGreenLight,
                "failed" => dark ? FgRedDark : FgRedLight,
                _ => dark ? FgSlateDark : FgSlateLight
            };
        }
    }

    public IBrush RightMetricBrush
    {
        get
        {
            bool dark = ThemeService.Instance.IsDarkEffective;
            return Status switch
            {
                "completed" => dark ? FgGreenDark : FgGreenLight,
                "paused" => dark ? FgAmberDark : FgAmberLight,
                "failed" => dark ? FgRedDark : FgRedLight,
                _ => dark ? FgGreenDark : FgGreenLight
            };
        }
    }

    public string PrimaryRightMetric => Status switch
    {
        "completed" => "100%",
        "paused" => ProgressPercentText,
        "failed" => LocalizationService.Instance["Status.Failed"],
        "downloading" => SpeedBps > 0 ? SpeedText : ProgressPercentText,
        _ => ProgressPercentText
    };

    public string SecondaryRightMetric => Status switch
    {
        "downloading" when EtaSeconds is not null => $"{ProgressPercentText} · {EtaText}",
        "downloading" => ProgressPercentText,
        "completed" => Formatters.FormatBytes(TotalBytes ?? DownloadedBytes),
        "paused" => LocalizationService.Instance["Status.Paused"],
        "queued" => LocalizationService.Instance["Status.Queued"],
        "failed" => ErrorMessage is { Length: > 0 } err ? (err.Length > 34 ? err[..34] + "…" : err) : "",
        _ => ""
    };

    public string MetaLineText
    {
        get
        {
            var lang = LocalizationService.Instance.Language;
            string threadWord = lang == "vi" ? "luồng" : "threads";
            if (Status == "completed")
            {
                string doneWord = lang == "vi" ? "Hoàn tất" : "Completed";
                return $"{Domain}  ·  {Formatters.FormatBytes(TotalBytes ?? DownloadedBytes)}  ·  {doneWord}";
            }
            if (IsDownloading && ActiveConnections > 0)
            {
                if (MaxConnections <= 1)
                {
                    return $"{Domain}  ·  {SizeSummary}  ·  1 {threadWord}";
                }
                return $"{Domain}  ·  {SizeSummary}  ·  {ActiveConnections}/{MaxConnections} {threadWord}";
            }
            return $"{Domain}  ·  {SizeSummary}";
        }
    }

    public void RefreshLocalizedStrings()
    {
        OnPropertyChanged(nameof(StatusPillText));
        OnPropertyChanged(nameof(StatusPillForeground));
        OnPropertyChanged(nameof(RightMetricBrush));
        OnPropertyChanged(nameof(PrimaryRightMetric));
        OnPropertyChanged(nameof(SecondaryRightMetric));
        OnPropertyChanged(nameof(MetaLineText));
        OnPropertyChanged(nameof(StreamModeBadge));
        OnPropertyChanged(nameof(StreamModeBadgeFg));
        OnPropertyChanged(nameof(StreamModeTitle));
        OnPropertyChanged(nameof(StreamModeDescription));
    }

    /// <summary>
    /// Diffs the incoming snapshot in place. Returns true if any visual field changed.
    /// </summary>
    public bool ApplySnapshot(DownloadTaskSnapshot s, bool force = false)
    {
        Snapshot = s;
        bool changed = force;
        bool statusOrDerivedChanged = force;

        if (force || Url != s.Url)
        {
            Url = s.Url;
            Domain = Formatters.ExtractDomain(s.FinalUrl ?? s.Url);
            changed = true;
            statusOrDerivedChanged = true;
        }
        if (force || FileName != s.FileName) { FileName = s.FileName; changed = true; }
        if (force || SaveDir != s.SaveDir) { SaveDir = s.SaveDir; changed = true; }
        if (force || Category != s.Category) { Category = s.Category; changed = true; }
        if (force || TotalBytes != s.TotalBytes) { TotalBytes = s.TotalBytes; changed = true; statusOrDerivedChanged = true; }
        if (force || DownloadedBytes != s.DownloadedBytes) { DownloadedBytes = s.DownloadedBytes; changed = true; statusOrDerivedChanged = true; }
        if (force || SpeedBps != s.SpeedBps) { SpeedBps = s.SpeedBps; changed = true; statusOrDerivedChanged = true; }
        if (force || EtaSeconds != s.EtaSeconds) { EtaSeconds = s.EtaSeconds; changed = true; statusOrDerivedChanged = true; }
        if (force || Resumable != s.Resumable) { Resumable = s.Resumable; changed = true; statusOrDerivedChanged = true; }
        if (force || Status != s.Status) { Status = s.Status; changed = true; statusOrDerivedChanged = true; }
        if (force || QueueId != s.QueueId) { QueueId = s.QueueId; changed = true; }
        if (force || ActiveConnections != s.ActiveConnections) { ActiveConnections = s.ActiveConnections; changed = true; statusOrDerivedChanged = true; }
        if (force || MaxConnections != s.MaxConnections) { MaxConnections = s.MaxConnections; changed = true; statusOrDerivedChanged = true; }
        if (force || SpeedLimitBps != s.SpeedLimitBps) { SpeedLimitBps = s.SpeedLimitBps; changed = true; }
        if (force || IsMediaStream != s.IsMediaStream) { IsMediaStream = s.IsMediaStream; changed = true; statusOrDerivedChanged = true; }
        if (force || ChecksumAlgo != s.ChecksumAlgo) { ChecksumAlgo = s.ChecksumAlgo; changed = true; }
        if (force || ComputedChecksum != s.ComputedChecksum) { ComputedChecksum = s.ComputedChecksum; changed = true; }
        if (force || ChecksumVerified != s.ChecksumVerified) { ChecksumVerified = s.ChecksumVerified; changed = true; statusOrDerivedChanged = true; }
        if (force || ErrorMessage != s.ErrorMessage) { ErrorMessage = s.ErrorMessage; changed = true; statusOrDerivedChanged = true; }
        if (force || CreatedAtMs != s.CreatedAtMs) { CreatedAtMs = s.CreatedAtMs; changed = true; }
        if (force || PostAction != s.PostAction) { PostAction = s.PostAction; changed = true; }
        if (force || AvScanStatus != s.AvScanStatus) { AvScanStatus = s.AvScanStatus; changed = true; statusOrDerivedChanged = true; }
        if (force || ExtractedDir != s.ExtractedDir) { ExtractedDir = s.ExtractedDir; changed = true; statusOrDerivedChanged = true; }

        bool splitNow = false;
        for (int i = 0; i < s.Segments.Count; i++)
        {
            if (s.Segments[i].WasSplit) { splitNow = true; break; }
        }
        if (force || HasDynamicSplit != splitNow)
        {
            HasDynamicSplit = splitNow;
            changed = true;
            statusOrDerivedChanged = true;
        }

        // Only update segments list & tiles if segments actually changed
        if (force || SegmentsChanged(Segments, s.Segments))
        {
            Segments = s.Segments;
            SyncSegmentTiles(s.Segments);
            changed = true;
            statusOrDerivedChanged = true;
        }

        if (statusOrDerivedChanged)
        {
            double newRatio = Formatters.ComputeProgressRatio(DownloadedBytes, TotalBytes, Status);
            if (force || Math.Abs(ProgressRatio - newRatio) > 0.0005) ProgressRatio = newRatio;

            string pctStr = $"{Math.Round(newRatio * 100.0, 1):0.#}%";
            if (force || ProgressPercentText != pctStr) ProgressPercentText = pctStr;

            string sizeStr = TotalBytes is > 0
                ? $"{Formatters.FormatBytes(DownloadedBytes)} / {Formatters.FormatBytes(TotalBytes.Value)}"
                : Formatters.FormatBytes(DownloadedBytes);
            if (force || SizeSummary != sizeStr) SizeSummary = sizeStr;

            string spdStr = SpeedBps > 0 ? Formatters.FormatSpeed(SpeedBps) : "0 KB/s";
            if (force || SpeedText != spdStr) SpeedText = spdStr;

            string etaStr = Formatters.FormatEta(EtaSeconds);
            if (force || EtaText != etaStr) EtaText = etaStr;

            string connStr = MaxConnections <= 1
                ? (ActiveConnections > 0 ? "1" : "0")
                : $"{ActiveConnections}/{MaxConnections}";
            if (force || ConnectionsText != connStr) ConnectionsText = connStr;

            OnPropertyChanged(nameof(IsDownloading));
            OnPropertyChanged(nameof(IsPaused));
            OnPropertyChanged(nameof(IsCompleted));
            OnPropertyChanged(nameof(IsFailed));
            OnPropertyChanged(nameof(IsIndeterminate));
            OnPropertyChanged(nameof(CanPause));
            OnPropertyChanged(nameof(CanResume));
            OnPropertyChanged(nameof(HasSpeed));
            OnPropertyChanged(nameof(IsSingleStream));
            OnPropertyChanged(nameof(ShowSegmentMatrix));
            OnPropertyChanged(nameof(ShowSingleStreamCard));
            OnPropertyChanged(nameof(ProgressPercentNumeric));
            OnPropertyChanged(nameof(ShowSegmentRibbon));
            OnPropertyChanged(nameof(StreamModeBadge));
            OnPropertyChanged(nameof(StreamModeBadgeBg));
            OnPropertyChanged(nameof(StreamModeBadgeFg));
            OnPropertyChanged(nameof(StreamModeTitle));
            OnPropertyChanged(nameof(StreamModeDescription));
            OnPropertyChanged(nameof(HasChecksumBadge));
            OnPropertyChanged(nameof(HasMediaBadge));
            OnPropertyChanged(nameof(HasSplitBadge));
            OnPropertyChanged(nameof(HasError));
            OnPropertyChanged(nameof(IsZipFile));
            OnPropertyChanged(nameof(HasAvBadge));
            OnPropertyChanged(nameof(HasExtractedDir));
            OnPropertyChanged(nameof(ChecksumVerdictBadge));
            OnPropertyChanged(nameof(StatusPillText));
            OnPropertyChanged(nameof(StatusPillBackground));
            OnPropertyChanged(nameof(StatusPillForeground));
            OnPropertyChanged(nameof(RightMetricBrush));
            OnPropertyChanged(nameof(PrimaryRightMetric));
            OnPropertyChanged(nameof(SecondaryRightMetric));
            OnPropertyChanged(nameof(MetaLineText));
        }

        return changed;
    }

    private void SyncSegmentTiles(List<SegmentSnapshot> segs)
    {
        // Support up to 32 parallel segment tiles cleanly in the inspector
        int target = Math.Min(segs.Count, 32);
        while (SegmentTiles.Count > target)
            SegmentTiles.RemoveAt(SegmentTiles.Count - 1);

        for (int i = 0; i < target; i++)
        {
            if (i < SegmentTiles.Count)
            {
                SegmentTiles[i].UpdateFrom(segs[i]);
            }
            else
            {
                var tile = new SegmentTileViewModel { Index = segs[i].Index };
                tile.UpdateFrom(segs[i]);
                SegmentTiles.Add(tile);
            }
        }
    }

    private static bool SegmentsChanged(IReadOnlyList<SegmentSnapshot> prev, List<SegmentSnapshot> next)
    {
        if (prev.Count != next.Count) return true;
        for (int i = 0; i < prev.Count; i++)
        {
            var a = prev[i];
            var b = next[i];
            if (a.CurrentByte != b.CurrentByte || a.EndByte != b.EndByte || a.State != b.State ||
                a.SpeedBps != b.SpeedBps || a.WasSplit != b.WasSplit)
            {
                return true;
            }
        }
        return false;
    }
}
