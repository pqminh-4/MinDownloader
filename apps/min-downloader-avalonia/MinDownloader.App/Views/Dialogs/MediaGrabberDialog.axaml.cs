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

public partial class MediaGrabberDialog : Window
{
    private readonly MinCoreBridge _bridge;
    private readonly List<SniffedSubtitleHint>? _sniffedSubtitles;
    private MediaProbeResult? _probe;
    private List<SelectableTrackItem> _audioTracks = [];
    private List<SelectableTrackItem> _subtitleTracks = [];
    private List<SelectablePlaylistEntry> _playlistEntries = [];
    private string _formatFilter = "all";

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
            await RefreshBinaryStatusAsync();
            if (!string.IsNullOrWhiteSpace(UrlBox.Text)) await RunAnalyzeAsync();
        };
    }

    private async Task RefreshBinaryStatusAsync()
    {
        try
        {
            var st = await _bridge.GetBinaryToolsStatusAsync();
            YtdlpDot.Fill = new SolidColorBrush(Color.Parse(st.YtdlpAvailable ? "#10B981" : "#EF4444"));
            YtdlpLabel.Text = st.YtdlpAvailable ? $"yt-dlp {st.YtdlpVersion ?? "OK"}" : "Chưa có yt-dlp";
            InstallYtdlpBtn.IsVisible = !st.YtdlpAvailable;
            UpdateYtdlpBtn.IsVisible = st.YtdlpAvailable;

            FfmpegDot.Fill = new SolidColorBrush(Color.Parse(st.FfmpegAvailable ? "#10B981" : "#F59E0B"));
            FfmpegLabel.Text = st.FfmpegAvailable ? $"FFmpeg {st.FfmpegVersion ?? "Sẵn sàng"}" : "Chưa có FFmpeg";
            InstallFfmpegBtn.IsVisible = !st.FfmpegAvailable;
        }
        catch { }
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
        ErrorBanner.IsVisible = false;
        try
        {
            string? cookies = string.IsNullOrWhiteSpace(CookiesBox.Text) ? null : CookiesBox.Text.Trim();
            string? referer = string.IsNullOrWhiteSpace(RefererBox.Text) ? null : RefererBox.Text.Trim();
            _probe = await _bridge.ProbeMediaUrlAsync(url, cookies, referer, _sniffedSubtitles);

            MediaTitleText.Text = _probe.Title;
            string dur = Formatters.FormatDuration(_probe.DurationSeconds);
            string engine = _probe.EngineType == "native_hls" ? "Native Multi-Track HLS" : "yt-dlp Studio";
            MediaMetaText.Text = _probe.IsPlaylist
                ? $"{_probe.Uploader ?? "Playlist"} · {_probe.PlaylistEntries.Count} video · {engine}"
                : $"{_probe.Uploader ?? "Stream"} · {dur} · {engine} · {_probe.Formats.Count} định dạng";

            // Playlist UI
            _playlistEntries = _probe.PlaylistEntries.Select(e => new SelectablePlaylistEntry(e)).ToList();
            PlaylistPanel.IsVisible = _playlistEntries.Count > 0;
            if (_playlistEntries.Count > 0)
            {
                PlaylistHeaderText.Text = $"Danh sách phát ({_playlistEntries.Count} mục)";
                PlaylistEntriesList.ItemsSource = _playlistEntries;
                DownloadBtn.Content = LocalizationService.Instance["Media.DownloadSelected"];
            }
            else
            {
                DownloadBtn.Content = LocalizationService.Instance["Media.DownloadNow"];
            }

            // Format list
            _formatFilter = "all";
            ApplyFormatFilter();

            // Multi-track Audio & Subtitles
            _audioTracks = _probe.AudioTracks.Select(a => new SelectableTrackItem { Id = a.Id, Label = a.Label, IsSelected = true }).ToList();
            _subtitleTracks = _probe.SubtitleTracks.Select(s => new SelectableTrackItem { Id = s.Id, Label = s.Label, IsSelected = true }).ToList();
            AudioTracksList.ItemsSource = _audioTracks;
            SubtitleTracksList.ItemsSource = _subtitleTracks;
            AudioTracksBox.IsVisible = _audioTracks.Count > 0;
            SubtitleTracksBox.IsVisible = _subtitleTracks.Count > 0;
            TracksGrid.IsVisible = _audioTracks.Count > 0 || _subtitleTracks.Count > 0;

            ProbeResultPanel.IsVisible = true;
            DownloadBtn.IsEnabled = true;
        }
        catch (Exception ex) { ShowError(ex.Message); }
        finally { AnalyzeBtn.IsEnabled = true; }
    }

    private void OnFormatFilterClick(object? sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: string tag })
        {
            _formatFilter = tag;
            ApplyFormatFilter();
        }
    }

    private void ApplyFormatFilter()
    {
        if (_probe is null) return;
        var filtered = _formatFilter switch
        {
            "video" => _probe.Formats.Where(f => !f.IsAudioOnly).ToList(),
            "audio" => _probe.Formats.Where(f => f.IsAudioOnly).ToList(),
            _ => _probe.Formats
        };
        FormatsList.ItemsSource = filtered;
        if (filtered.Count > 0) FormatsList.SelectedIndex = 0;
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
            string exportMode = ExportModeCombo.SelectedItem is ComboBoxItem { Tag: string em } ? em : "muxed";
            string container = ContainerCombo.SelectedItem is ComboBoxItem { Tag: string ct } ? ct : "mkv";
            bool audioOnly = exportMode == "audio_only";
            string? standaloneTrack = exportMode == "subtitles_only" ? "subtitles_only" : (audioOnly ? "audio_only" : null);

            // Playlist batch submission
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
                        OutputContainer = container,
                        Cookies = cookies,
                        Referer = referer
                    });
                    first ??= task;
                }
                ResultTask = first;
                Close(true);
                return;
            }

            var fmt = FormatsList.SelectedItem as MediaFormatOption ?? _probe.Formats.FirstOrDefault();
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
                OutputContainer = container,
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
