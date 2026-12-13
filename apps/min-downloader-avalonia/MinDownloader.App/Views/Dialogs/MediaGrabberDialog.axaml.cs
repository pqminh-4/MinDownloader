using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Media;
using Avalonia.Platform.Storage;
using Avalonia.VisualTree;
using CommunityToolkit.Mvvm.ComponentModel;
using MinDownloader.App.Models;
using MinDownloader.App.Services;
using MinDownloader.App.Utils;

namespace MinDownloader.App.Views.Dialogs;

public sealed partial class SelectableTrackItem : ObservableObject
{
    public string Id { get; init; } = string.Empty;
    public string Label { get; init; } = string.Empty;
    [ObservableProperty] private bool _isSelected = true;
}

public sealed partial class SelectablePlaylistEntry : ObservableObject
{
    public PlaylistEntry Entry { get; }
    public string DisplayTitle => $"#{Entry.Index:D2}  {Entry.Title}";
    public string DurationText => Formatters.FormatDuration(Entry.DurationSeconds);
    [ObservableProperty] private bool _isSelected = true;

    public SelectablePlaylistEntry(PlaylistEntry entry) => Entry = entry;
}

public sealed class DisplayMediaFormatItem
{
    public MediaFormatOption Option { get; }

    public string ResolutionBadge
    {
        get
        {
            if (Option.IsAudioOnly) return "AUDIO";
            if (!string.IsNullOrWhiteSpace(Option.Resolution))
            {
                if (Option.Resolution.Contains("2160") || Option.Resolution.Contains("4K", StringComparison.OrdinalIgnoreCase)) return "2160p";
                if (Option.Resolution.Contains("1440")) return "1440p";
                if (Option.Resolution.Contains("1080")) return "1080p";
                if (Option.Resolution.Contains("720")) return "720p";
                if (Option.Resolution.Contains("480")) return "480p";
                return Option.Resolution.Length > 8 ? Option.Resolution[..8] : Option.Resolution;
            }
            return "VIDEO";
        }
    }

    public IBrush BadgeBg
    {
        get
        {
            if (Option.IsAudioOnly) return new SolidColorBrush(Color.Parse("#2210B981"));
            if (ResolutionBadge is "2160p" or "1440p") return new SolidColorBrush(Color.Parse("#7C3AED"));
            return new SolidColorBrush(Color.Parse("#242563EB"));
        }
    }

    public IBrush BadgeFg
    {
        get
        {
            bool dark = ThemeService.Instance.IsDarkEffective;
            if (Option.IsAudioOnly) return new SolidColorBrush(Color.Parse(dark ? "#34D399" : "#059669"));
            if (ResolutionBadge is "2160p" or "1440p") return Brushes.White;
            return new SolidColorBrush(Color.Parse(dark ? "#60A5FA" : "#2563EB"));
        }
    }

    public string PrimaryTitle => Option.Label;

    public string CodecSubtitle
    {
        get
        {
            var parts = new List<string>();
            if (Option.Fps is > 0) parts.Add($"{Option.Fps:0}fps");
            if (!string.IsNullOrWhiteSpace(Option.Vcodec) && Option.Vcodec != "none") parts.Add(Option.Vcodec);
            if (!string.IsNullOrWhiteSpace(Option.Acodec) && Option.Acodec != "none") parts.Add(Option.Acodec);
            if (parts.Count == 0)
                return Option.IsAudioOnly ? "Luồng âm thanh gốc" : "Tự động ghép FFmpeg chất lượng cao";
            return string.Join(" · ", parts);
        }
    }

    public string SizeText => Option.FilesizeApprox is > 0
        ? $"~{Formatters.FormatBytes(Option.FilesizeApprox.Value)}"
        : "Stream";

    public string ExtUpper => string.IsNullOrWhiteSpace(Option.Ext) ? "AUTO" : Option.Ext.ToUpperInvariant();

    public DisplayMediaFormatItem(MediaFormatOption opt) => Option = opt;
}

public partial class MediaGrabberDialog : Window
{
    private readonly MinCoreBridge _bridge;
    private readonly List<SniffedSubtitleHint>? _sniffedSubtitles;
    private MediaProbeResult? _probe;
    private List<SelectableTrackItem> _audioTracks = [];
    private List<SelectableTrackItem> _subtitleTracks = [];
    private List<SelectablePlaylistEntry> _playlistEntries = [];
    private string _formatFilter = "all";
    private string _exportMode = "muxed";
    private string _outputContainer = "mkv";
    private bool _showcaseMode;

    public DownloadTaskSnapshot? ResultTask { get; private set; }

    public MediaGrabberDialog()
    {
        _bridge = null!;
        InitializeComponent();
    }

    public MediaGrabberDialog(
        MinCoreBridge bridge,
        AppSettings settings,
        string? initialUrl = null,
        ExtensionInterceptPayload? interceptPayload = null)
    {
        _bridge = bridge;
        _sniffedSubtitles = interceptPayload?.SniffedSubtitles;
        InitializeComponent();

        var videoDir = settings.CategoryRules.FirstOrDefault(r => r.Category == "video")?.SaveDir;
        SaveDirBox.Text = string.IsNullOrWhiteSpace(videoDir) ? settings.DefaultSaveDir : videoDir;
        if (!string.IsNullOrWhiteSpace(initialUrl)) UrlBox.Text = initialUrl;
        if (interceptPayload is not null)
        {
            if (!string.IsNullOrWhiteSpace(interceptPayload.Referer)) RefererBox.Text = interceptPayload.Referer;
            if (!string.IsNullOrWhiteSpace(interceptPayload.Cookies)) CookiesBox.Text = interceptPayload.Cookies;
        }

        Opened += async (_, _) =>
        {
            WindowsShellInterop.ApplyWindowDwmStyle(this, ThemeService.Instance.IsDarkEffective);
            if (_showcaseMode) return;
            await RefreshBinaryStatusAsync();
            if (!string.IsNullOrWhiteSpace(UrlBox.Text)) await RunAnalyzeAsync();
        };
    }

    /// <summary>
    /// Populates realistic probed 4K / multi-track data ONLY for automated visual screenshot verification.
    /// </summary>
    public void ApplyShowcasePreview()
    {
        _showcaseMode = true;
        UrlBox.Text = "https://www.youtube.com/watch?v=4K-Dolby-Vision-HDR-Showcase";
        YtdlpDot.Fill = new SolidColorBrush(Color.Parse("#10B981"));
        YtdlpLabel.Text = "yt-dlp 2026.05";
        FfmpegDot.Fill = new SolidColorBrush(Color.Parse("#10B981"));
        FfmpegLabel.Text = "FFmpeg 7.1";
        ToolsActionBar.IsVisible = false;

        _probe = new MediaProbeResult
        {
            Url = UrlBox.Text,
            Title = "4K Dolby Vision HDR Demo — Multi-Track Audio & Bilingual Subtitles",
            Uploader = "Dolby Studios",
            DurationSeconds = 868,
            EngineType = "native_hls",
            YtdlpAvailable = true,
            FfmpegAvailable = true,
            Formats =
            [
                new MediaFormatOption { FormatId = "2160p60", Ext = "mkv", Resolution = "3840x2160", Fps = 60, Vcodec = "av01", Acodec = "opus", FilesizeApprox = 1_975_684_956UL, HasVideo = true, HasAudio = true, Label = "4K Ultra HD · 60fps HDR10" },
                new MediaFormatOption { FormatId = "1080p60", Ext = "mp4", Resolution = "1920x1080", Fps = 60, Vcodec = "avc1", Acodec = "aac", FilesizeApprox = 509_607_936UL, HasVideo = true, HasAudio = true, Label = "Full HD 1080p · 60fps" },
                new MediaFormatOption { FormatId = "bestaudio", Ext = "m4a", Resolution = "audio", Acodec = "opus 256k", FilesizeApprox = 29_779_558UL, IsAudioOnly = true, HasAudio = true, Label = "Âm thanh gốc 256kbps (Opus / M4A)" }
            ],
            AudioTracks =
            [
                new MediaAudioTrackOption { Id = "vi", Label = "Tiếng Việt (Thuyết minh · Mặc định)", Language = "vi", StreamUrl = "https://example/vi.m3u8", IsDefault = true },
                new MediaAudioTrackOption { Id = "orig", Label = "Âm thanh gốc (Original 5.1)", Language = "en", StreamUrl = "https://example/en.m3u8", IsDefault = false }
            ],
            SubtitleTracks =
            [
                new MediaSubtitleTrackOption { Id = "bi", Label = "Song ngữ Việt – Trung (Tự trộn)", Language = "vi-zh", Url = "https://example/bi.srt", IsGeneratedBilingual = true },
                new MediaSubtitleTrackOption { Id = "vi", Label = "Tiếng Việt (.SRT rời)", Language = "vi", Url = "https://example/vi.srt" }
            ]
        };

        BindProbeResult(_probe);
    }

    protected override void OnKeyDown(KeyEventArgs e)
    {
        base.OnKeyDown(e);
        if (e.Key == Key.Escape)
        {
            Close(false);
            e.Handled = true;
        }
    }

    private async Task RefreshBinaryStatusAsync()
    {
        if (_bridge is null || !_bridge.IsInitialized) return;
        try
        {
            var st = await _bridge.GetBinaryToolsStatusAsync();
            YtdlpDot.Fill = new SolidColorBrush(Color.Parse(st.YtdlpAvailable ? "#10B981" : "#EF4444"));
            var ytdlpCompact = Formatters.FormatCompactToolVersion(st.YtdlpVersion, "OK");
            YtdlpLabel.Text = st.YtdlpAvailable ? $"yt-dlp {ytdlpCompact}" : "Thiếu yt-dlp";
            ToolTip.SetTip(YtdlpChip, st.YtdlpAvailable ? (st.YtdlpVersion ?? st.YtdlpPath ?? "yt-dlp") : "Chưa cài yt-dlp");
            InstallYtdlpBtn.IsVisible = !st.YtdlpAvailable;
            UpdateYtdlpBtn.IsVisible = st.YtdlpAvailable;

            FfmpegDot.Fill = new SolidColorBrush(Color.Parse(st.FfmpegAvailable ? "#10B981" : "#F59E0B"));
            var ffmpegCompact = Formatters.FormatCompactToolVersion(st.FfmpegVersion, "OK");
            FfmpegLabel.Text = st.FfmpegAvailable ? $"FFmpeg {ffmpegCompact}" : "Thiếu FFmpeg";
            ToolTip.SetTip(FfmpegChip, st.FfmpegAvailable ? (st.FfmpegVersion ?? st.FfmpegPath ?? "FFmpeg") : "Chưa cài FFmpeg");
            InstallFfmpegBtn.IsVisible = !st.FfmpegAvailable;

            ToolsActionBar.IsVisible = !st.YtdlpAvailable || !st.FfmpegAvailable;
        }
        catch { }
    }

    private async void OnPasteMediaClick(object? sender, RoutedEventArgs e)
    {
        if (Clipboard is null) return;
#pragma warning disable CS0618
        var txt = await Clipboard.GetTextAsync();
#pragma warning restore CS0618
        var url = Formatters.ExtractFirstHttpUrl(txt) ?? txt?.Trim();
        if (!string.IsNullOrWhiteSpace(url))
        {
            UrlBox.Text = url;
            await RunAnalyzeAsync();
        }
    }

    private void OnToggleCookiesClick(object? sender, RoutedEventArgs e)
    {
        CookiesDrawer.IsVisible = !CookiesDrawer.IsVisible;
    }

    private async void OnInstallYtdlpClick(object? sender, RoutedEventArgs e)
    {
        InstallYtdlpBtn.IsEnabled = false;
        InstallYtdlpBtn.Content = "Đang tải yt-dlp...";
        try
        {
            await _bridge.InstallYtdlpAsync();
            await RefreshBinaryStatusAsync();
        }
        catch (Exception ex) { ShowError(ex.Message); }
        finally { InstallYtdlpBtn.IsEnabled = true; }
    }

    private async void OnUpdateYtdlpClick(object? sender, RoutedEventArgs e)
    {
        UpdateYtdlpBtn.IsEnabled = false;
        UpdateYtdlpBtn.Content = "Đang cập nhật...";
        try
        {
            await _bridge.UpdateYtdlpAsync();
            await RefreshBinaryStatusAsync();
            UpdateYtdlpBtn.Content = LocalizationService.Instance["Media.UpdateYtdlp"];
        }
        catch (Exception ex) { ShowError(ex.Message); }
        finally { UpdateYtdlpBtn.IsEnabled = true; }
    }

    private async void OnInstallFfmpegClick(object? sender, RoutedEventArgs e)
    {
        InstallFfmpegBtn.IsEnabled = false;
        InstallFfmpegBtn.Content = "Đang tải FFmpeg (~80MB)...";
        try
        {
            await _bridge.InstallFfmpegAsync();
            await RefreshBinaryStatusAsync();
        }
        catch (Exception ex)
        {
            ShowError(ex.Message);
            InstallFfmpegBtn.Content = LocalizationService.Instance["Media.InstallFfmpeg"];
        }
        finally { InstallFfmpegBtn.IsEnabled = true; }
    }

    private async void OnAnalyzeClick(object? sender, RoutedEventArgs e) => await RunAnalyzeAsync();

    private async Task RunAnalyzeAsync()
    {
        string url = UrlBox.Text?.Trim() ?? "";
        if (string.IsNullOrWhiteSpace(url)) return;

        AnalyzeBtn.IsEnabled = false;
        AnalyzeBtn.Content = LocalizationService.Instance["Media.Analyzing"];
        ErrorBanner.IsVisible = false;
        try
        {
            string? cookies = string.IsNullOrWhiteSpace(CookiesBox.Text) ? null : CookiesBox.Text.Trim();
            string? referer = string.IsNullOrWhiteSpace(RefererBox.Text) ? null : RefererBox.Text.Trim();
            _probe = await _bridge.ProbeMediaUrlAsync(url, cookies, referer, _sniffedSubtitles);
            BindProbeResult(_probe);
        }
        catch (Exception ex) { ShowError(ex.Message); }
        finally
        {
            AnalyzeBtn.IsEnabled = true;
            AnalyzeBtn.Content = LocalizationService.Instance["Media.Analyze"];
        }
    }

    private void BindProbeResult(MediaProbeResult probe)
    {
        MediaTitleText.Text = probe.Title;
        MediaDurationBadge.Text = probe.DurationSeconds is > 0
            ? Formatters.FormatDuration(probe.DurationSeconds)
            : (probe.IsPlaylist ? $"{probe.PlaylistEntries.Count} tập" : "LIVE");
        MediaEngineBadge.Text = probe.EngineType == "native_hls" ? "Native HLS · PNG Unwrap" : "yt-dlp Studio";
        MediaMetaText.Text = probe.IsPlaylist
            ? $"{probe.Uploader ?? "Playlist"} · {probe.PlaylistEntries.Count} video"
            : $"{probe.Uploader ?? "Stream"} · {probe.Formats.Count} định dạng";

        _playlistEntries = probe.PlaylistEntries.Select(e => new SelectablePlaylistEntry(e)).ToList();
        PlaylistPanel.IsVisible = _playlistEntries.Count > 0;
        if (_playlistEntries.Count > 0)
        {
            PlaylistHeaderText.Text = $"Danh sách phát ({_playlistEntries.Count} mục)";
            PlaylistEntriesList.ItemsSource = _playlistEntries;
            DownloadBtnText.Text = LocalizationService.Instance["Media.DownloadSelected"];
        }
        else
        {
            DownloadBtnText.Text = LocalizationService.Instance["Media.DownloadNow"];
        }

        _formatFilter = "all";
        SyncFormatFilterButtons();
        ApplyFormatFilter();

        _audioTracks = probe.AudioTracks.Select(a => new SelectableTrackItem { Id = a.Id, Label = a.Label, IsSelected = true }).ToList();
        _subtitleTracks = probe.SubtitleTracks.Select(s => new SelectableTrackItem { Id = s.Id, Label = s.Label, IsSelected = true }).ToList();
        AudioTracksList.ItemsSource = _audioTracks;
        SubtitleTracksList.ItemsSource = _subtitleTracks;
        AudioTracksBox.IsVisible = _audioTracks.Count > 0;
        SubtitleTracksBox.IsVisible = _subtitleTracks.Count > 0;
        TracksGrid.IsVisible = _audioTracks.Count > 0 || _subtitleTracks.Count > 0;

        PreProbeEmptyState.IsVisible = false;
        ProbeResultPanel.IsVisible = true;
        DownloadBtn.IsEnabled = true;
    }

    private void OnFormatFilterClick(object? sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: string tag })
        {
            _formatFilter = tag;
            SyncFormatFilterButtons();
            ApplyFormatFilter();
        }
    }

    private void SyncFormatFilterButtons()
    {
        FilterAllBtn.Classes.Set("active", _formatFilter == "all");
        FilterVideoBtn.Classes.Set("active", _formatFilter == "video");
        FilterAudioBtn.Classes.Set("active", _formatFilter == "audio");
    }

    private void ApplyFormatFilter()
    {
        if (_probe is null) return;
        var filtered = _formatFilter switch
        {
            "video" => _probe.Formats.Where(f => !f.IsAudioOnly).Select(f => new DisplayMediaFormatItem(f)).ToList(),
            "audio" => _probe.Formats.Where(f => f.IsAudioOnly).Select(f => new DisplayMediaFormatItem(f)).ToList(),
            _ => _probe.Formats.Select(f => new DisplayMediaFormatItem(f)).ToList()
        };
        FormatsList.ItemsSource = filtered;
        if (filtered.Count > 0) FormatsList.SelectedIndex = 0;
    }

    private void OnExportModeClick(object? sender, RoutedEventArgs e)
    {
        if (sender is not Button { Tag: string mode }) return;
        _exportMode = mode;
        ModeMuxedBtn.Classes.Set("active", mode == "muxed");
        ModeAudioBtn.Classes.Set("active", mode == "audio_only");
        ModeSubBtn.Classes.Set("active", mode == "subtitles_only");

        if (mode == "audio_only" && _outputContainer is "mkv" or "mp4")
            SetContainer("m4a");
        else if (mode == "muxed" && _outputContainer is "m4a" or "mp3")
            SetContainer("mkv");
    }

    private void OnContainerClick(object? sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: string cont }) SetContainer(cont);
    }

    private void SetContainer(string cont)
    {
        _outputContainer = cont;
        ContMkvBtn.Classes.Set("active", cont == "mkv");
        ContMp4Btn.Classes.Set("active", cont == "mp4");
        ContM4aBtn.Classes.Set("active", cont == "m4a");
        ContMp3Btn.Classes.Set("active", cont == "mp3");
    }

    private void OnPlaylistSelectAllClick(object? sender, RoutedEventArgs e)
    {
        foreach (var item in _playlistEntries) item.IsSelected = true;
    }

    private void OnPlaylistSelectNoneClick(object? sender, RoutedEventArgs e)
    {
        foreach (var item in _playlistEntries) item.IsSelected = false;
    }

    private async void OnDownloadClick(object? sender, RoutedEventArgs e)
    {
        if (_probe is null) return;
        DownloadBtn.IsEnabled = false;
        ErrorBanner.IsVisible = false;
        try
        {
            string? saveDir = string.IsNullOrWhiteSpace(SaveDirBox.Text) ? null : SaveDirBox.Text.Trim();
            string? cookies = string.IsNullOrWhiteSpace(CookiesBox.Text) ? null : CookiesBox.Text.Trim();
            string? referer = string.IsNullOrWhiteSpace(RefererBox.Text) ? null : RefererBox.Text.Trim();
            bool audioOnly = _exportMode == "audio_only";
            string? standaloneTrack = _exportMode == "subtitles_only" ? "subtitles_only" : (audioOnly ? "audio_only" : null);

            if (_playlistEntries.Count > 0)
            {
                var chosen = _playlistEntries.Where(x => x.IsSelected).ToList();
                if (chosen.Count == 0)
                {
                    ShowError("Vui lòng chọn ít nhất 1 video trong Playlist.");
                    DownloadBtn.IsEnabled = true;
                    return;
                }

                DownloadTaskSnapshot? first = null;
                foreach (var item in chosen)
                {
                    var task = await _bridge.AddDownloadAsync(new AddDownloadRequest
                    {
                        Url = item.Entry.Url,
                        FileName = item.Entry.Title,
                        SaveDir = saveDir,
                        Category = audioOnly ? "music" : "video",
                        StartImmediately = true,
                        IsMediaStream = true,
                        MediaFormatId = audioOnly ? "bestaudio" : "best",
                        AudioOnly = audioOnly,
                        EmbedSubtitles = EmbedSubsCheck.IsChecked == true,
                        EmbedChapters = EmbedChaptersCheck.IsChecked == true,
                        OutputContainer = _outputContainer,
                        Cookies = cookies,
                        Referer = referer
                    });
                    first ??= task;
                }
                ResultTask = first;
                Close(true);
                return;
            }

            var fmt = (FormatsList.SelectedItem as DisplayMediaFormatItem)?.Option ?? _probe.Formats.FirstOrDefault();
            var selectedAudioIds = _audioTracks.Where(a => a.IsSelected).Select(a => a.Id).ToList();
            var selectedSubIds = _subtitleTracks.Where(s => s.IsSelected).Select(s => s.Id).ToList();

            var req = new AddDownloadRequest
            {
                Url = _probe.Url,
                FileName = _probe.Title,
                SaveDir = saveDir,
                Category = audioOnly ? "music" : "video",
                StartImmediately = true,
                IsMediaStream = true,
                MediaFormatId = fmt?.FormatId,
                AudioOnly = audioOnly,
                EmbedSubtitles = EmbedSubsCheck.IsChecked == true,
                EmbedChapters = EmbedChaptersCheck.IsChecked == true,
                OutputContainer = _outputContainer,
                StandaloneTrackMode = standaloneTrack,
                SelectedAudioTrackIds = selectedAudioIds.Count > 0 ? selectedAudioIds : null,
                SelectedSubtitleIds = selectedSubIds.Count > 0 ? selectedSubIds : null,
                SniffedSubtitles = _sniffedSubtitles,
                Cookies = cookies,
                Referer = referer
            };
            ResultTask = await _bridge.AddDownloadAsync(req);
            Close(true);
        }
        catch (Exception ex)
        {
            ShowError(ex.Message);
            DownloadBtn.IsEnabled = true;
        }
    }

    private async void OnBrowseClick(object? sender, RoutedEventArgs e)
    {
        var folders = await StorageProvider.OpenFolderPickerAsync(new FolderPickerOpenOptions { AllowMultiple = false });
        var path = folders.FirstOrDefault()?.TryGetLocalPath();
        if (!string.IsNullOrEmpty(path)) SaveDirBox.Text = path;
    }

    private void OnHeaderPointerPressed(object? sender, PointerPressedEventArgs e)
    {
        if (!e.GetCurrentPoint(this).Properties.IsLeftButtonPressed) return;
        if (e.Source is Visual v && v.FindAncestorOfType<Button>() is not null) return;
        BeginMoveDrag(e);
    }

    private void ShowError(string msg) { ErrorText.Text = msg; ErrorBanner.IsVisible = true; }
    private void OnCancelClick(object? sender, RoutedEventArgs e) => Close(false);
}
