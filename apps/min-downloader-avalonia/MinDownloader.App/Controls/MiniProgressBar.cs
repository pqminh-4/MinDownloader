using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;
using Avalonia.Styling;

namespace MinDownloader.App.Controls;

/// <summary>
/// Razor-sharp left-aligned mini progress bar for Segment Matrix tiles (zero Fluent ProgressBar MinWidth quirk).
/// </summary>
public sealed class MiniProgressBar : ThemeAwareControl
{
    public static readonly StyledProperty<double> PercentProperty =
        AvaloniaProperty.Register<MiniProgressBar, double>(nameof(Percent), 0.0);

    public static readonly StyledProperty<IBrush?> FillProperty =
        AvaloniaProperty.Register<MiniProgressBar, IBrush?>(nameof(Fill));

    public double Percent
    {
        get => GetValue(PercentProperty);
        set => SetValue(PercentProperty, value);
    }

    public IBrush? Fill
    {
        get => GetValue(FillProperty);
        set => SetValue(FillProperty, value);
    }

    static MiniProgressBar()
    {
        AffectsRender<MiniProgressBar>(PercentProperty, FillProperty);
    }

    public override void Render(DrawingContext context)
    {
        var w = Bounds.Width;
        var h = Bounds.Height;
        if (w <= 0 || h <= 0) return;

        bool isDark = IsDarkTheme;
        double r = h / 2.0;
        var track = new SolidColorBrush(isDark ? Color.Parse("#222C42") : Color.Parse("#DFE7F3"));
        context.DrawRectangle(track, null, new Rect(0, 0, w, h), r, r);

        double frac = Math.Clamp(Percent / 100.0, 0.0, 1.0);
        if (frac > 0.005)
        {
            double fw = Math.Max(h, w * frac);
            context.DrawRectangle(Fill ?? Brushes.DodgerBlue, null, new Rect(0, 0, Math.Min(w, fw), h), r, r);
        }
    }
}
