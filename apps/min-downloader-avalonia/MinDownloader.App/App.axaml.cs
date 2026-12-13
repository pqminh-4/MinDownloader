using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;
using Avalonia.Platform;
using Avalonia.Threading;
using MinDownloader.App.Models;
using MinDownloader.App.Services;
using MinDownloader.App.ViewModels;
using MinDownloader.App.Views;
using MinDownloader.App.Views.Dialogs;

namespace MinDownloader.App;

public sealed record LaunchOptions(
    bool Autostart,
    bool ForceMinimized,
    bool DemoShowcase,
    string? ThemeOverride,
    string? CaptureScreenshotPath = null,
    string? CaptureDialogsDir = null);

public partial class App : Application
{
    private MinCoreBridge? _bridge;
    private MainStudioViewModel? _mainVm;
    private MainWindow? _mainWindow;
    private MiniDropzoneWindow? _miniDropzone;
    private TrayIcon? _trayIcon;
    private bool _isQuitting;
    private int _popupCascadeOffset;

    private readonly Dictionary<string, TransferPopupWindow> _transferPopups = new();

    public static LaunchOptions StartupOptions { get; set; } = new(false, false, false, null);
    public static SingleInstanceManager? InstanceGuard { get; set; }

    public override void Initialize()
    {
        AvaloniaXamlLoader.Load(this);
    }

    public override void OnFrameworkInitializationCompleted()
    {
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
        {
            desktop.ShutdownMode = ShutdownMode.OnExplicitShutdown;

            _bridge = new MinCoreBridge();
            string? customDb = StartupOptions.DemoShowcase
                ? Path.Combine(Path.GetTempPath(), $"min_dl_showcase_{Guid.NewGuid():N}.db")
                : null;
            _bridge.Initialize(
                dbPath: customDb,
                appVersion: MinCoreBridge.GetAssemblyVersion(),
                enableTelemetry: !StartupOptions.DemoShowcase,
                enableRpc: !StartupOptions.DemoShowcase,
                enableClipboard: !StartupOptions.DemoShowcase);

            _mainVm = new MainStudioViewModel(_bridge);
            WireMainViewModelActions(_mainVm);

            _mainWindow = new MainWindow { DataContext = _mainVm };
            WireWindowIcon(_mainWindow);
            _mainWindow.Closing += OnMainWindowClosing;

            desktop.MainWindow = _mainWindow;
            desktop.Exit += (_, _) => CleanupAndShutdown();

            SetupSystemTray(desktop);
            LocalizationService.Instance.PropertyChanged += (_, _) => RebuildTrayMenu(desktop);
            WireBridgeInterceptEvents();

            InstanceGuard?.StartListening(() => Dispatcher.UIThread.Post(RevealMainWindow));

            _ = InitializeStudioSafeAsync();
        }

        base.OnFrameworkInitializationCompleted();
    }

    private async Task InitializeStudioSafeAsync()
    {
        try
        {
            await InitializeStudioAsync();
        }
        catch (Exception ex)
        {
            RevealMainWindow();
            _mainVm?.ShowToast($"Lỗi khởi động: {ex.Message}", isError: true);
        }
    }

    private async Task InitializeStudioAsync()
    {
        if (_mainVm is null || _mainWindow is null || _bridge is null) return;

        await _mainVm.InitializeAsync();
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime d0)
        {
            RebuildTrayMenu(d0);
        }

        if (!string.IsNullOrWhiteSpace(StartupOptions.ThemeOverride))
        {
            ThemeService.Instance.ApplyTheme(StartupOptions.ThemeOverride);
            _mainVm.IsDarkTheme = ThemeService.Instance.IsDarkEffective;
        }

        if (StartupOptions.DemoShowcase)
        {
            InjectShowcaseTelemetry(_mainVm);
        }

        bool startHidden = _trayIcon is not null &&
            (StartupOptions.ForceMinimized || (StartupOptions.Autostart && _mainVm.Settings.StartMinimizedToTray));

        if (!startHidden)
        {
            RevealMainWindow();
            if (_mainVm.Settings.ShowMiniWidget && !StartupOptions.DemoShowcase)
            {
                ShowMiniDropzone();
            }
        }

        if (!string.IsNullOrWhiteSpace(StartupOptions.CaptureDialogsDir) && _mainWindow is not null)
        {
            await CaptureRedesignedDialogsAsync(StartupOptions.CaptureDialogsDir, StartupOptions.ThemeOverride ?? "light");
            if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime d2)
            {
                QuitApplication(d2);
            }
            return;
        }

        if (!string.IsNullOrWhiteSpace(StartupOptions.CaptureScreenshotPath) && _mainWindow is not null)
        {
            var outPath = StartupOptions.CaptureScreenshotPath;
            await Task.Delay(1100);
            await Dispatcher.UIThread.InvokeAsync(() =>
            {
                var dir = Path.GetDirectoryName(outPath);
                if (!string.IsNullOrEmpty(dir)) Directory.CreateDirectory(dir);
                double scale = 1.5;
                int pw = Math.Max(1, (int)Math.Round(_mainWindow.Bounds.Width * scale));
                int ph = Math.Max(1, (int)Math.Round(_mainWindow.Bounds.Height * scale));
                using var rtb = new Avalonia.Media.Imaging.RenderTargetBitmap(
                    new PixelSize(pw, ph),
                    new Vector(96 * scale, 96 * scale));
                rtb.Render(_mainWindow);
                rtb.Save(outPath);
            });
            if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime d)
            {
                QuitApplication(d);
            }
        }
    }

    private void WireMainViewModelActions(MainStudioViewModel vm)
    {
        vm.OpenAddDialogRequested += async (initialUrl, refreshTarget) =>
        {
            try
            {
                if (_mainWindow is null || _bridge is null) return;
                var dlg = new AddDownloadDialog(_bridge, vm.Settings, vm.Queues.ToList(), initialUrl, refreshTarget);
                WireWindowIcon(dlg);
                var ok = await dlg.ShowDialog<bool>(_mainWindow);
                if (ok && dlg.ResultTask is not null && vm.Settings.AutoOpenTransferWindowManual && refreshTarget is null)
                {
                    OpenOrFocusTransferPopup(dlg.ResultTask.Id);
                }
            }
            catch (Exception ex) { vm.ShowToast(ex.Message, isError: true); }
        };

        vm.OpenAddWithEnvelopeRequested += async envelope =>
        {
            try
            {
                if (_mainWindow is null || _bridge is null) return;
                var dlg = new AddDownloadDialog(_bridge, vm.Settings, vm.Queues.ToList(), envelope.Payload.Url, null, interceptPayload: envelope.Payload);
                WireWindowIcon(dlg);
                var ok = await dlg.ShowDialog<bool>(_mainWindow);
                await _bridge.DismissCaptureSessionAsync(envelope.CaptureId);
                if (ok && dlg.ResultTask is not null && vm.Settings.AutoOpenTransferWindowManual)
                {
                    OpenOrFocusTransferPopup(dlg.ResultTask.Id);
                }
            }
            catch (Exception ex) { vm.ShowToast(ex.Message, isError: true); }
        };

        vm.OpenEditPropertiesRequested += async snapshot =>
        {
            try
            {
                if (_mainWindow is null || _bridge is null) return;
                var dlg = new AddDownloadDialog(_bridge, vm.Settings, vm.Queues.ToList(), snapshot.Url, null, editTarget: snapshot);
                WireWindowIcon(dlg);
                await dlg.ShowDialog<bool>(_mainWindow);
            }
            catch (Exception ex) { vm.ShowToast(ex.Message, isError: true); }
        };

        vm.OpenMediaDialogRequested += async initialUrl =>
        {
            try
            {
                if (_mainWindow is null || _bridge is null) return;
                var dlg = new MediaGrabberDialog(_bridge, vm.Settings, initialUrl);
                WireWindowIcon(dlg);
                var ok = await dlg.ShowDialog<bool>(_mainWindow);
                if (ok && dlg.ResultTask is not null && vm.Settings.AutoOpenTransferWindowManual)
                {
                    OpenOrFocusTransferPopup(dlg.ResultTask.Id);
                }
            }
            catch (Exception ex) { vm.ShowToast(ex.Message, isError: true); }
        };

        vm.OpenMediaWithPayloadRequested += async payload =>
        {
            try
            {
                if (_mainWindow is null || _bridge is null) return;
                var dlg = new MediaGrabberDialog(_bridge, vm.Settings, payload.PageUrl ?? payload.Url, payload);
                WireWindowIcon(dlg);
                var ok = await dlg.ShowDialog<bool>(_mainWindow);
                if (ok && dlg.ResultTask is not null && vm.Settings.AutoOpenTransferWindowManual)
                {
                    OpenOrFocusTransferPopup(dlg.ResultTask.Id);
                }
            }
            catch (Exception ex) { vm.ShowToast(ex.Message, isError: true); }
        };

        vm.OpenBatchDialogRequested += async () =>
        {
            try
            {
                if (_mainWindow is null || _bridge is null) return;
                var dlg = new BatchDownloadDialog(_bridge, vm.Settings, vm.Queues.ToList());
                WireWindowIcon(dlg);
                await dlg.ShowDialog<bool>(_mainWindow);
            }
            catch (Exception ex) { vm.ShowToast(ex.Message, isError: true); }
        };

        vm.OpenQueueDialogRequested += async () =>
        {
            try
            {
                if (_mainWindow is null || _bridge is null) return;
                var dlg = new QueueSchedulerDialog(_bridge);
                WireWindowIcon(dlg);
                await dlg.ShowDialog<bool>(_mainWindow);
                await vm.RefreshQueuesAsync();
            }
            catch (Exception ex) { vm.ShowToast(ex.Message, isError: true); }
        };

        vm.OpenSettingsDialogRequested += async () =>
        {
            try
            {
                if (_mainWindow is null || _bridge is null) return;
                var dlg = new SettingsDialog(_bridge, vm.Settings);
                WireWindowIcon(dlg);
                bool wantCheckUpdate = false;
                dlg.CheckUpdateRequested += () => wantCheckUpdate = true;
                await dlg.ShowDialog<bool>(_mainWindow);
                if (wantCheckUpdate)
                {
                    await vm.CheckUpdateManuallyAsync();
                }
            }
            catch (Exception ex) { vm.ShowToast(ex.Message, isError: true); }
        };

        vm.OpenUpdateDialogRequested += async () =>
        {
            try
            {
                if (_mainWindow is null || _bridge is null || vm.AvailableUpdate is null) return;
                var dlg = new UpdateDialog(_bridge, vm.AvailableUpdate);
                WireWindowIcon(dlg);
                dlg.VersionSkipped += () => vm.AvailableUpdate = null;
                dlg.InstallerLaunched += () =>
                {
                    if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime d)
                    {
                        Dispatcher.UIThread.Post(() => QuitApplication(d));
                    }
                };
                await dlg.ShowDialog<bool>(_mainWindow);
            }
            catch (Exception ex) { vm.ShowToast(ex.Message, isError: true); }
        };

        vm.OpenDeleteConfirmRequested += async targets =>
        {
            try
            {
                if (_mainWindow is null || targets.Count == 0) return;
                var dlg = new DeleteConfirmDialog(targets.Count, targets[0].FileName);
                WireWindowIcon(dlg);
                var confirmed = await dlg.ShowDialog<bool>(_mainWindow);
                if (confirmed)
                {
                    await vm.ExecuteDeleteTasksAsync(targets, dlg.DeleteFromDisk);
                }
            }
            catch (Exception ex) { vm.ShowToast(ex.Message, isError: true); }
        };

        vm.CopyTextToClipboardRequested += async text =>
        {
            try
            {
                if (_mainWindow?.Clipboard is { } clip)
                    await clip.SetTextAsync(text);
            }
            catch { }
        };

        vm.OpenTransferPopupRequested += OpenOrFocusTransferPopup;
        vm.ToggleMiniDropzoneRequested += ToggleMiniDropzone;
    }

    private void WireBridgeInterceptEvents()
    {
        if (_bridge is null || _mainVm is null) return;

        _bridge.InterceptReceived += envelope =>
        {
            if (!string.IsNullOrEmpty(envelope.QuickStartTaskId))
            {
                OpenOrFocusTransferPopup(envelope.QuickStartTaskId);
                return;
            }

            bool isClipboard = envelope.Source == "clipboard";
            if (isClipboard && !_mainVm.Settings.ClipboardPopupEnabled)
            {
                _mainVm.ShowClipboardBanner(envelope.Payload.Url, envelope.Payload.IsMediaStream == true);
                return;
            }

            if (_mainVm.Settings.StandaloneCaptureWindow)
            {
                OpenCaptureWindow(envelope);
            }
            else
            {
                RevealMainWindow();
                _mainVm.TriggerNonStandaloneCapture(envelope);
            }
        };

        _bridge.PowerCountdownReceived += pwr =>
        {
            if (!pwr.Cancelled && pwr.RemainingSeconds >= 58)
            {
                RevealMainWindow();
            }
        };
    }

    private PixelPoint ClampToPrimaryWorkingArea(int desiredX, int desiredY, int winWidth, int winHeight)
    {
        var screen = _mainWindow?.Screens?.Primary;
        if (screen is null)
            return new PixelPoint(Math.Max(24, desiredX), Math.Max(24, desiredY));
        var wa = screen.WorkingArea;
        int maxX = Math.Max(wa.X, wa.Right - winWidth - 16);
        int maxY = Math.Max(wa.Y, wa.Bottom - winHeight - 16);
        int x = Math.Clamp(desiredX, wa.X + 12, maxX);
        int y = Math.Clamp(desiredY, wa.Y + 12, maxY);
        return new PixelPoint(x, y);
    }

    private void OpenCaptureWindow(CapturedEventEnvelope envelope)
    {
        if (_bridge is null || _mainVm is null) return;

        var vm = new CaptureWindowViewModel(_bridge, envelope, _mainVm.Settings);
        var win = new CaptureWindow { DataContext = vm };
        WireWindowIcon(win);

        int offset = (_popupCascadeOffset++ % 6) * 28;
        win.WindowStartupLocation = WindowStartupLocation.Manual;
        win.Position = ClampToPrimaryWorkingArea(280 + offset, 120 + offset, 620, 560);

        vm.PromotedToTransfer += taskId =>
        {
            Dispatcher.UIThread.Post(() =>
            {
                var pos = win.Position;
                win.Close();
                OpenOrFocusTransferPopup(taskId, pos);
            });
        };
        vm.Dismissed += () => Dispatcher.UIThread.Post(win.Close);

        win.Show();
        win.Activate();
    }

    private void OpenOrFocusTransferPopup(string taskId) => OpenOrFocusTransferPopup(taskId, null);

    private void OpenOrFocusTransferPopup(string taskId, PixelPoint? preferredPos)
    {
        if (_bridge is null || _mainVm is null) return;

        if (_transferPopups.TryGetValue(taskId, out var existing))
        {
            if (existing.WindowState == WindowState.Minimized)
                existing.WindowState = WindowState.Normal;
            existing.Activate();
            return;
        }

        var vm = new TransferPopupViewModel(_bridge, taskId, _mainVm.Settings.AutoCloseTransferOnComplete);
        vm.OpenMainStudioRequested += RevealMainWindow;

        var win = new TransferPopupWindow();
        WireWindowIcon(win);
        win.AttachViewModel(vm);

        if (preferredPos is { } p)
        {
            win.WindowStartupLocation = WindowStartupLocation.Manual;
            win.Position = ClampToPrimaryWorkingArea(p.X, p.Y, 560, 420);
        }
        else
        {
            int offset = (_popupCascadeOffset++ % 6) * 28;
            win.WindowStartupLocation = WindowStartupLocation.Manual;
            win.Position = ClampToPrimaryWorkingArea(320 + offset, 140 + offset, 560, 420);
        }

        _transferPopups[taskId] = win;
        win.Closed += (_, _) => _transferPopups.Remove(taskId);
        win.Show();
        win.Activate();
    }

    private void ToggleMiniDropzone()
    {
        if (_miniDropzone is { IsVisible: true })
        {
            _miniDropzone.Hide();
            PersistMiniWidgetVisibility(false);
            return;
        }
        ShowMiniDropzone();
        PersistMiniWidgetVisibility(true);
    }

    private void PersistMiniWidgetVisibility(bool visible)
    {
        if (_bridge is null || _mainVm is null || StartupOptions.DemoShowcase) return;
        if (_mainVm.Settings.ShowMiniWidget == visible) return;
        var updated = _mainVm.Settings with { ShowMiniWidget = visible };
        _ = _bridge.UpdateSettingsAsync(updated);
    }

    private void ShowMiniDropzone()
    {
        if (_bridge is null) return;
        if (_miniDropzone is null)
        {
            var vm = new MiniDropzoneViewModel(_bridge);
            vm.HideRequested += () =>
            {
                _miniDropzone?.Hide();
                PersistMiniWidgetVisibility(false);
            };
            vm.OpenMainRequested += RevealMainWindow;

            _miniDropzone = new MiniDropzoneWindow { DataContext = vm };
            WireWindowIcon(_miniDropzone);
            _miniDropzone.Closing += (_, e) =>
            {
                if (!_isQuitting)
                {
                    e.Cancel = true;
                    _miniDropzone.Hide();
                    PersistMiniWidgetVisibility(false);
                }
            };
            _miniDropzone.WindowStartupLocation = WindowStartupLocation.Manual;
            var screen = _mainWindow?.Screens?.Primary;
            int rightX = screen is not null ? screen.WorkingArea.Right - 280 : 960;
            _miniDropzone.Position = ClampToPrimaryWorkingArea(rightX, 96, 250, 140);
        }
        _miniDropzone.Show();
        _miniDropzone.Activate();
    }

    private void SetupSystemTray(IClassicDesktopStyleApplicationLifetime desktop)
    {
        try
        {
            using var iconStream = AssetLoader.Open(new Uri("avares://MinDownloader/Assets/icon.ico"));
            _trayIcon = new TrayIcon
            {
                Icon = new WindowIcon(iconStream),
                ToolTipText = "Min Downloader — Native Crystal Studio",
                Menu = BuildTrayMenu(desktop),
                IsVisible = true
            };
            _trayIcon.Clicked += (_, _) => RevealMainWindow();
        }
        catch
        {
            _trayIcon = null;
        }
    }

    private void RebuildTrayMenu(IClassicDesktopStyleApplicationLifetime desktop)
    {
        if (_trayIcon is null) return;
        Dispatcher.UIThread.Post(() =>
        {
            if (_trayIcon is not null)
                _trayIcon.Menu = BuildTrayMenu(desktop);
        });
    }

    private NativeMenu BuildTrayMenu(IClassicDesktopStyleApplicationLifetime desktop)
    {
        var loc = LocalizationService.Instance;
        var menu = new NativeMenu();

        var openItem = new NativeMenuItem(loc["Tray.Open"]);
        openItem.Click += (_, _) => RevealMainWindow();
        menu.Add(openItem);

        menu.Add(new NativeMenuItemSeparator());

        var resumeAll = new NativeMenuItem(loc["Tray.ResumeAll"]);
        resumeAll.Click += (_, _) => { if (_mainVm is not null) _ = _mainVm.ResumeAllAsync(); };
        menu.Add(resumeAll);

        var pauseAll = new NativeMenuItem(loc["Tray.PauseAll"]);
        pauseAll.Click += (_, _) => { if (_mainVm is not null) _ = _mainVm.PauseAllAsync(); };
        menu.Add(pauseAll);

        var miniItem = new NativeMenuItem(loc["Tray.MiniDropzone"]);
        miniItem.Click += (_, _) => ToggleMiniDropzone();
        menu.Add(miniItem);

        var updItem = new NativeMenuItem(loc["Tray.CheckUpdate"]);
        updItem.Click += (_, _) =>
        {
            RevealMainWindow();
            if (_mainVm is not null) _ = _mainVm.CheckUpdateManuallyAsync();
        };
        menu.Add(updItem);

        menu.Add(new NativeMenuItemSeparator());

        var quitItem = new NativeMenuItem(loc["Tray.Quit"]);
        quitItem.Click += (_, _) => QuitApplication(desktop);
        menu.Add(quitItem);

        return menu;
    }

    private void OnMainWindowClosing(object? sender, WindowClosingEventArgs e)
    {
        if (_isQuitting) return;
        if (_mainVm is not null && _mainVm.Settings.CloseToTray && _trayIcon is not null && !StartupOptions.DemoShowcase)
        {
            e.Cancel = true;
            _mainWindow?.Hide();
            return;
        }

        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
        {
            QuitApplication(desktop);
        }
    }

    public void RevealMainWindow()
    {
        if (_mainWindow is null) return;
        _mainWindow.Show();
        if (_mainWindow.WindowState == WindowState.Minimized)
            _mainWindow.WindowState = WindowState.Normal;
        _mainWindow.Activate();
    }

    private void QuitApplication(IClassicDesktopStyleApplicationLifetime desktop)
    {
        if (_isQuitting) return;
        _isQuitting = true;
        CleanupAndShutdown();
        desktop.Shutdown(0);
    }

    private void CleanupAndShutdown()
    {
        if (_trayIcon is not null)
        {
            _trayIcon.IsVisible = false;
            _trayIcon.Dispose();
            _trayIcon = null;
        }
        if (_miniDropzone is not null)
        {
            if (_miniDropzone.DataContext is IDisposable disp) disp.Dispose();
            _miniDropzone.Close();
            _miniDropzone = null;
        }
        foreach (var popup in _transferPopups.Values.ToList()) popup.Close();
        ThemeService.Instance.DetachOsThemeListener();
        _bridge?.Shutdown();
        InstanceGuard?.Dispose();
    }

    private static void WireWindowIcon(Window win)
    {
        try
        {
            using var stream = AssetLoader.Open(new Uri("avares://MinDownloader/Assets/icon.ico"));
            win.Icon = new WindowIcon(stream);
        }
        catch { }
    }

    /// <summary>
    /// Populates realistic multi-segment telemetry ONLY when explicitly invoked with `--demo-showcase`.
    /// </summary>
    private static void InjectShowcaseTelemetry(MainStudioViewModel vm)
    {
        var now = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
        var segs1 = new List<SegmentSnapshot>();
        for (ushort i = 0; i < 12; i++)
        {
            ulong start = i * 500_000_000UL;
            ulong end = start + 499_999_999UL;
            string st = i < 4 ? "completed" : (i < 10 ? "downloading" : "idle");
            double frac = i < 4 ? 1.0 : (i == 4 ? 0.88 : i == 5 ? 0.74 : i == 6 ? 0.61 : i == 7 ? 0.49 : i == 8 ? 0.35 : i == 9 ? 0.14 : 0.0);
            segs1.Add(new SegmentSnapshot
            {
                Index = i,
                StartByte = start,
                CurrentByte = start + (ulong)(frac * 500_000_000UL),
                EndByte = end,
                SpeedBps = st == "downloading" ? (ulong)(14_000_000 - i * 400_000) : 0,
                State = st,
                WasSplit = i is 6 or 7
            });
        }

        var segs2 = new List<SegmentSnapshot>();
        for (ushort i = 0; i < 16; i++)
        {
            ulong start = i * 1_500_000_000UL;
            ulong end = start + 1_499_999_999UL;
            string st = i < 6 ? "completed" : (i < 12 ? "downloading" : "idle");
            double frac = i < 6 ? 1.0 : (i < 12 ? 0.52 : 0.0);
            segs2.Add(new SegmentSnapshot
            {
                Index = i,
                StartByte = start,
                CurrentByte = start + (ulong)(frac * 1_500_000_000UL),
                EndByte = end,
                SpeedBps = st == "downloading" ? 8_350_000UL : 0,
                State = st,
                WasSplit = false
            });
        }

        var tasks = new List<DownloadTaskSnapshot>
        {
            new()
            {
                Id = "demo-1",
                Url = "https://releases.ubuntu.com/26.04/ubuntu-26.04-desktop-amd64.iso",
                FileName = "ubuntu-26.04-desktop-amd64.iso",
                SaveDir = @"D:\Downloads\Programs",
                Category = "programs",
                TotalBytes = 6_227_702_579UL,
                DownloadedBytes = 4_259_748_564UL,
                SpeedBps = 86_402_662UL,
                EtaSeconds = 22,
                Resumable = true,
                Status = "downloading",
                ActiveConnections = 16,
                MaxConnections = 16,
                Segments = segs1,
                CreatedAtMs = now - 5000
            },
            new()
            {
                Id = "demo-2",
                Url = "https://cdn.epicgames.com/builds/unreal-engine-5.6-win64.zip",
                FileName = "unreal-engine-5.6-win64.zip",
                SaveDir = @"D:\Downloads\Compressed",
                Category = "compressed",
                TotalBytes = 25_984_552_140UL,
                DownloadedBytes = 12_337_293_926UL,
                SpeedBps = 52_428_800UL,
                EtaSeconds = 256,
                Resumable = true,
                Status = "downloading",
                ActiveConnections = 16,
                MaxConnections = 32,
                Segments = segs2,
                CreatedAtMs = now - 15000
            },
            new()
            {
                Id = "demo-3",
                Url = "https://media.dolby.com/streams/4K-Dolby-Demo-Stream.mp4",
                FileName = "4K-Dolby-Demo-Stream.mp4",
                SaveDir = @"D:\Downloads\Video",
                Category = "video",
                TotalBytes = 3_328_599_654UL,
                DownloadedBytes = 3_328_599_654UL,
                SpeedBps = 0,
                Resumable = true,
                Status = "completed",
                IsMediaStream = true,
                ChecksumAlgo = "sha256",
                ComputedChecksum = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                ChecksumVerified = true,
                CreatedAtMs = now - 60000
            },
            new()
            {
                Id = "demo-4",
                Url = "https://ccmdls.adobe.com/installers/Adobe-Photoshop-Beta-Setup.dmg",
                FileName = "Adobe-Photoshop-Beta-Setup.dmg",
                SaveDir = @"D:\Downloads\Programs",
                Category = "programs",
                TotalBytes = 3_006_477_107UL,
                DownloadedBytes = 1_010_827_264UL,
                SpeedBps = 0,
                Resumable = true,
                Status = "paused",
                ActiveConnections = 0,
                MaxConnections = 16,
                CreatedAtMs = now - 120000
            }
        };

        // Feed a smooth full-width 40-point speed curve
        double[] wave =
        [
            48, 54, 58, 63, 61, 69, 75, 79, 84, 82,
            88, 94, 98, 102, 105, 110, 108, 114, 118, 121,
            119, 124, 129, 134, 131, 136, 141, 138, 144, 149,
            152, 148, 155, 161, 158, 164, 156, 149, 141, 132.4
        ];
        foreach (var mb in wave)
        {
            vm.ApplyTelemetryFrame(new TelemetryFrame
            {
                TimestampMs = now,
                TotalDownloadSpeedBps = (ulong)(mb * 1024 * 1024),
                ActiveTaskCount = 2,
                Tasks = tasks
            });
        }
        vm.PeakSpeedBps = (ulong)(185.0 * 1024 * 1024);
        vm.RpcRunning = true;
        vm.RpcPortDisplay = ":46890";
        vm.SelectTask(vm.GetTaskById("demo-1"));
    }

    private async Task CaptureRedesignedDialogsAsync(string outDir, string themeTag)
    {
        if (_bridge is null || _mainVm is null) return;
        Directory.CreateDirectory(outDir);

        static async Task RenderWinAsync(Window win, string filePath)
        {
            win.Show();
            await Task.Delay(320);
            await Dispatcher.UIThread.InvokeAsync(() =>
            {
                double scale = 1.5;
                int pw = Math.Max(1, (int)Math.Round(win.Bounds.Width * scale));
                int ph = Math.Max(1, (int)Math.Round(win.Bounds.Height * scale));
                using var rtb = new Avalonia.Media.Imaging.RenderTargetBitmap(
                    new PixelSize(pw, ph),
                    new Vector(96 * scale, 96 * scale));
                rtb.Render(win);
                rtb.Save(filePath);
            });
            win.Close();
        }

        // 1. AddDownloadDialog
        var addDlg = new AddDownloadDialog(_bridge, _mainVm.Settings, _mainVm.Queues.ToList());
        addDlg.ApplyShowcasePreview();
        await RenderWinAsync(addDlg, Path.Combine(outDir, $"dialog-add-{themeTag}.png"));

        // 2. MediaGrabberDialog
        var mediaDlg = new MediaGrabberDialog(_bridge, _mainVm.Settings);
        mediaDlg.ApplyShowcasePreview();
        await RenderWinAsync(mediaDlg, Path.Combine(outDir, $"dialog-media-{themeTag}.png"));

        // 3. SettingsDialog (System & UI page)
        var settingsDlg = new SettingsDialog(_bridge, _mainVm.Settings);
        settingsDlg.SelectPage("system");
        await RenderWinAsync(settingsDlg, Path.Combine(outDir, $"dialog-settings-{themeTag}.png"));

        // 4. CaptureWindow
        var capEnv = new CapturedEventEnvelope
        {
            CaptureId = "demo-cap",
            Source = "extension",
            Payload = new ExtensionInterceptPayload { Url = "https://cdn.epicgames.com/builds/unreal-engine-5.6-win64.zip" }
        };
        var capVm = new CaptureWindowViewModel(_bridge, capEnv, _mainVm.Settings, autoProbe: false);
        capVm.ApplyShowcasePreview();
        var capWin = new CaptureWindow { DataContext = capVm };
        await RenderWinAsync(capWin, Path.Combine(outDir, $"dialog-capture-{themeTag}.png"));

        // 5. TransferPopupWindow
        var demoSnap = _mainVm.GetTaskById("demo-1")?.Snapshot;
        if (demoSnap is not null)
        {
            var tpVm = new TransferPopupViewModel(_bridge, demoSnap.Id, false);
            tpVm.ApplyShowcaseSnapshot(demoSnap);
            var tpWin = new TransferPopupWindow();
            tpWin.AttachViewModel(tpVm);
            await RenderWinAsync(tpWin, Path.Combine(outDir, $"dialog-transfer-{themeTag}.png"));
        }
    }
}
