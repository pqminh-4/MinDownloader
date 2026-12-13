using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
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
            if (!string.IsNullOrWhiteSpace(UrlBox.Text) && _refreshTarget is null && _editTarget is null)
            {
                _ = RunProbeAsync();
            }
        };

        SaveDirBox.Text = settings.DefaultSaveDir;
        ConnectionsInput.Value = settings.DefaultMaxConnections;

        var queueItems = new List<string> { LocalizationService.Instance["AddModal.NoQueue"] };
        queueItems.AddRange(queues.Select(q => q.Name));
        QueueCombo.ItemsSource = queueItems;
        QueueCombo.SelectedIndex = 0;

        if (!string.IsNullOrWhiteSpace(initialUrl))
            UrlBox.Text = initialUrl;

        if (interceptPayload is not null)
        {
            TitleText.Text = LocalizationService.Instance["AddModal.TitleIntercept"];
            if (!string.IsNullOrWhiteSpace(interceptPayload.FileName)) FileNameBox.Text = interceptPayload.FileName;
            if (!string.IsNullOrWhiteSpace(interceptPayload.Referer)) RefererBox.Text = interceptPayload.Referer;
            if (!string.IsNullOrWhiteSpace(interceptPayload.UserAgent)) UserAgentBox.Text = interceptPayload.UserAgent;
            if (!string.IsNullOrWhiteSpace(interceptPayload.Cookies)) CookiesBox.Text = interceptPayload.Cookies;
        }
        else if (refreshTarget is not null)
        {
            TitleText.Text = LocalizationService.Instance["AddModal.TitleRefresh"];
            SubmitBtn.Content = LocalizationService.Instance["AddModal.SaveRefresh"];
            LaterBtn.IsVisible = false;
            FileFieldsPanel.IsVisible = false;
            RefererBox.Text = refreshTarget.Referer ?? "";
            UserAgentBox.Text = refreshTarget.UserAgent ?? "";
        }
        else if (editTarget is not null)
        {
            TitleText.Text = LocalizationService.Instance["Action.EditProperties"];
            SubmitBtn.Content = LocalizationService.Instance["Queue.Save"];
            LaterBtn.IsVisible = false;
            UrlBox.Text = editTarget.Url;
            FileNameBox.Text = editTarget.FileName;
            SaveDirBox.Text = editTarget.SaveDir;
            ConnectionsInput.Value = editTarget.MaxConnections;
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
        }
        else
        {
            TitleText.Text = LocalizationService.Instance["AddModal.TitleNew"];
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

            ProbeMetaBar.IsVisible = true;
            ProbeResumableText.Text = res.Resumable
                ? "Accept-Ranges: bytes (Hỗ trợ đa luồng nối tiếp)"
                : "1 luồng tuần tự (Không hỗ trợ nối tiếp)";
            ProbeSizeText.Text = $"{Formatters.FormatBytes(res.TotalBytes, "Không rõ")} · Trống {Formatters.FormatBytes(res.DiskFreeBytes)}";
        }
        catch (Exception ex)
        {
            ShowError(ex.Message);
        }
        finally
        {
            ProbeBtn.IsEnabled = true;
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
            ushort maxConns = (ushort)Math.Clamp((int)(ConnectionsInput.Value ?? 16), 1, 32);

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
