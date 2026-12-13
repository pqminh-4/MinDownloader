using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Media;
using Avalonia.Platform.Storage;
using Avalonia.VisualTree;
using MinDownloader.App.Models;
using MinDownloader.App.Services;
using MinDownloader.App.Utils;

namespace MinDownloader.App.Views.Dialogs;

public partial class AddDownloadDialog : Window
{
    private readonly MinCoreBridge _bridge;
    private readonly DownloadTaskSnapshot? _refreshTarget;
    private readonly DownloadTaskSnapshot? _editTarget;
    private readonly List<DownloadQueue> _queues;
    private string? _probedCategory;
    private ushort _selectedConnections = 16;
    private bool _showcaseMode;

    public DownloadTaskSnapshot? ResultTask { get; private set; }

    public AddDownloadDialog()
    {
        _bridge = null!;
        _queues = [];
        InitializeComponent();
    }

    public AddDownloadDialog(
        MinCoreBridge bridge,
        AppSettings settings,
        List<DownloadQueue> queues,
        string? initialUrl = null,
        DownloadTaskSnapshot? refreshTarget = null,
        DownloadTaskSnapshot? editTarget = null,
        ExtensionInterceptPayload? interceptPayload = null)
    {
        _bridge = bridge;
        _refreshTarget = refreshTarget;
        _editTarget = editTarget;
        _queues = queues;

        InitializeComponent();
        Opened += (_, _) =>
        {
            WindowsShellInterop.ApplyWindowDwmStyle(this, ThemeService.Instance.IsDarkEffective);
            UrlBox.Focus();
            if (!_showcaseMode && !string.IsNullOrWhiteSpace(UrlBox.Text) && _refreshTarget is null && _editTarget is null)
            {
                _ = RunProbeAsync();
            }
        };

        SaveDirBox.Text = settings.DefaultSaveDir;
        ApplyConnectionsSelection(settings.DefaultMaxConnections);

        var queueItems = new List<string> { LocalizationService.Instance["AddModal.NoQueue"] };
        queueItems.AddRange(queues.Select(q => q.Name));
        QueueCombo.ItemsSource = queueItems;
        QueueCombo.SelectedIndex = 0;

        if (!string.IsNullOrWhiteSpace(initialUrl))
            UrlBox.Text = initialUrl;

        if (interceptPayload is not null)
        {
            TitleText.Text = LocalizationService.Instance["AddModal.TitleIntercept"];
            SubtitleText.Text = "Tự động điền thông số và phiên tải từ tiện ích trình duyệt";
            if (!string.IsNullOrWhiteSpace(interceptPayload.FileName))
            {
                FileNameBox.Text = interceptPayload.FileName;
                UpdateFileHeroPreview(interceptPayload.FileName, null, true, null, null);
            }
            if (!string.IsNullOrWhiteSpace(interceptPayload.Referer)) RefererBox.Text = interceptPayload.Referer;
            if (!string.IsNullOrWhiteSpace(interceptPayload.UserAgent)) UserAgentBox.Text = interceptPayload.UserAgent;
            if (!string.IsNullOrWhiteSpace(interceptPayload.Cookies)) CookiesBox.Text = interceptPayload.Cookies;
        }
        else if (refreshTarget is not null)
        {
            TitleText.Text = LocalizationService.Instance["AddModal.TitleRefresh"];
            SubtitleText.Text = "Giữ nguyên dữ liệu .minpart đã tải và tiếp tục nối tiếp từ URL mới";
            SubmitBtnText.Text = LocalizationService.Instance["AddModal.SaveRefresh"];
            LaterBtn.IsVisible = false;
            FileFieldsPanel.IsVisible = false;
            RefererBox.Text = refreshTarget.Referer ?? "";
            UserAgentBox.Text = refreshTarget.UserAgent ?? "";
            UpdateFileHeroPreview(refreshTarget.FileName, refreshTarget.TotalBytes, refreshTarget.Resumable, null, refreshTarget.Category);
        }
        else if (editTarget is not null)
        {
            TitleText.Text = LocalizationService.Instance["Action.EditProperties"];
            SubtitleText.Text = "Chỉnh sửa cấu hình kết nối, thư mục lưu, hậu xử lý và mã băm kiểm tra";
            SubmitBtnText.Text = LocalizationService.Instance["Queue.Save"];
            LaterBtn.IsVisible = false;
            UrlBox.Text = editTarget.Url;
            FileNameBox.Text = editTarget.FileName;
            SaveDirBox.Text = editTarget.SaveDir;
            ApplyConnectionsSelection(editTarget.MaxConnections);
            if (editTarget.SpeedLimitBps is > 0)
                SpeedLimitBox.Text = Formatters.FormatInvariantDouble(editTarget.SpeedLimitBps.Value / (1024.0 * 1024.0));
            RefererBox.Text = editTarget.Referer ?? "";
            UserAgentBox.Text = editTarget.UserAgent ?? "";
            ExpectedHashBox.Text = editTarget.ExpectedChecksum ?? "";
            SelectComboTag(CategoryCombo, editTarget.Category);
            SelectComboTag(PostActionCombo, editTarget.PostAction ?? "none");
            SelectComboTag(ChecksumAlgoCombo, editTarget.ChecksumAlgo ?? "sha256");
            if (!string.IsNullOrEmpty(editTarget.QueueId))
            {
                int qIdx = queues.FindIndex(q => q.Id == editTarget.QueueId);
                if (qIdx >= 0) QueueCombo.SelectedIndex = qIdx + 1;
            }
            UpdateFileHeroPreview(editTarget.FileName, editTarget.TotalBytes, editTarget.Resumable, null, editTarget.Category);
        }
        else
        {
            TitleText.Text = LocalizationService.Instance["AddModal.TitleNew"];
        }
    }

    /// <summary>
    /// Populates realistic probed preview data ONLY for automated visual screenshot verification.
    /// </summary>
    public void ApplyShowcasePreview()
    {
        _showcaseMode = true;
        UrlBox.Text = "https://releases.ubuntu.com/26.04/ubuntu-26.04-desktop-amd64.iso";
        FileNameBox.Text = "ubuntu-26.04-desktop-amd64.iso";
        SaveDirBox.Text = @"D:\Downloads\Programs";
        ApplyConnectionsSelection(16);
        UpdateFileHeroPreview("ubuntu-26.04-desktop-amd64.iso", 6_227_702_579UL, true, 230_639_742_156UL, "programs");
    }

    protected override void OnKeyDown(KeyEventArgs e)
    {
        base.OnKeyDown(e);
        if (e.Key == Key.Escape)
        {
            Close(false);
            e.Handled = true;
        }
        else if (e.Key == Key.Enter && e.Source is not TextBox { AcceptsReturn: true })
        {
            _ = SubmitAsync(startImmediately: true);
            e.Handled = true;
        }
    }

    private void ApplyConnectionsSelection(ushort value)
    {
        _selectedConnections = (ushort)Math.Clamp((int)value, 1, 32);
        ConnectionsInput.Value = _selectedConnections;
        ConnSummaryText.Text = $"{_selectedConnections} luồng";

        ConnBtn4.Classes.Set("active", _selectedConnections == 4);
        ConnBtn8.Classes.Set("active", _selectedConnections == 8);
        ConnBtn16.Classes.Set("active", _selectedConnections == 16);
        ConnBtn32.Classes.Set("active", _selectedConnections == 32);
    }

    private void OnConnPresetClick(object? sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: string raw } && ushort.TryParse(raw, out ushort n))
        {
            ApplyConnectionsSelection(n);
        }
    }

    private void OnToggleAdvancedClick(object? sender, RoutedEventArgs e)
    {
        bool open = !AdvancedContentPanel.IsVisible;
        AdvancedContentPanel.IsVisible = open;
        AdvancedToggleLabel.Text = open ? "Thu gọn" : "Mở rộng";
    }

    private void OnFileNameTextChanged(object? sender, TextChangedEventArgs e)
    {
        var name = FileNameBox.Text?.Trim();
        if (string.IsNullOrWhiteSpace(name)) return;
        PreviewFileIcon.FileName = name;
        if (ProbeHeroCard.IsVisible)
            PreviewFileNameText.Text = name;
    }

    private void UpdateFileHeroPreview(string fileName, ulong? totalBytes, bool resumable, ulong? diskFreeBytes, string? category)
    {
        if (string.IsNullOrWhiteSpace(fileName)) return;
        ProbeHeroCard.IsVisible = true;
        PreviewFileIcon.FileName = fileName;
        PreviewFileIcon.Category = category ?? "other";
        PreviewFileNameText.Text = fileName;

        ProbeResumableText.Text = resumable ? "Accept-Ranges: bytes" : "1 luồng tuần tự";
        ResumablePill.Classes.Set("warn", !resumable);
        ProbeResumableText.Classes.Set("warn", !resumable);

        ProbeSizeText.Text = totalBytes is > 0 ? Formatters.FormatBytes(totalBytes.Value) : "Không rõ cỡ";
        ProbeDiskText.Text = diskFreeBytes is > 0 ? $"Trống {Formatters.FormatBytes(diskFreeBytes.Value)}" : "Sẵn sàng lưu";

        if (!string.IsNullOrWhiteSpace(category))
        {
            ProbeCategoryPill.IsVisible = true;
            ProbeCategoryText.Text = char.ToUpperInvariant(category[0]) + category[1..];
        }
    }

    private static void SelectComboTag(ComboBox combo, string tag)
    {
        for (int i = 0; i < combo.Items.Count; i++)
        {
            if (combo.Items[i] is ComboBoxItem { Tag: string t } && string.Equals(t, tag, StringComparison.OrdinalIgnoreCase))
            {
                combo.SelectedIndex = i;
                return;
            }
        }
    }

    private static Dictionary<string, string>? ParseCustomHeaders(string? raw)
    {
        if (string.IsNullOrWhiteSpace(raw)) return null;
        var dict = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        foreach (var line in raw.Split(['\r', '\n'], StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries))
        {
            int sep = line.IndexOf(':');
            if (sep <= 0) continue;
            var k = line[..sep].Trim();
            var v = line[(sep + 1)..].Trim();
            if (!string.IsNullOrEmpty(k) && !string.IsNullOrEmpty(v))
                dict[k] = v;
        }
        return dict.Count > 0 ? dict : null;
    }

    private void OnHeaderPointerPressed(object? sender, PointerPressedEventArgs e)
    {
        if (!e.GetCurrentPoint(this).Properties.IsLeftButtonPressed) return;
        if (e.Source is Visual v && v.FindAncestorOfType<Button>() is not null) return;
        BeginMoveDrag(e);
    }

    private async void OnPasteClick(object? sender, RoutedEventArgs e)
    {
        if (Clipboard is null) return;
#pragma warning disable CS0618
        var txt = await Clipboard.GetTextAsync();
#pragma warning restore CS0618
        var url = Formatters.ExtractFirstHttpUrl(txt) ?? txt?.Trim();
        if (!string.IsNullOrWhiteSpace(url))
        {
            UrlBox.Text = url;
            if (_refreshTarget is null) await RunProbeAsync();
        }
    }

    private async void OnProbeClick(object? sender, RoutedEventArgs e) => await RunProbeAsync();

    private async Task RunProbeAsync()
    {
        string url = UrlBox.Text?.Trim() ?? "";
        if (string.IsNullOrEmpty(url)) return;

        ProbeBtn.IsEnabled = false;
        ProbeBtn.Content = LocalizationService.Instance["AddModal.Probing"];
        ErrorBanner.IsVisible = false;
        try
        {
            var res = await _bridge.ProbeUrlAsync(new ProbeUrlRequest
            {
                Url = url,
                Referer = string.IsNullOrWhiteSpace(RefererBox.Text) ? null : RefererBox.Text.Trim(),
                Cookies = string.IsNullOrWhiteSpace(CookiesBox.Text) ? null : CookiesBox.Text.Trim()
            });

            if (string.IsNullOrWhiteSpace(FileNameBox.Text)) FileNameBox.Text = res.SuggestedFileName;
            if (!string.IsNullOrWhiteSpace(res.DefaultSaveDir)) SaveDirBox.Text = res.DefaultSaveDir;
            _probedCategory = res.Category;

            UpdateFileHeroPreview(
                string.IsNullOrWhiteSpace(FileNameBox.Text) ? res.SuggestedFileName : FileNameBox.Text.Trim(),
                res.TotalBytes,
                res.Resumable,
                res.DiskFreeBytes,
                res.Category);
        }
        catch (Exception ex)
        {
            ShowError(ex.Message);
        }
        finally
        {
            ProbeBtn.IsEnabled = true;
            ProbeBtn.Content = LocalizationService.Instance["AddModal.Probe"];
        }
    }

    private async void OnBrowseClick(object? sender, RoutedEventArgs e)
    {
        var folders = await StorageProvider.OpenFolderPickerAsync(new FolderPickerOpenOptions
        {
            AllowMultiple = false,
            Title = "Chọn thư mục lưu trữ"
        });
        var path = folders.FirstOrDefault()?.TryGetLocalPath();
        if (!string.IsNullOrEmpty(path)) SaveDirBox.Text = path;
    }

    private async void OnDownloadNowClick(object? sender, RoutedEventArgs e) => await SubmitAsync(startImmediately: true);
    private async void OnDownloadLaterClick(object? sender, RoutedEventArgs e) => await SubmitAsync(startImmediately: false);

    private async Task SubmitAsync(bool startImmediately)
    {
        string url = UrlBox.Text?.Trim() ?? "";
        if (string.IsNullOrWhiteSpace(url))
        {
            ShowError("Vui lòng nhập đường dẫn URL hợp lệ.");
            return;
        }

        SubmitBtn.IsEnabled = false;
        LaterBtn.IsEnabled = false;
        ErrorBanner.IsVisible = false;

        try
        {
            if (_refreshTarget is not null)
            {
                ResultTask = await _bridge.RefreshDownloadUrlAsync(
                    _refreshTarget.Id,
                    url,
                    string.IsNullOrWhiteSpace(CookiesBox.Text) ? null : CookiesBox.Text.Trim(),
                    string.IsNullOrWhiteSpace(RefererBox.Text) ? null : RefererBox.Text.Trim());
                Close(true);
                return;
            }

            ulong? limitBps = null;
            if (Formatters.TryParseInvariantDouble(SpeedLimitBox.Text, out double mbps) && mbps > 0)
                limitBps = (ulong)(mbps * 1024 * 1024);

            string? queueId = QueueCombo.SelectedIndex > 0 && QueueCombo.SelectedIndex - 1 < _queues.Count
                ? _queues[QueueCombo.SelectedIndex - 1].Id
                : null;

            string? expectedHash = string.IsNullOrWhiteSpace(ExpectedHashBox.Text) ? null : ExpectedHashBox.Text.Trim();
            string? algo = expectedHash is not null && ChecksumAlgoCombo.SelectedItem is ComboBoxItem { Tag: string a } ? a : null;
            string? selectedCategory = CategoryCombo.SelectedItem is ComboBoxItem { Tag: string cat } && !string.IsNullOrEmpty(cat) ? cat : _probedCategory;
            string? postAction = PostActionCombo.SelectedItem is ComboBoxItem { Tag: string pa } ? pa : null;
            var customHeaders = ParseCustomHeaders(CustomHeadersBox.Text);
            ushort maxConns = _selectedConnections;

            if (_editTarget is not null)
            {
                ResultTask = await _bridge.UpdateTaskPropertiesAsync(new UpdateTaskPropertiesRequest
                {
                    TaskId = _editTarget.Id,
                    Url = url,
                    FileName = string.IsNullOrWhiteSpace(FileNameBox.Text) ? null : FileNameBox.Text.Trim(),
                    SaveDir = string.IsNullOrWhiteSpace(SaveDirBox.Text) ? null : SaveDirBox.Text.Trim(),
                    Category = selectedCategory,
                    MaxConnections = maxConns,
                    SpeedLimitBps = limitBps ?? 0,
                    Referer = string.IsNullOrWhiteSpace(RefererBox.Text) ? null : RefererBox.Text.Trim(),
                    UserAgent = string.IsNullOrWhiteSpace(UserAgentBox.Text) ? null : UserAgentBox.Text.Trim(),
                    Cookies = string.IsNullOrWhiteSpace(CookiesBox.Text) ? null : CookiesBox.Text.Trim(),
                    CustomHeaders = customHeaders,
                    ChecksumAlgo = algo,
                    ExpectedChecksum = expectedHash,
                    PostAction = postAction
                });
                if (queueId != _editTarget.QueueId)
                {
                    await _bridge.AssignTaskToQueueAsync(_editTarget.Id, queueId);
                }
                Close(true);
                return;
            }

            var req = new AddDownloadRequest
            {
                Url = url,
                FileName = string.IsNullOrWhiteSpace(FileNameBox.Text) ? null : FileNameBox.Text.Trim(),
                SaveDir = string.IsNullOrWhiteSpace(SaveDirBox.Text) ? null : SaveDirBox.Text.Trim(),
                Category = selectedCategory,
                MaxConnections = maxConns,
                StartImmediately = startImmediately,
                QueueId = queueId,
                SpeedLimitBps = limitBps,
                Referer = string.IsNullOrWhiteSpace(RefererBox.Text) ? null : RefererBox.Text.Trim(),
                UserAgent = string.IsNullOrWhiteSpace(UserAgentBox.Text) ? null : UserAgentBox.Text.Trim(),
                Cookies = string.IsNullOrWhiteSpace(CookiesBox.Text) ? null : CookiesBox.Text.Trim(),
                CustomHeaders = customHeaders,
                AuthUsername = string.IsNullOrWhiteSpace(AuthUserBox.Text) ? null : AuthUserBox.Text.Trim(),
                AuthPassword = string.IsNullOrWhiteSpace(AuthPassBox.Text) ? null : AuthPassBox.Text,
                PostAction = postAction,
                ChecksumAlgo = algo,
                ExpectedChecksum = expectedHash
            };

            ResultTask = await _bridge.AddDownloadAsync(req);
            Close(true);
        }
        catch (Exception ex)
        {
            ShowError(ex.Message);
        }
        finally
        {
            SubmitBtn.IsEnabled = true;
            LaterBtn.IsEnabled = true;
        }
    }

    private void ShowError(string msg)
    {
        ErrorText.Text = msg;
        ErrorBanner.IsVisible = true;
    }

    private void OnCancelClick(object? sender, RoutedEventArgs e) => Close(false);
}
