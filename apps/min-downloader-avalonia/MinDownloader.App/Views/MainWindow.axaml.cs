using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Platform.Storage;
using Avalonia.VisualTree;
using MinDownloader.App.Services;
using MinDownloader.App.ViewModels;

namespace MinDownloader.App.Views;

public partial class MainWindow : Window
{
    public MainStudioViewModel? ViewModel => DataContext as MainStudioViewModel;

    public MainWindow()
    {
        InitializeComponent();
        Opened += (_, _) => WindowsShellInterop.ApplyWindowDwmStyle(this, ThemeService.Instance.IsDarkEffective);

        AddHandler(DragDrop.DragEnterEvent, OnDragEnter);
        AddHandler(DragDrop.DragLeaveEvent, OnDragLeave);
        AddHandler(DragDrop.DropEvent, OnDrop);
    }

    protected override void OnKeyDown(KeyEventArgs e)
    {
        base.OnKeyDown(e);
        if (ViewModel is null) return;

        if (e.Key == Key.Escape && ViewModel.IsCommandPaletteOpen)
        {
            ViewModel.IsCommandPaletteOpen = false;
            e.Handled = true;
            return;
        }

        if (e.KeyModifiers.HasFlag(KeyModifiers.Control))
        {
            switch (e.Key)
            {
                case Key.K:
                    ViewModel.ToggleCommandPalette();
                    if (ViewModel.IsCommandPaletteOpen) PaletteInput.Focus();
                    e.Handled = true;
                    return;
                case Key.N:
                    ViewModel.OpenAddUrl();
                    e.Handled = true;
                    return;
                case Key.M:
                    ViewModel.OpenMediaGrabber();
                    e.Handled = true;
                    return;
                case Key.B:
                    ViewModel.OpenBatchModal();
                    e.Handled = true;
                    return;
                case Key.Q:
                    ViewModel.OpenQueueModal();
                    e.Handled = true;
                    return;
                case Key.F:
                    SearchBox.Focus();
                    e.Handled = true;
                    return;
                case Key.OemComma:
                    ViewModel.OpenSettingsModal();
                    e.Handled = true;
                    return;
                case Key.A:
                    if (FocusManager?.GetFocusedElement() is not TextBox)
                    {
                        ViewModel.SelectAllFiltered();
                        e.Handled = true;
                    }
                    return;
            }
        }

        // List keyboard navigation when not typing in a TextBox
        if (!ViewModel.IsCommandPaletteOpen && FocusManager?.GetFocusedElement() is not TextBox)
        {
            if (e.Key == Key.Space && ViewModel.SelectedTask is not null)
            {
                _ = ViewModel.ToggleTaskPauseResumeAsync(ViewModel.SelectedTask);
                e.Handled = true;
            }
            else if (e.Key == Key.Enter && ViewModel.SelectedTask is { } sel)
            {
                if (sel.IsCompleted) _ = ViewModel.OpenTaskFileAsync(sel);
                else ViewModel.OpenTransferPopup(sel);
                e.Handled = true;
            }
            else if (e.Key == Key.Delete && ViewModel.SelectedTask is not null)
            {
                ViewModel.RequestDeleteTask(ViewModel.SelectedTask);
                e.Handled = true;
            }
        }
    }

    private void OnTopBarPointerPressed(object? sender, PointerPressedEventArgs e)
    {
        if (!e.GetCurrentPoint(this).Properties.IsLeftButtonPressed) return;
        // Only start window drag if not clicking an interactive Button or TextBox
        if (e.Source is Visual v && (v.FindAncestorOfType<Button>() is not null || v.FindAncestorOfType<TextBox>() is not null))
            return;
        BeginMoveDrag(e);
    }

    private void OnTopBarDoubleTapped(object? sender, TappedEventArgs e)
    {
        if (e.Source is Visual v && (v.FindAncestorOfType<Button>() is not null || v.FindAncestorOfType<TextBox>() is not null))
            return;
        WindowState = WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized;
    }

    private void OnMinimizeClick(object? sender, RoutedEventArgs e) => WindowState = WindowState.Minimized;

    private void OnMaximizeRestoreClick(object? sender, RoutedEventArgs e)
        => WindowState = WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized;

    private void OnCloseClick(object? sender, RoutedEventArgs e) => Close();

    private void OnThemeButtonPointerReleased(object? sender, PointerReleasedEventArgs e)
    {
        if (e.InitialPressMouseButton == MouseButton.Right && ViewModel is not null)
        {
            _ = ViewModel.SetThemeAsync("system");
            ViewModel.ShowToast(LocalizationService.Instance.Language == "vi"
                ? "Đã chuyển giao diện tự động theo Windows"
                : "Theme set to follow Windows");
            e.Handled = true;
        }
    }

    private void OnDownloadCardPointerPressed(object? sender, PointerPressedEventArgs e)
    {
        if (sender is Border { DataContext: DownloadItemViewModel item } && ViewModel is not null)
        {
            ViewModel.SelectTask(item);
        }
    }

    private void OnDownloadCardDoubleTapped(object? sender, TappedEventArgs e)
    {
        if (e.Source is Visual v && (v.FindAncestorOfType<Button>() is not null || v.FindAncestorOfType<CheckBox>() is not null))
            return;
        if (sender is Border { DataContext: DownloadItemViewModel item } && ViewModel is not null)
        {
            if (item.IsCompleted)
                _ = ViewModel.OpenTaskFileAsync(item);
            else
                ViewModel.OpenTransferPopup(item);
        }
    }

    private void OnSortSelectionChanged(object? sender, SelectionChangedEventArgs e)
    {
        if (sender is ComboBox { SelectedItem: ComboBoxItem { Tag: string sortKey } } && ViewModel is not null)
        {
            if (ViewModel.SortBy != sortKey)
            {
                ViewModel.SortBy = sortKey;
                ViewModel.SortDescending = sortKey != "name";
            }
        }
    }

    private async void OnImportLinksClick(object? sender, RoutedEventArgs e)
    {
        if (ViewModel is null) return;
        try
        {
            var files = await StorageProvider.OpenFilePickerAsync(new FilePickerOpenOptions
            {
                Title = LocalizationService.Instance["Action.Import"],
                AllowMultiple = false,
                FileTypeFilter =
                [
                    new FilePickerFileType("Download Lists") { Patterns = ["*.txt", "*.ef2", "*.json"] }
                ]
            });
            var file = files.FirstOrDefault();
            if (file is null) return;
            var localPath = file.TryGetLocalPath();
            if (string.IsNullOrEmpty(localPath)) return;
            var ext = Path.GetExtension(localPath).TrimStart('.').ToLowerInvariant();
            var content = await File.ReadAllTextAsync(localPath);
            await ViewModel.ImportLinksContentAsync(ext, content, startImmediately: false);
        }
        catch (Exception ex) { ViewModel.ShowToast(ex.Message, isError: true); }
    }

    private async void OnExportLinksClick(object? sender, RoutedEventArgs e)
    {
        if (ViewModel is null) return;
        try
        {
            var file = await StorageProvider.SaveFilePickerAsync(new FilePickerSaveOptions
            {
                Title = LocalizationService.Instance["Action.Export"],
                SuggestedFileName = "min-downloads.txt",
                DefaultExtension = "txt",
                FileTypeChoices =
                [
                    new FilePickerFileType("Plain Text URLs (.txt)") { Patterns = ["*.txt"] },
                    new FilePickerFileType("IDM Export Format (.ef2)") { Patterns = ["*.ef2"] },
                    new FilePickerFileType("JSON Archive (.json)") { Patterns = ["*.json"] }
                ]
            });
            if (file is null) return;
            var localPath = file.TryGetLocalPath();
            if (string.IsNullOrEmpty(localPath)) return;
            var ext = Path.GetExtension(localPath).TrimStart('.').ToLowerInvariant();
            if (ext is not ("txt" or "ef2" or "json")) ext = "txt";
            var res = await ViewModel.ExportTasksContentAsync(ext);
            await File.WriteAllTextAsync(localPath, res.Content);
            ViewModel.ShowToast(LocalizationService.Instance.Language == "vi"
                ? $"Đã xuất {res.Count} tác vụ ra {Path.GetFileName(localPath)}."
                : $"Exported {res.Count} tasks to {Path.GetFileName(localPath)}.");
        }
        catch (Exception ex) { ViewModel.ShowToast(ex.Message, isError: true); }
    }

    private async void OnCopyComputedChecksumClick(object? sender, RoutedEventArgs e)
    {
        var hash = ViewModel?.SelectedTask?.ComputedChecksum;
        if (string.IsNullOrWhiteSpace(hash) || Clipboard is null) return;
        await Clipboard.SetTextAsync(hash);
        ViewModel?.ShowToast(LocalizationService.Instance["Checksum.Copied"]);
    }

    private void OnDragEnter(object? sender, DragEventArgs e)
    {
        if (ViewModel is not null) ViewModel.IsDragOver = true;
    }

    private void OnDragLeave(object? sender, DragEventArgs e)
    {
        if (ViewModel is not null) ViewModel.IsDragOver = false;
    }

    private async void OnDrop(object? sender, DragEventArgs e)
    {
        if (ViewModel is null) return;
        ViewModel.IsDragOver = false;
        try
        {
#pragma warning disable CS0618
            var files = e.Data.GetFiles();
            if (files is not null)
            {
                var paths = files.Select(f => f.TryGetLocalPath()).Where(p => !string.IsNullOrEmpty(p)).Cast<string>().ToList();
                if (paths.Count > 0)
                {
                    await ViewModel.HandleDroppedFilesAsync(paths);
                    return;
                }
            }
            var text = e.Data.GetText();
#pragma warning restore CS0618
            if (!string.IsNullOrWhiteSpace(text))
            {
                ViewModel.HandleDroppedText(text);
            }
        }
        catch (Exception ex) { ViewModel.ShowToast(ex.Message, isError: true); }
    }

    private void OnPaletteBackdropPressed(object? sender, PointerPressedEventArgs e)
    {
        if (e.Source == sender && ViewModel is not null)
        {
            ViewModel.IsCommandPaletteOpen = false;
        }
    }

    private void OnPaletteKeyDown(object? sender, KeyEventArgs e)
    {
        if (ViewModel is null) return;
        if (e.Key == Key.Escape)
        {
            ViewModel.IsCommandPaletteOpen = false;
            e.Handled = true;
        }
        else if (e.Key == Key.Down && ViewModel.PaletteResults.Count > 0)
        {
            ViewModel.PaletteSelectedIndex = (ViewModel.PaletteSelectedIndex + 1) % ViewModel.PaletteResults.Count;
            e.Handled = true;
        }
        else if (e.Key == Key.Up && ViewModel.PaletteResults.Count > 0)
        {
            ViewModel.PaletteSelectedIndex = (ViewModel.PaletteSelectedIndex - 1 + ViewModel.PaletteResults.Count) % ViewModel.PaletteResults.Count;
            e.Handled = true;
        }
        else if (e.Key == Key.Enter && ViewModel.PaletteSelectedIndex >= 0 && ViewModel.PaletteSelectedIndex < ViewModel.PaletteResults.Count)
        {
            ViewModel.ExecutePaletteEntry(ViewModel.PaletteResults[ViewModel.PaletteSelectedIndex]);
            e.Handled = true;
        }
    }

    private void OnPaletteListDoubleTapped(object? sender, TappedEventArgs e)
    {
        if (ViewModel is null) return;
        if (ViewModel.PaletteSelectedIndex >= 0 && ViewModel.PaletteSelectedIndex < ViewModel.PaletteResults.Count)
        {
            ViewModel.ExecutePaletteEntry(ViewModel.PaletteResults[ViewModel.PaletteSelectedIndex]);
        }
    }
}
