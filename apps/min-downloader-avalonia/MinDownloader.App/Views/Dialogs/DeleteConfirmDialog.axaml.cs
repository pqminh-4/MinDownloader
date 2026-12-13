using Avalonia.Controls;
using Avalonia.Interactivity;
using MinDownloader.App.Services;

namespace MinDownloader.App.Views.Dialogs;

public partial class DeleteConfirmDialog : Window
{
    public bool DeleteFromDisk => DeleteDiskCheck.IsChecked == true;

    public DeleteConfirmDialog()
    {
        InitializeComponent();
    }

    public DeleteConfirmDialog(int count, string? firstName = null)
    {
        InitializeComponent();
        Opened += (_, _) => WindowsShellInterop.ApplyWindowDwmStyle(this, ThemeService.Instance.IsDarkEffective);
        SubtitleText.Text = count == 1 && !string.IsNullOrWhiteSpace(firstName)
            ? $"Bạn có chắc muốn xóa tác vụ \"{firstName}\" khỏi danh sách?"
            : $"Bạn có chắc muốn xóa {count} tác vụ đã chọn khỏi danh sách?";
    }

    private void OnConfirmClick(object? sender, RoutedEventArgs e) => Close(true);
    private void OnCancelClick(object? sender, RoutedEventArgs e) => Close(false);
}
