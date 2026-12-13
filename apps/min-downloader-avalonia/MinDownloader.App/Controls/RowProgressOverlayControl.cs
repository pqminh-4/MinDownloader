using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;
using Avalonia.Styling;
using Avalonia.Threading;

namespace MinDownloader.App.Controls;

/// <summary>
/// Concept B's signature Row-Wash Progress Aura + Luminous Bottom Edge Rail rendered directly via Skia GPU.
/// Fills behind a Crystal Frost download card:
/// - Smooth translucent left-to-right progress wash with a crisp luminous frontier edge
/// - Razor-sharp glowing 3.2px bottom-edge progress rail
/// - Animated indeterminate sheen during Probing / FFmpeg Merging / Checksum Verifying
/// </summary>
public sealed class RowProgressOverlayControl : ThemeAwareControl
{
    public static readonly StyledProperty<double> ProgressProperty =
        AvaloniaProperty.Register<RowProgressOverlayControl, double>(nameof(Progress), 0.0);

    public static readonly StyledProperty<string> StatusProperty =
        AvaloniaProperty.Register<RowProgressOverlayControl, string>(nameof(Status), "queued");

    public static readonly StyledProperty<bool> IsIndeterminateProperty =
        AvaloniaProperty.Register<RowProgressOverlayControl, bool>(nameof(IsIndeterminate), false);

    public double Progress
    {
        get => GetValue(ProgressProperty);
        set => SetValue(ProgressProperty, value);
    }

    public string Status
    {
        get => GetValue(StatusProperty);
        set => SetValue(StatusProperty, value);
    }

    public bool IsIndeterminate
    {
        get => GetValue(IsIndeterminateProperty);
        set => SetValue(IsIndeterminateProperty, value);
    }

    private DispatcherTimer? _animTimer;
    private double _phase;

    static RowProgressOverlayControl()
    {
        AffectsRender<RowProgressOverlayControl>(ProgressProperty, StatusProperty, IsIndeterminateProperty);
        IsIndeterminateProperty.Changed.AddClassHandler<RowProgressOverlayControl>((c, _) => c.SyncAnimationTimer());
        StatusProperty.Changed.AddClassHandler<RowProgressOverlayControl>((c, _) => c.SyncAnimationTimer());
    }

    public RowProgressOverlayControl()
    {
        IsHitTestVisible = false;
    }

    protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
    {
        base.OnAttachedToVisualTree(e);
        SyncAnimationTimer();
    }

    protected override void OnDetachedFromVisualTree(VisualTreeAttachmentEventArgs e)
    {
        base.OnDetachedFromVisualTree(e);
        StopTimer();
    }

    private bool ShouldAnimate()
    {
        return IsIndeterminate || Status is "probing" or "merging_media" or "verifying_checksum";
    }

    private void SyncAnimationTimer()
    {
        if (VisualRoot is not null && ShouldAnimate())
        {
            if (_animTimer is null)
            {
                _animTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(32) };
                _animTimer.Tick += (_, _) =>
                {
                    _phase = (_phase + 0.028) % 1.0;
                    InvalidateVisual();
                };
            }
            if (!_animTimer.IsEnabled) _animTimer.Start();
        }
        else
        {
            StopTimer();
        }
    }

    private void StopTimer()
    {
        if (_animTimer is not null)
        {
            _animTimer.Stop();
            _animTimer = null;
        }
    }

    public override void Render(DrawingContext context)
    {
        var w = Bounds.Width;
        var h = Bounds.Height;
        if (w <= 1 || h <= 1) return;

        bool isDark = IsDarkTheme;
        string st = (Status ?? "queued").ToLowerInvariant();
        double ratio = Math.Clamp(Progress, 0.0, 1.0);

        // Select semantic aura + rail palette
        (Color washStart, Color washEnd, Color frontier, Color railStart, Color railEnd) = st switch
        {
            "completed" => isDark
                ? (Color.FromArgb(10, 16, 185, 129), Color.FromArgb(30, 16, 185, 129), Color.FromArgb(80, 52, 211, 153), Color.Parse("#059669"), Color.Parse("#34D399"))
                : (Color.FromArgb(8, 16, 185, 129), Color.FromArgb(24, 16, 185, 129), Color.FromArgb(65, 5, 150, 105), Color.Parse("#059669"), Color.Parse("#10B981")),
            "paused" => isDark
                ? (Color.FromArgb(12, 245, 158, 11), Color.FromArgb(36, 245, 158, 11), Color.FromArgb(130, 251, 191, 36), Color.Parse("#D97706"), Color.Parse("#FBBF24"))
                : (Color.FromArgb(10, 245, 158, 11), Color.FromArgb(28, 245, 158, 11), Color.FromArgb(110, 217, 119, 6), Color.Parse("#D97706"), Color.Parse("#F59E0B")),
            "failed" => isDark
                ? (Color.FromArgb(14, 239, 68, 68), Color.FromArgb(40, 239, 68, 68), Color.FromArgb(140, 248, 113, 113), Color.Parse("#DC2626"), Color.Parse("#F87171"))
                : (Color.FromArgb(10, 239, 68, 68), Color.FromArgb(28, 239, 68, 68), Color.FromArgb(115, 220, 38, 38), Color.Parse("#DC2626"), Color.Parse("#EF4444")),
            "merging_media" or "verifying_checksum" => isDark
                ? (Color.FromArgb(14, 139, 92, 246), Color.FromArgb(42, 139, 92, 246), Color.FromArgb(150, 167, 139, 250), Color.Parse("#7C3AED"), Color.Parse("#A78BFA"))
                : (Color.FromArgb(10, 124, 58, 237), Color.FromArgb(30, 124, 58, 237), Color.FromArgb(120, 124, 58, 237), Color.Parse("#7C3AED"), Color.Parse("#8B5CF6")),
            _ => isDark
                // Concept B Luminous Sapphire-to-Cyan Aura (Dark)
                ? (Color.FromArgb(16, 37, 99, 235), Color.FromArgb(54, 14, 165, 233), Color.FromArgb(165, 56, 189, 248), Color.Parse("#2563EB"), Color.Parse("#38BDF8"))
                // Crystal Frost Translucent Ice-Blue Aura (Light)
                : (Color.FromArgb(11, 37, 99, 235), Color.FromArgb(34, 14, 165, 233), Color.FromArgb(115, 37, 99, 235), Color.Parse("#2563EB"), Color.Parse("#0EA5E9"))
        };

        const double railHeight = 3.2;

        // Indeterminate animated sheen mode
        if (ShouldAnimate() && ratio <= 0.01)
        {
            double bandW = w * 0.38;
            double startX = -bandW + _phase * (w + bandW);
            var sheenBrush = new LinearGradientBrush
            {
                StartPoint = new RelativePoint(0, 0.5, RelativeUnit.Relative),
                EndPoint = new RelativePoint(1, 0.5, RelativeUnit.Relative),
                GradientStops =
                [
                    new GradientStop(Color.FromArgb(0, washEnd.R, washEnd.G, washEnd.B), 0),
                    new GradientStop(washEnd, 0.5),
                    new GradientStop(Color.FromArgb(0, washEnd.R, washEnd.G, washEnd.B), 1)
                ]
            };
            context.DrawRectangle(sheenBrush, null, new Rect(startX, 0, bandW, h));

            var railSheen = new LinearGradientBrush
            {
                StartPoint = new RelativePoint(0, 0.5, RelativeUnit.Relative),
                EndPoint = new RelativePoint(1, 0.5, RelativeUnit.Relative),
                GradientStops =
                [
                    new GradientStop(Color.FromArgb(0, railStart.R, railStart.G, railStart.B), 0),
                    new GradientStop(railEnd, 0.5),
                    new GradientStop(Color.FromArgb(0, railEnd.R, railEnd.G, railEnd.B), 1)
                ]
            };
            context.DrawRectangle(railSheen, null, new Rect(startX, h - railHeight, bandW, railHeight));
            return;
        }

        if (ratio <= 0.001) return;

        double fillW = Math.Clamp(w * ratio, 0, w);

        // 1. Translucent Row-Wash Progress Aura (Concept B signature)
        var washBrush = new LinearGradientBrush
        {
            StartPoint = new RelativePoint(0, 0.5, RelativeUnit.Relative),
            EndPoint = new RelativePoint(1, 0.5, RelativeUnit.Relative),
            GradientStops =
            [
                new GradientStop(washStart, 0.0),
                new GradientStop(Color.FromArgb((byte)(washEnd.A * 0.65), washEnd.R, washEnd.G, washEnd.B), 0.72),
                new GradientStop(washEnd, 1.0)
            ]
        };
        context.DrawRectangle(washBrush, null, new Rect(0, 0, fillW, h));

        // 2. Subtle vertical luminous leading frontier hairline (only while incomplete)
        if (ratio < 0.999 && fillW > 3)
        {
            var frontierBrush = new LinearGradientBrush
            {
                StartPoint = new RelativePoint(0.5, 0, RelativeUnit.Relative),
                EndPoint = new RelativePoint(0.5, 1, RelativeUnit.Relative),
                GradientStops =
                [
                    new GradientStop(Color.FromArgb((byte)(frontier.A * 0.35), frontier.R, frontier.G, frontier.B), 0),
                    new GradientStop(frontier, 0.75),
                    new GradientStop(railEnd, 1.0)
                ]
            };
            context.DrawRectangle(frontierBrush, null, new Rect(fillW - 1.25, 0, 1.25, h));
        }

        // 3. Subtle bottom track groove
        var trackColor = isDark ? Color.FromArgb(32, 255, 255, 255) : Color.FromArgb(18, 15, 23, 42);
        context.DrawRectangle(new SolidColorBrush(trackColor), null, new Rect(0, h - railHeight, w, railHeight));

        // 4. Razor-sharp Luminous Bottom Edge Progress Rail
        var railBrush = new LinearGradientBrush
        {
            StartPoint = new RelativePoint(0, 0.5, RelativeUnit.Relative),
            EndPoint = new RelativePoint(1, 0.5, RelativeUnit.Relative),
            GradientStops =
            [
                new GradientStop(railStart, 0.0),
                new GradientStop(railEnd, 1.0)
            ]
        };
        context.DrawRectangle(railBrush, null, new Rect(0, h - railHeight, fillW, railHeight));

        // 5. Soft glow halo right above the luminous bottom rail edge (gives true Concept B depth)
        if (st is "downloading" or "completed" or "merging_media")
        {
            var glowHeight = isDark ? 10.0 : 7.0;
            byte glowAlpha = isDark ? (byte)55 : (byte)28;
            var glowBrush = new LinearGradientBrush
            {
                StartPoint = new RelativePoint(0.5, 1, RelativeUnit.Relative),
                EndPoint = new RelativePoint(0.5, 0, RelativeUnit.Relative),
                GradientStops =
                [
                    new GradientStop(Color.FromArgb(glowAlpha, railEnd.R, railEnd.G, railEnd.B), 0),
                    new GradientStop(Color.FromArgb(0, railEnd.R, railEnd.G, railEnd.B), 1)
                ]
            };
            context.DrawRectangle(glowBrush, null, new Rect(0, h - railHeight - glowHeight, fillW, glowHeight));
        }
    }
}
