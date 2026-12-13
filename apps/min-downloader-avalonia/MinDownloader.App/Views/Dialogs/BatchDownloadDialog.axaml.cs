using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Platform.Storage;
using Avalonia.VisualTree;
using CommunityToolkit.Mvvm.ComponentModel;
using MinDownloader.App.Models;
using MinDownloader.App.Services;

namespace MinDownloader.App.Views.Dialogs;

public sealed partial class SelectableBatchItem : ObservableObject
{
    public BatchPreviewItem Item { get; }
    public string Url => Item.Url;
    public string SuggestedFileName => Item.SuggestedFileName;
    public string Category => Item.Category;
    [ObservableProperty] private bool _isSelected = true;

    public SelectableBatchItem(BatchPreviewItem item) => Item = item;
}

public partial class BatchDownloadDialog : Window
{
    private readonly MinCoreBridge _bridge;
    private readonly AppSettings _settings;
    private readonly List<DownloadQueue> _queues;
    private List<SelectableBatchItem> _items = [];

    public BatchDownloadDialog()
    {
        _bridge = null!;
        _settings = new AppSettings();
        _queues = [];
        InitializeComponent();
    }

    public BatchDownloadDialog(MinCoreBridge bridge, AppSettings settings, List<DownloadQueue>? queues = null)
    {
        _bridge = bridge;
        _settings = settings;
        _queues = queues ?? [];
        InitializeComponent();
        SaveDirBox.Text = settings.DefaultSaveDir;

        var queueNames = new List<string> { LocalizationService.Instance["AddModal.NoQueue"] };
        queueNames.AddRange(_queues.Select(q => q.Name));
        QueueCombo.ItemsSource = queueNames;
        QueueCombo.SelectedIndex = 0;

        Opened += (_, _) => WindowsShellInterop.ApplyWindowDwmStyle(this, ThemeService.Instance.IsDarkEffective);
    }

    private void OnInsertPresetClick(object? sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: string token })
        {
            PatternBox.Text = (PatternBox.Text ?? "") + token;
        }
    }

    private async void OnBrowseDirClick(object? sender, RoutedEventArgs e)
    {
        var folders = await StorageProvider.OpenFolderPickerAsync(new FolderPickerOpenOptions
        {
            AllowMultiple = false,
            Title = "Chọn thư mục lưu hàng loạt"
        });
        var path = folders.FirstOrDefault()?.TryGetLocalPath();
        if (!string.IsNullOrEmpty(path)) SaveDirBox.Text = path;
    }

    private async void OnImportFileClick(object? sender, RoutedEventArgs e)
    {
        try
        {
            var files = await StorageProvider.OpenFilePickerAsync(new FilePickerOpenOptions
            {
                AllowMultiple = false,
                Title = "Nhập tệp danh sách liên kết (.txt / .ef2 / .json)",
                FileTypeFilter = [new FilePickerFileType("Link Lists") { Patterns = ["*.txt", "*.ef2", "*.json"] }]
            });
            var file = files.FirstOrDefault();
            if (file is null) return;
            var path = file.TryGetLocalPath();
            if (string.IsNullOrEmpty(path)) return;
            var ext = Path.GetExtension(path).TrimStart('.').ToLowerInvariant();
            var content = await File.ReadAllTextAsync(path);
            string? saveDir = string.IsNullOrWhiteSpace(SaveDirBox.Text) ? null : SaveDirBox.Text.Trim();
            string? queueId = QueueCombo.SelectedIndex > 0 && QueueCombo.SelectedIndex - 1 < _queues.Count
                ? _queues[QueueCombo.SelectedIndex - 1].Id
                : null;
            await _bridge.ImportLinksAsync(ext, content, saveDir, queueId, StartNowCheck.IsChecked == true);
            Close(true);
        }
        catch (Exception ex)
        {
            ErrorText.Text = ex.Message;
            ErrorText.IsVisible = true;
        }
    }

    private async void OnExpandClick(object? sender, RoutedEventArgs e)
    {
        string raw = PatternBox.Text?.Trim() ?? "";
        if (string.IsNullOrWhiteSpace(raw)) return;
        ErrorText.IsVisible = false;
        try
        {
            string? referer = string.IsNullOrWhiteSpace(RefererBox.Text) ? null : RefererBox.Text.Trim();
            var expanded = new List<SelectableBatchItem>();
            foreach (var line in raw.Split(['\r', '\n'], StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries))
            {
                var part = await _bridge.ExpandBatchPatternAsync(new BatchExpandRequest { Pattern = line, Referer = referer });
                expanded.AddRange(part.Select(p => new SelectableBatchItem(p)));
            }
            _items = expanded;
            PreviewList.ItemsSource = _items;
            UpdateAddButtonCount();
        }
        catch (Exception ex)
        {
            ErrorText.Text = ex.Message;
            ErrorText.IsVisible = true;
        }
    }

    private void OnSelectAllClick(object? sender, RoutedEventArgs e)
    {
        foreach (var it in _items) it.IsSelected = true;
        UpdateAddButtonCount();
    }

    private void OnDeselectAllClick(object? sender, RoutedEventArgs e)
    {
        foreach (var it in _items) it.IsSelected = false;
        UpdateAddButtonCount();
    }

    private void OnItemCheckChanged(object? sender, RoutedEventArgs e) => UpdateAddButtonCount();

    private void UpdateAddButtonCount()
    {
        int selected = _items.Count(x => x.IsSelected);
        AddBatchBtn.IsEnabled = selected > 0;
        AddBatchBtn.Content = $"{LocalizationService.Instance["Batch.AddBtn"]} ({selected})";
    }

    private async void OnAddBatchClick(object? sender, RoutedEventArgs e)
    {
        var chosen = _items.Where(x => x.IsSelected).ToList();
        if (chosen.Count == 0) return;
        AddBatchBtn.IsEnabled = false;
        try
        {
            string? saveDir = string.IsNullOrWhiteSpace(SaveDirBox.Text) ? null : SaveDirBox.Text.Trim();
            string? queueId = QueueCombo.SelectedIndex > 0 && QueueCombo.SelectedIndex - 1 < _queues.Count
                ? _queues[QueueCombo.SelectedIndex - 1].Id
                : null;
            string? referer = string.IsNullOrWhiteSpace(RefererBox.Text) ? null : RefererBox.Text.Trim();
            string? cookies = string.IsNullOrWhiteSpace(CookiesBox.Text) ? null : CookiesBox.Text.Trim();

            var reqs = chosen.Select(it => new AddDownloadRequest
            {
                Url = it.Url,
                FileName = it.SuggestedFileName,
                SaveDir = saveDir,
                Category = it.Category,
                QueueId = queueId,
                Referer = referer,
                Cookies = cookies,
                MaxConnections = _settings.DefaultMaxConnections,
                StartImmediately = StartNowCheck.IsChecked == true
            }).ToList();

            await _bridge.AddBatchDownloadsAsync(reqs);
            Close(true);
        }
        catch (Exception ex)
        {
            ErrorText.Text = ex.Message;
            ErrorText.IsVisible = true;
            AddBatchBtn.IsEnabled = true;
        }
    }

    private void OnHeaderPointerPressed(object? sender, PointerPressedEventArgs e)
    {
        if (!e.GetCurrentPoint(this).Properties.IsLeftButtonPressed) return;
        if (e.Source is Visual v && v.FindAncestorOfType<Button>() is not null) return;
        BeginMoveDrag(e);
    }

    private void OnCancelClick(object? sender, RoutedEventArgs e) => Close(false);
}
