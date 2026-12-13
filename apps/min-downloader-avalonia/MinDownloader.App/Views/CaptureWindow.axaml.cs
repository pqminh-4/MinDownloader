using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Platform.Storage;
using Avalonia.VisualTree;
using MinDownloader.App.Services;
using MinDownloader.App.ViewModels;

namespace MinDownloader.App.Views;

public partial class CaptureWindow : Window
{
    public CaptureWindowViewModel? ViewModel => DataContext as CaptureWindowViewModel;

    public CaptureWindow()
    {
        InitializeComponent();
        Opened += (_, _) => WindowsShellInterop.ApplyWindowDwmStyle(this, ThemeService.Instance.IsDarkEffective);
        Closing += (_, _) => ViewModel?.DismissSessionOnce();
    }

    private void OnHeaderPointerPressed(object? sender, PointerPressedEventArgs e)
    {
        if (!e.GetCurrentPoint(this).Properties.IsLeftButtonPressed) return;
        if (e.Source is Visual v && v.FindAncestorOfType<Button>() is not null) return;
        BeginMoveDrag(e);
    }

    private async void OnBrowseFolderClick(object? sender, RoutedEventArgs e)
    {
        if (ViewModel is null) return;
        var folders = await StorageProvider.OpenFolderPickerAsync(new FolderPickerOpenOptions
        {
            AllowMultiple = false,
            Title = "Chọn thư mục lưu tệp"
        });
        var path = folders.FirstOrDefault()?.TryGetLocalPath();
        if (!string.IsNullOrEmpty(path)) ViewModel.SaveDir = path;
    }
}
