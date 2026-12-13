using System.Runtime.InteropServices;
using Avalonia.Controls;
using Microsoft.Win32;

namespace MinDownloader.App.Services;

public enum TaskbarProgressState
{
    NoProgress = 0,
    Indeterminate = 1,
    Normal = 2,
    Error = 4,
    Paused = 8
}

/// <summary>
/// Native Windows 10/11 desktop integration:
/// - `ITaskbarList3` per-window taskbar progress indicator
/// - `DwmSetWindowAttribute` immersive dark mode frame + Win11 rounded corner preference
/// - OS Light/Dark theme detection via HKCU Personalize\AppsUseLightTheme
/// - Single-instance Mutex + Cross-process activation Event
/// </summary>
public static class WindowsShellInterop
{
    private const int DWMWA_USE_IMMERSIVE_DARK_MODE = 20;
    private const int DWMWA_WINDOW_CORNER_PREFERENCE = 33;
    private const int DWMWCP_ROUND = 2;
    private const uint ASFW_ANY = 0xFFFFFFFF;

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(IntPtr hwnd, int attr, ref int attrValue, int attrSize);

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    public static extern bool AllowSetForegroundWindow(uint dwProcessId);

    public static void AllowAnyForegroundActivation()
    {
        if (!OperatingSystem.IsWindows()) return;
        try { _ = AllowSetForegroundWindow(ASFW_ANY); } catch { }
    }

    [ComImport]
    [Guid("EA1AFB91-9E28-4B86-90E9-9E9F8A5EEFAF")]
    [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface ITaskbarList3
    {
        void HrInit();
        void AddTab(IntPtr hwnd);
        void DeleteTab(IntPtr hwnd);
        void ActivateTab(IntPtr hwnd);
        void SetActiveAlt(IntPtr hwnd);
        void MarkFullscreenWindow(IntPtr hwnd, [MarshalAs(UnmanagedType.Bool)] bool fFullscreen);
        void SetProgressValue(IntPtr hwnd, ulong ullCompleted, ulong ullTotal);
        void SetProgressState(IntPtr hwnd, TaskbarProgressState tbpFlags);
    }

    [ComImport]
    [Guid("56FDF344-FD6D-11D0-958A-006097C9A090")]
    [ClassInterface(ClassInterfaceType.None)]
    private class TaskbarListClass;

    private static ITaskbarList3? _taskbar;
    private static bool _taskbarFailed;

    private static ITaskbarList3? GetTaskbar()
    {
        if (!OperatingSystem.IsWindows() || _taskbarFailed) return null;
        if (_taskbar is not null) return _taskbar;
        try
        {
            var inst = (ITaskbarList3)new TaskbarListClass();
            inst.HrInit();
            _taskbar = inst;
            return _taskbar;
        }
        catch
        {
            _taskbarFailed = true;
            return null;
        }
    }

    public static bool IsOsDarkMode()
    {
        if (!OperatingSystem.IsWindows()) return false;
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(
                @"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
            var val = key?.GetValue("AppsUseLightTheme");
            if (val is int i) return i == 0;
        }
        catch
        {
            // Default to Light if unavailable
        }
        return false;
    }

    public static void ApplyWindowDwmStyle(Window window, bool isDark, bool roundedCorners = true)
    {
        if (!OperatingSystem.IsWindows()) return;
        try
        {
            var handle = window.TryGetPlatformHandle()?.Handle ?? IntPtr.Zero;
            if (handle == IntPtr.Zero) return;

            int darkFlag = isDark ? 1 : 0;
            _ = DwmSetWindowAttribute(handle, DWMWA_USE_IMMERSIVE_DARK_MODE, ref darkFlag, sizeof(int));

            if (roundedCorners)
            {
                int pref = DWMWCP_ROUND;
                _ = DwmSetWindowAttribute(handle, DWMWA_WINDOW_CORNER_PREFERENCE, ref pref, sizeof(int));
            }
        }
        catch
        {
            // Non-critical on older Windows builds
        }
    }

    public static void SetTaskbarProgress(Window window, TaskbarProgressState state, ulong completed = 0, ulong total = 100)
    {
        if (!OperatingSystem.IsWindows()) return;
        try
        {
            var tb = GetTaskbar();
            if (tb is null) return;
            var hwnd = window.TryGetPlatformHandle()?.Handle ?? IntPtr.Zero;
            if (hwnd == IntPtr.Zero) return;

            tb.SetProgressState(hwnd, state);
            if (state is TaskbarProgressState.Normal or TaskbarProgressState.Paused or TaskbarProgressState.Error)
            {
                tb.SetProgressValue(hwnd, Math.Min(completed, Math.Max(1UL, total)), Math.Max(1UL, total));
            }
        }
        catch
        {
            // Ignore taskbar errors when window handle is closing
        }
    }
}

public sealed class SingleInstanceManager : IDisposable
{
    // Unified names shared with min-core / legacy Tauri shell so two shells cannot run concurrently
    private const string MutexName = @"Local\MinDownloader_SingleInstance_v1";
    private const string EventName = @"Local\MinDownloader_ActivateMain_v1";

    private Mutex? _mutex;
    private EventWaitHandle? _activateEvent;
    private CancellationTokenSource? _cts;
    private Task? _listenerTask;
    private bool _ownsInstance;
    private int _disposed;

    public bool TryAcquire(bool suppressActivationIfAlreadyRunning)
    {
        _mutex = new Mutex(initiallyOwned: true, MutexName, out bool createdNew);
        _ownsInstance = createdNew;
        if (!createdNew)
        {
            if (!suppressActivationIfAlreadyRunning)
            {
                try
                {
                    WindowsShellInterop.AllowAnyForegroundActivation();
                    using var ev = EventWaitHandle.OpenExisting(EventName);
                    ev.Set();
                }
                catch
                {
                    // Existing instance hasn't registered listener yet
                }
            }
            return false;
        }

        _activateEvent = new EventWaitHandle(false, EventResetMode.AutoReset, EventName);
        return true;
    }

    public void StartListening(Action onActivateRequested)
    {
        if (!_ownsInstance || _activateEvent is null || Volatile.Read(ref _disposed) != 0) return;
        _cts = new CancellationTokenSource();
        var token = _cts.Token;
        var ev = _activateEvent;

        _listenerTask = Task.Run(() =>
        {
            var handles = new WaitHandle[] { ev, token.WaitHandle };
            try
            {
                while (!token.IsCancellationRequested)
                {
                    int idx = WaitHandle.WaitAny(handles);
                    if (idx == 0)
                    {
                        onActivateRequested();
                    }
                    else
                    {
                        break;
                    }
                }
            }
            catch (ObjectDisposedException)
            {
                // Graceful shutdown
            }
        });
    }

    public void Dispose()
    {
        if (Interlocked.Exchange(ref _disposed, 1) != 0) return;
        try { _cts?.Cancel(); } catch { }
        try { _listenerTask?.Wait(TimeSpan.FromSeconds(1)); } catch { }
        _cts?.Dispose();
        _activateEvent?.Dispose();
        if (_ownsInstance)
        {
            try { _mutex?.ReleaseMutex(); } catch { }
        }
        _mutex?.Dispose();
    }
}
