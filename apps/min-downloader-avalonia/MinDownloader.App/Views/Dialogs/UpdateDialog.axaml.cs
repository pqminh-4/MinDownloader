using Avalonia.Controls;
using Avalonia.Interactivity;
using MinDownloader.App.Models;
using MinDownloader.App.Services;

namespace MinDownloader.App.Views.Dialogs;

public partial class UpdateDialog : Window
{
    private readonly MinCoreBridge _bridge;
    private readonly UpdateInfo _info;

    public event Action? VersionSkipped;
    public event Action? InstallerLaunched;

    public UpdateDialog()
    {
        _bridge = null!;
        _info = new UpdateInfo();
        InitializeComponent();
    }

    public UpdateDialog(MinCoreBridge bridge, UpdateInfo info)
    {
        _bridge = bridge;
        _info = info;
        InitializeComponent();

        CurrentVerText.Text = $"v{info.CurrentVersion}";
        LatestVerText.Text = $"v{info.LatestVersion ?? info.CurrentVersion}";
        NotesText.Text = string.IsNullOrWhiteSpace(info.ReleaseNotes)
            ? "Bao gồm các cải tiến hiệu năng, sửa lỗi và nâng cấp động cơ tải đa luồng."
            : info.ReleaseNotes;

        _bridge.UpdateProgressReceived += OnProgress;
        Opened += (_, _) => WindowsShellInterop.ApplyWindowDwmStyle(this, ThemeService.Instance.IsDarkEffective);
        Closed += (_, _) => _bridge.UpdateProgressReceived -= OnProgress;
    }

    private void OnProgress(UpdateProgressEvent ev)
    {
        ProgressPanel.IsVisible = true;
        DownloadBar.Value = ev.Percent;
        StageText.Text = ev.Message ?? ev.Stage;
        if (string.Equals(ev.Stage, "error", StringComparison.OrdinalIgnoreCase))
        {
            InstallBtn.IsEnabled = true;
        }
    }

    private async void OnUpdateNowClick(object? sender, RoutedEventArgs e)
    {
        InstallBtn.IsEnabled = false;
        ProgressPanel.IsVisible = true;
        StageText.Text = "Đang tải gói cập nhật đã ký số Ed25519...";
        try
        {
            await _bridge.InstallAvailableUpdateAsync();
            StageText.Text = "Đã khởi chạy trình cài đặt nâng cấp — đang thoát ứng dụng...";
            InstallerLaunched?.Invoke();
        }
        catch (Exception ex)
        {
            StageText.Text = $"Lỗi: {ex.Message}";
            InstallBtn.IsEnabled = true;
        }
    }

    private async void OnOpenReleasePageClick(object? sender, RoutedEventArgs e)
    {
        try { await _bridge.OpenReleasePageAsync(_info.ReleaseUrl); } catch { }
    }

    private async void OnSkipClick(object? sender, RoutedEventArgs e)
    {
        if (!string.IsNullOrWhiteSpace(_info.LatestVersion))
        {
            try
            {
                await _bridge.SkipUpdateVersionAsync(_info.LatestVersion);
                VersionSkipped?.Invoke();
            }
            catch { }
        }
        Close(false);
    }

    private void OnLaterClick(object? sender, RoutedEventArgs e) => Close(false);
}
