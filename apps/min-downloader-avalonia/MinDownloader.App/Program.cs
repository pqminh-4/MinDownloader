using Avalonia;
using MinDownloader.App.Services;

namespace MinDownloader.App;

internal static class Program
{
    [STAThread]
    public static void Main(string[] args)
    {
        var opts = ParseLaunchArgs(args);
        App.StartupOptions = opts;

        // Enforce single-instance unless running an isolated visual showcase check
        if (!opts.DemoShowcase)
        {
            var guard = new SingleInstanceManager();
            if (!guard.TryAcquire(suppressActivationIfAlreadyRunning: opts.Autostart || opts.ForceMinimized))
            {
                guard.Dispose();
                return;
            }
            App.InstanceGuard = guard;
        }

        BuildAvaloniaApp().StartWithClassicDesktopLifetime(args);
    }

    public static LaunchOptions ParseLaunchArgs(string[] args)
    {
        bool autostart = false;
        bool minimized = false;
        bool demo = false;
        string? themeOverride = null;
        string? capturePath = null;
        string? captureDialogsDir = null;

        foreach (var raw in args)
        {
            var trimmed = raw.Trim();
            var a = trimmed.ToLowerInvariant();
            if (a is "--autostart" or "/autostart") autostart = true;
            else if (a is "--minimized" or "--hidden" or "/minimized" or "/hidden") minimized = true;
            else if (a == "--demo-showcase") demo = true;
            else if (a == "--theme=light") themeOverride = "light";
            else if (a == "--theme=dark") themeOverride = "dark";
            else if (a.StartsWith("--capture-screenshot=")) capturePath = trimmed["--capture-screenshot=".Length..].Trim('"');
            else if (a.StartsWith("--capture-dialogs=")) captureDialogsDir = trimmed["--capture-dialogs=".Length..].Trim('"');
        }

        return new LaunchOptions(autostart, minimized, demo, themeOverride, capturePath, captureDialogsDir);
    }

    public static AppBuilder BuildAvaloniaApp()
        => AppBuilder.Configure<App>()
            .UsePlatformDetect()
            .WithInterFont()
            .LogToTrace();
}
