using Avalonia;
using Avalonia.Controls;
using Avalonia.Styling;
using Avalonia.Threading;
using MinDownloader.App.Services;

namespace MinDownloader.App.Controls;

/// <summary>
/// Base class for custom Skia-rendered controls that adapt colors to Crystal Frost Light / Obsidian Dark.
/// Guarantees immediate visual invalidation whenever Avalonia's theme variant or ThemeService flips at runtime.
/// </summary>
public abstract class ThemeAwareControl : Control
{
    protected bool IsDarkTheme =>
        Application.Current is not null
            ? ThemeService.Instance.IsDarkEffective
            : ActualThemeVariant == ThemeVariant.Dark;

    protected ThemeAwareControl()
    {
        ActualThemeVariantChanged += OnActualThemeVariantChanged;
    }

    protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
    {
        base.OnAttachedToVisualTree(e);
        ThemeService.Instance.ThemeChanged += OnServiceThemeChanged;
        InvalidateVisual();
    }

    protected override void OnDetachedFromVisualTree(VisualTreeAttachmentEventArgs e)
    {
        ThemeService.Instance.ThemeChanged -= OnServiceThemeChanged;
        base.OnDetachedFromVisualTree(e);
    }

    private void OnActualThemeVariantChanged(object? sender, EventArgs e)
    {
        InvalidateVisual();
    }

    private void OnServiceThemeChanged(bool _)
    {
        Dispatcher.UIThread.Post(InvalidateVisual, DispatcherPriority.Render);
    }
}
