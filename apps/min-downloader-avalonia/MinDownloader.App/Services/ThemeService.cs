using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Platform;
using Avalonia.Styling;
using Avalonia.Threading;
using MinDownloader.App.Utils;

namespace MinDownloader.App.Services;

/// <summary>
/// Manages Crystal Frost Light / Obsidian Frost Dark theme variants with OS-aware 1-click flipping
/// and live Windows OS light/dark theme change tracking via Avalonia PlatformSettings.
/// </summary>
public sealed class ThemeService
{
    public static ThemeService Instance { get; } = new();

    private IPlatformSettings? _platformSettings;

    public string ThemeSetting { get; private set; } = "system";
    public bool IsDarkEffective { get; private set; }

    public event Action<bool>? ThemeChanged;

    public void EnsureOsThemeListener()
    {
        if (_platformSettings is not null) return;
        if (Application.Current?.PlatformSettings is { } ps)
        {
            _platformSettings = ps;
            _platformSettings.ColorValuesChanged += OnPlatformColorValuesChanged;
        }
    }

    public void DetachOsThemeListener()
    {
        if (_platformSettings is null) return;
        _platformSettings.ColorValuesChanged -= OnPlatformColorValuesChanged;
        _platformSettings = null;
    }

    private void OnPlatformColorValuesChanged(object? sender, PlatformColorValues e)
    {
        if (ThemeSetting != "system") return;
        Dispatcher.UIThread.Post(() => ApplyTheme("system"));
    }

    public void ApplyTheme(string themeSetting)
    {
        EnsureOsThemeListener();

        ThemeSetting = themeSetting switch
        {
            "dark" => "dark",
            "light" => "light",
            _ => "system"
        };

        bool osDark = WindowsShellInterop.IsOsDarkMode();
        IsDarkEffective = ThemeSetting switch
        {
            "dark" => true,
            "light" => false,
            _ => osDark
        };

        if (Application.Current is { } app)
        {
            var targetVariant = IsDarkEffective ? ThemeVariant.Dark : ThemeVariant.Light;
            app.RequestedThemeVariant = targetVariant;
            if (app.ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
            {
                foreach (var win in desktop.Windows)
                {
                    win.RequestedThemeVariant = targetVariant;
                    WindowsShellInterop.ApplyWindowDwmStyle(win, IsDarkEffective);
                }
            }
        }

        ThemeChanged?.Invoke(IsDarkEffective);
    }

    /// <summary>
    /// Computes the guaranteed 1-click flipped theme mode ("light" or "dark").
    /// </summary>
    public string ComputeNextOneClickTheme()
    {
        bool osDark = WindowsShellInterop.IsOsDarkMode();
        return Formatters.ResolveOneClickNextTheme(ThemeSetting, osDark);
    }
}
