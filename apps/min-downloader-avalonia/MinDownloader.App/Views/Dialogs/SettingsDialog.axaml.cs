using System.Diagnostics;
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

public sealed partial class EditableCategoryRule : ObservableObject
{
    public string Category { get; init; } = "other";
    public string CategoryTitle => Category.ToUpperInvariant();
    [ObservableProperty] private string _extensionsCsv = string.Empty;
    [ObservableProperty] private string _saveDir = string.Empty;
}

public partial class SettingsDialog : Window
{
    private readonly MinCoreBridge _bridge;
    private AppSettings _settings;
    private List<EditableCategoryRule> _categoryRules = [];
    private List<SiteRule> _siteRules = [];

    public event Action? CheckUpdateRequested;

    public SettingsDialog()
    {
        _bridge = null!;
        _settings = new AppSettings();
        InitializeComponent();
    }

    public SettingsDialog(MinCoreBridge bridge, AppSettings current)
    {
        _bridge = bridge;
        _settings = current;
        InitializeComponent();
        LoadFromSettings(current);

        Opened += async (_, _) =>
        {
            WindowsShellInterop.ApplyWindowDwmStyle(this, ThemeService.Instance.IsDarkEffective);
            await RefreshLiveStatusAsync();
        };
    }

    private async Task RefreshLiveStatusAsync()
    {
        try
        {
            var rpc = await _bridge.GetRpcBridgeStatusAsync();
            RpcDot.Fill = new SolidColorBrush(Color.Parse(rpc.Running ? "#10B981" : "#EF4444"));
            RpcStatusDesc.Text = rpc.Running
                ? $"ĐANG LẮNG NGHE tại 127.0.0.1:{rpc.BoundPort ?? rpc.ConfiguredPort}"
                : $"NGOẠI TUYẾN ({rpc.Error ?? "chưa lắng nghe"})";
        }
        catch { }

        try
        {
            var extDir = await _bridge.GetExtensionInstallDirAsync();
            ExtensionDirBox.Text = string.IsNullOrWhiteSpace(extDir) ? "(Không tìm thấy thư mục browser-extension)" : extDir;
        }
        catch { }

        try
        {
            var bin = await _bridge.GetBinaryToolsStatusAsync();
            BinariesStatusText.Text =
                $"yt-dlp: {(bin.YtdlpAvailable ? $"{bin.YtdlpVersion ?? "OK"} ({bin.YtdlpPath})" : "Chưa cài đặt")}\n" +
                $"FFmpeg: {(bin.FfmpegAvailable ? $"{bin.FfmpegVersion ?? "OK"} ({bin.FfmpegPath})" : "Chưa cài đặt")}";
        }
        catch { }

        VersionStatusText.Text = $"Core v{_bridge.CoreVersion} · App v{MinCoreBridge.GetAssemblyVersion()} · ZERO WebView2";
    }

    private void LoadFromSettings(AppSettings s)
    {
        DefaultSaveDirBox.Text = s.DefaultSaveDir;
        DefaultConnInput.Value = s.DefaultMaxConnections;
        MinSplitMbInput.Value = Math.Max(1, s.MinSplitSizeBytes / (1024 * 1024));
        GlobalLimiterCheck.IsChecked = s.SpeedLimiterEnabled;
        GlobalLimitMbpsBox.Text = s.GlobalSpeedLimitBps is > 0
            ? Formatters.FormatInvariantDouble(s.GlobalSpeedLimitBps.Value / (1024.0 * 1024.0))
            : "";
        AutoCaptureMbInput.Value = s.AutoCaptureMinSizeBytes / (1024 * 1024);

        MaxRetriesInput.Value = s.MaxRetries;
        ConnectTimeoutInput.Value = s.ConnectTimeoutSecs;
        ReadTimeoutInput.Value = s.ReadTimeoutSecs;
        SelectComboTag(DuplicatePolicyCombo, s.DuplicateUrlPolicy);
        DefaultUserAgentBox.Text = s.DefaultUserAgent ?? "";

        // Bandwidth schedule
        if (s.BandwidthSchedule is { } bw)
        {
            BwScheduleEnableCheck.IsChecked = bw.Enabled;
            BwStartBox.Text = bw.StartTime;
            BwStopBox.Text = bw.StopTime;
            BwLimitMbpsBox.Text = bw.ScheduledSpeedLimitBps is > 0
                ? Formatters.FormatInvariantDouble(bw.ScheduledSpeedLimitBps.Value / (1024.0 * 1024.0))
                : "";
        }
        else
        {
            BwScheduleEnableCheck.IsChecked = false;
            BwStartBox.Text = "09:00";
            BwStopBox.Text = "18:00";
            BwLimitMbpsBox.Text = "";
        }

        // Proxy
        SelectComboTag(ProxyModeCombo, s.Proxy.Mode);
        SelectComboTag(ProxyProtoCombo, s.Proxy.Protocol);
        ProxyHostBox.Text = s.Proxy.Host;
        ProxyPortInput.Value = s.Proxy.Port;
        ProxyUserBox.Text = s.Proxy.Username ?? "";
        ProxyPassBox.Text = s.Proxy.Password ?? "";
        ProxyBypassBox.Text = string.Join(", ", s.Proxy.Bypass);

        // Categories
        _categoryRules = s.CategoryRules.Select(r => new EditableCategoryRule
        {
            Category = r.Category,
            ExtensionsCsv = string.Join(", ", r.Extensions),
            SaveDir = r.SaveDir
        }).ToList();
        CategoryRulesList.ItemsSource = _categoryRules;

        // Binaries
        YtdlpPathBox.Text = s.YtdlpPath ?? "";
        FfmpegPathBox.Text = s.FfmpegPath ?? "";

        // Extension
        RpcPortInput.Value = s.RpcPort;
        RpcTokenBox.Text = s.RpcToken;

        // System & UI
        ThemeCombo.SelectedIndex = s.Theme switch { "light" => 1, "dark" => 2, _ => 0 };
        LanguageCombo.SelectedIndex = s.Language == "en" ? 1 : 0;

        NotificationsCheck.IsChecked = s.NotificationsEnabled;
        SoundCheck.IsChecked = s.CompletionSoundEnabled;
        AutoExtractCheck.IsChecked = s.AutoExtractArchives;
        DefenderScanCheck.IsChecked = s.AntivirusScanEnabled;

        StandaloneCaptureCheck.IsChecked = s.StandaloneCaptureWindow;
        SkipCaptureCheck.IsChecked = s.SkipCaptureDialog;
        ClipboardMonitorCheck.IsChecked = s.ClipboardMonitorEnabled;
        ClipboardPopupCheck.IsChecked = s.ClipboardPopupEnabled;
        AutoOpenTransferManualCheck.IsChecked = s.AutoOpenTransferWindowManual;
        AutoCloseTransferCheck.IsChecked = s.AutoCloseTransferOnComplete;

        CloseToTrayCheck.IsChecked = s.CloseToTray;
        LaunchAtStartupCheck.IsChecked = s.LaunchAtStartup;
        StartMinimizedCheck.IsChecked = s.StartMinimizedToTray;
        AutoCheckUpdatesCheck.IsChecked = s.AutoCheckUpdates;

        // Site Rules
        _siteRules = s.SiteRules.ToList();
        SiteRulesList.ItemsSource = null;
        SiteRulesList.ItemsSource = _siteRules;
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

    private async void OnBrowseDefaultDirClick(object? sender, RoutedEventArgs e)
    {
        var folders = await StorageProvider.OpenFolderPickerAsync(new FolderPickerOpenOptions { AllowMultiple = false });
        var path = folders.FirstOrDefault()?.TryGetLocalPath();
        if (!string.IsNullOrEmpty(path)) DefaultSaveDirBox.Text = path;
    }

    private async void OnBrowseCategoryDirClick(object? sender, RoutedEventArgs e)
    {
        if (sender is not Button { Tag: EditableCategoryRule rule }) return;
        var folders = await StorageProvider.OpenFolderPickerAsync(new FolderPickerOpenOptions { AllowMultiple = false });
        var path = folders.FirstOrDefault()?.TryGetLocalPath();
        if (!string.IsNullOrEmpty(path)) rule.SaveDir = path;
    }

    private async void OnBrowseYtdlpClick(object? sender, RoutedEventArgs e)
    {
        var files = await StorageProvider.OpenFilePickerAsync(new FilePickerOpenOptions
        {
            AllowMultiple = false,
            FileTypeFilter = [new FilePickerFileType("Executable") { Patterns = ["*.exe"] }]
        });
        var path = files.FirstOrDefault()?.TryGetLocalPath();
        if (!string.IsNullOrEmpty(path)) YtdlpPathBox.Text = path;
    }

    private async void OnBrowseFfmpegClick(object? sender, RoutedEventArgs e)
    {
        var files = await StorageProvider.OpenFilePickerAsync(new FilePickerOpenOptions
        {
            AllowMultiple = false,
            FileTypeFilter = [new FilePickerFileType("Executable") { Patterns = ["*.exe"] }]
        });
        var path = files.FirstOrDefault()?.TryGetLocalPath();
        if (!string.IsNullOrEmpty(path)) FfmpegPathBox.Text = path;
    }

    private async void OnInstallYtdlpSettingsClick(object? sender, RoutedEventArgs e)
    {
        SettingsInstallYtdlpBtn.IsEnabled = false;
        SaveNotice.Text = "Đang tải / cập nhật yt-dlp...";
        try
        {
            await _bridge.InstallYtdlpAsync();
            await RefreshLiveStatusAsync();
            SaveNotice.Text = "Đã cài đặt yt-dlp thành công!";
        }
        catch (Exception ex) { SaveNotice.Text = ex.Message; }
        finally { SettingsInstallYtdlpBtn.IsEnabled = true; }
    }

    private async void OnInstallFfmpegSettingsClick(object? sender, RoutedEventArgs e)
    {
        SettingsInstallFfmpegBtn.IsEnabled = false;
        SaveNotice.Text = "Đang tải FFmpeg (~80MB)...";
        try
        {
            await _bridge.InstallFfmpegAsync();
            await RefreshLiveStatusAsync();
            SaveNotice.Text = "Đã cài đặt FFmpeg thành công!";
        }
        catch (Exception ex) { SaveNotice.Text = ex.Message; }
        finally { SettingsInstallFfmpegBtn.IsEnabled = true; }
    }

    private async void OnCopyTokenClick(object? sender, RoutedEventArgs e)
    {
        if (Clipboard is null || string.IsNullOrEmpty(RpcTokenBox.Text)) return;
        await Clipboard.SetTextAsync(RpcTokenBox.Text);
        SaveNotice.Text = "Đã sao chép X-Min-Token!";
    }

    private async void OnRegenerateTokenClick(object? sender, RoutedEventArgs e)
    {
        try
        {
            _settings = await _bridge.RegenerateRpcTokenAsync();
            RpcTokenBox.Text = _settings.RpcToken;
            SaveNotice.Text = "Đã tạo mã X-Min-Token mới! Hãy cập nhật lại trong Extension.";
        }
        catch (Exception ex) { SaveNotice.Text = ex.Message; }
    }

    private void OnOpenExtensionDirClick(object? sender, RoutedEventArgs e)
    {
        var dir = ExtensionDirBox.Text;
        if (string.IsNullOrWhiteSpace(dir) || !Directory.Exists(dir)) return;
        try { Process.Start(new ProcessStartInfo("explorer.exe", dir) { UseShellExecute = true }); } catch { }
    }

    private async void OnTestNotificationClick(object? sender, RoutedEventArgs e)
    {
        try
        {
            await _bridge.TestNotificationAsync();
            SaveNotice.Text = "Đã gửi thông báo thử nghiệm!";
        }
        catch (Exception ex) { SaveNotice.Text = ex.Message; }
    }

    private async void OnBackupDbClick(object? sender, RoutedEventArgs e)
    {
        try
        {
            var file = await StorageProvider.SaveFilePickerAsync(new FilePickerSaveOptions
            {
                Title = "Sao lưu cơ sở dữ liệu Min Downloader",
                SuggestedFileName = $"min-downloader-backup-{DateTime.Now:yyyyMMdd}.db",
                DefaultExtension = "db",
                FileTypeChoices = [new FilePickerFileType("SQLite Database") { Patterns = ["*.db"] }]
            });
            var path = file?.TryGetLocalPath();
            if (string.IsNullOrEmpty(path)) return;
            await _bridge.BackupDatabaseAsync(path);
            SaveNotice.Text = $"Đã sao lưu CSDL vào {Path.GetFileName(path)}!";
        }
        catch (Exception ex) { SaveNotice.Text = ex.Message; }
    }

    private async void OnVacuumDbClick(object? sender, RoutedEventArgs e)
    {
        try
        {
            await _bridge.VacuumDatabaseAsync();
            SaveNotice.Text = "Đã tối ưu cơ sở dữ liệu SQLite (VACUUM + ANALYZE)!";
        }
        catch (Exception ex) { SaveNotice.Text = ex.Message; }
    }

    private async void OnCleanupOrphansClick(object? sender, RoutedEventArgs e)
    {
        try
        {
            var res = await _bridge.CleanupOrphanTempFilesAsync();
            SaveNotice.Text = $"Đã dọn {res.RemovedCount} tệp tạm .minpart mồ côi.";
        }
        catch (Exception ex) { SaveNotice.Text = ex.Message; }
    }

    private void OnAddSiteRuleClick(object? sender, RoutedEventArgs e)
    {
        var domain = SiteDomainBox.Text?.Trim();
        if (string.IsNullOrWhiteSpace(domain)) return;
        _siteRules.Add(new SiteRule
        {
            Id = Guid.NewGuid().ToString("N"),
            DomainPattern = domain,
            Username = string.IsNullOrWhiteSpace(SiteUserBox.Text) ? null : SiteUserBox.Text.Trim(),
            Password = string.IsNullOrWhiteSpace(SitePassBox.Text) ? null : SitePassBox.Text
        });
        SiteDomainBox.Text = "";
        SiteUserBox.Text = "";
        SitePassBox.Text = "";
        SiteRulesList.ItemsSource = null;
        SiteRulesList.ItemsSource = _siteRules;
    }

    private void OnDeleteSiteRuleClick(object? sender, RoutedEventArgs e)
    {
        if (sender is not Button { Tag: string id }) return;
        _siteRules.RemoveAll(r => r.Id == id);
        SiteRulesList.ItemsSource = null;
        SiteRulesList.ItemsSource = _siteRules;
    }

    private void OnCheckUpdateNowClick(object? sender, RoutedEventArgs e)
    {
        CheckUpdateRequested?.Invoke();
        Close(false);
    }

    private async void OnSaveClick(object? sender, RoutedEventArgs e)
    {
        ulong? globalBps = null;
        if (Formatters.TryParseInvariantDouble(GlobalLimitMbpsBox.Text, out double mbps) && mbps > 0)
            globalBps = (ulong)(mbps * 1024 * 1024);

        ulong? bwLimitBps = null;
        if (Formatters.TryParseInvariantDouble(BwLimitMbpsBox.Text, out double bwMbps) && bwMbps > 0)
            bwLimitBps = (ulong)(bwMbps * 1024 * 1024);

        var bwSchedule = new BandwidthSchedule
        {
            Enabled = BwScheduleEnableCheck.IsChecked == true,
            StartTime = string.IsNullOrWhiteSpace(BwStartBox.Text) ? "09:00" : BwStartBox.Text.Trim(),
            StopTime = string.IsNullOrWhiteSpace(BwStopBox.Text) ? "18:00" : BwStopBox.Text.Trim(),
            ActiveDays = [0, 1, 2, 3, 4, 5, 6],
            ScheduledSpeedLimitBps = bwLimitBps
        };

        var proxy = new ProxySettings
        {
            Mode = ProxyModeCombo.SelectedItem is ComboBoxItem { Tag: string pm } ? pm : "none",
            Protocol = ProxyProtoCombo.SelectedItem is ComboBoxItem { Tag: string pp } ? pp : "http",
            Host = ProxyHostBox.Text?.Trim() ?? "",
            Port = (ushort)Math.Clamp((int)(ProxyPortInput.Value ?? 0), 0, 65535),
            Username = string.IsNullOrWhiteSpace(ProxyUserBox.Text) ? null : ProxyUserBox.Text.Trim(),
            Password = string.IsNullOrWhiteSpace(ProxyPassBox.Text) ? null : ProxyPassBox.Text,
            Bypass = (ProxyBypassBox.Text ?? "")
                .Split([',', ';'], StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries)
                .ToList()
        };

        var rules = _categoryRules.Select(r => new CategoryRule
        {
            Category = r.Category,
            Extensions = r.ExtensionsCsv
                .Split([',', ' ', ';'], StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries)
                .Select(ext => ext.TrimStart('.').ToLowerInvariant())
                .Distinct()
                .ToList(),
            SaveDir = r.SaveDir.Trim()
        }).ToList();

        string theme = ThemeCombo.SelectedItem is ComboBoxItem { Tag: string t } ? t : "system";
        string lang = LanguageCombo.SelectedItem is ComboBoxItem { Tag: string l } ? l : "vi";
        string dupPolicy = DuplicatePolicyCombo.SelectedItem is ComboBoxItem { Tag: string dp } ? dp : "auto_rename";

        var updated = _settings with
        {
            DefaultSaveDir = DefaultSaveDirBox.Text?.Trim() ?? _settings.DefaultSaveDir,
            DefaultMaxConnections = (ushort)Math.Clamp((int)(DefaultConnInput.Value ?? 16), 1, 32),
            MinSplitSizeBytes = (ulong)Math.Max(1, (int)(MinSplitMbInput.Value ?? 1)) * 1024UL * 1024UL,
            SpeedLimiterEnabled = GlobalLimiterCheck.IsChecked == true,
            GlobalSpeedLimitBps = globalBps,
            AutoCaptureMinSizeBytes = (ulong)Math.Max(0, (int)(AutoCaptureMbInput.Value ?? 1)) * 1024UL * 1024UL,
            MaxRetries = (uint)Math.Clamp((int)(MaxRetriesInput.Value ?? 5), 0, 20),
            ConnectTimeoutSecs = (ulong)Math.Clamp((int)(ConnectTimeoutInput.Value ?? 20), 5, 120),
            ReadTimeoutSecs = (ulong)Math.Clamp((int)(ReadTimeoutInput.Value ?? 30), 5, 300),
            DuplicateUrlPolicy = dupPolicy,
            DefaultUserAgent = string.IsNullOrWhiteSpace(DefaultUserAgentBox.Text) ? null : DefaultUserAgentBox.Text.Trim(),
            BandwidthSchedule = bwSchedule,
            Proxy = proxy,
            CategoryRules = rules,
            YtdlpPath = string.IsNullOrWhiteSpace(YtdlpPathBox.Text) ? null : YtdlpPathBox.Text.Trim(),
            FfmpegPath = string.IsNullOrWhiteSpace(FfmpegPathBox.Text) ? null : FfmpegPathBox.Text.Trim(),
            RpcPort = (ushort)Math.Clamp((int)(RpcPortInput.Value ?? 46890), 1024, 65535),
            Theme = theme,
            Language = lang,
            NotificationsEnabled = NotificationsCheck.IsChecked == true,
            CompletionSoundEnabled = SoundCheck.IsChecked == true,
            AutoExtractArchives = AutoExtractCheck.IsChecked == true,
            AntivirusScanEnabled = DefenderScanCheck.IsChecked == true,
            StandaloneCaptureWindow = StandaloneCaptureCheck.IsChecked == true,
            SkipCaptureDialog = SkipCaptureCheck.IsChecked == true,
            ClipboardMonitorEnabled = ClipboardMonitorCheck.IsChecked == true,
            ClipboardPopupEnabled = ClipboardPopupCheck.IsChecked == true,
            AutoOpenTransferWindowManual = AutoOpenTransferManualCheck.IsChecked == true,
            AutoCloseTransferOnComplete = AutoCloseTransferCheck.IsChecked == true,
            CloseToTray = CloseToTrayCheck.IsChecked == true,
            LaunchAtStartup = LaunchAtStartupCheck.IsChecked == true,
            StartMinimizedToTray = StartMinimizedCheck.IsChecked == true,
            AutoCheckUpdates = AutoCheckUpdatesCheck.IsChecked == true,
            SiteRules = _siteRules
        };

        try
        {
            _settings = await _bridge.UpdateSettingsAsync(updated);
            SaveNotice.Text = LocalizationService.Instance["Settings.Saved"];
            Close(true);
        }
        catch (Exception ex)
        {
            SaveNotice.Text = ex.Message;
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
