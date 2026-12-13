using System.Globalization;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;
using Avalonia.Styling;
using MinDownloader.App.Utils;

namespace MinDownloader.App.Controls;

/// <summary>
/// Concept A's Circular 210° Speedometer Arc rendered directly via Skia DrawingContext.
/// Features unclipped horseshoe geometry, sapphire→cyan→emerald gradient sweep,
/// leading luminous tip dot, and crisp centered tabular speed readout.
/// </summary>
public sealed class SpeedometerArcControl : ThemeAwareControl
{
    public static readonly StyledProperty<ulong> SpeedBpsProperty =
        AvaloniaProperty.Register<SpeedometerArcControl, ulong>(nameof(SpeedBps), 0UL);

    public static readonly StyledProperty<ulong> PeakBpsProperty =
        AvaloniaProperty.Register<SpeedometerArcControl, ulong>(nameof(PeakBps), 0UL);

    public static readonly StyledProperty<string> LanguageProperty =
        AvaloniaProperty.Register<SpeedometerArcControl, string>(nameof(Language), "vi");

    public ulong SpeedBps
    {
        get => GetValue(SpeedBpsProperty);
        set => SetValue(SpeedBpsProperty, value);
    }

    public ulong PeakBps
    {
        get => GetValue(PeakBpsProperty);
        set => SetValue(PeakBpsProperty, value);
    }

    public string Language
    {
        get => GetValue(LanguageProperty);
        set => SetValue(LanguageProperty, value);
    }

    static SpeedometerArcControl()
    {
        AffectsRender<SpeedometerArcControl>(SpeedBpsProperty, PeakBpsProperty, LanguageProperty);
    }

    public SpeedometerArcControl()
    {
        Width = 210;
        Height = 148;
    }

    public override void Render(DrawingContext context)
    {
        var w = Bounds.Width;
        var h = Bounds.Height;
        if (w <= 20 || h <= 20) return;

        bool isDark = IsDarkTheme;
        double cx = w / 2.0;
        double cy = h * 0.62;
        double radius = Math.Min(w * 0.37, h * 0.50);
        double strokeW = 11.5;

        // 210° arc from 165° (lower-left) clockwise across top (270°) to 375°/15° (lower-right)
        const double startDeg = 165.0;
        const double totalSweepDeg = 210.0;

        var trackColor = isDark ? Color.Parse("#1F2940") : Color.Parse("#E6EEF8");
        DrawArc(context, cx, cy, radius, startDeg, totalSweepDeg, new SolidColorBrush(trackColor), strokeW);

        // Compute normalized fill fraction against adaptive ceiling (min 20 MB/s or 1.25x session peak)
        double ceiling = Math.Max(20.0 * 1024 * 1024, PeakBps * 1.25);
        double fraction = SpeedBps == 0 ? 0.0 : Math.Clamp(SpeedBps / ceiling, 0.04, 1.0);

        if (fraction > 0.001)
        {
            double sweepDeg = totalSweepDeg * fraction;
            var arcGrad = new LinearGradientBrush
            {
                StartPoint = new RelativePoint(0, 0.8, RelativeUnit.Relative),
                EndPoint = new RelativePoint(1, 0.2, RelativeUnit.Relative),
                GradientStops =
                [
                    new GradientStop(Color.Parse("#2563EB"), 0.0),
                    new GradientStop(Color.Parse("#0EA5E9"), 0.55),
                    new GradientStop(Color.Parse("#10B981"), 1.0)
                ]
            };

            // Subtle ambient glow under active arc
            var glowColor = isDark ? Color.FromArgb(60, 14, 165, 233) : Color.FromArgb(35, 37, 99, 235);
            DrawArc(context, cx, cy, radius, startDeg, sweepDeg, new SolidColorBrush(glowColor), strokeW + 7.0);

            // Main crisp gradient sweep
            DrawArc(context, cx, cy, radius, startDeg, sweepDeg, arcGrad, strokeW);

            // Luminous head dot at the tip of the sweep
            double tipRad = (startDeg + sweepDeg) * Math.PI / 180.0;
            var tipPt = new Point(cx + radius * Math.Cos(tipRad), cy + radius * Math.Sin(tipRad));
            context.DrawEllipse(Brushes.White, new Pen(new SolidColorBrush(Color.Parse("#0EA5E9")), 2.0), tipPt, 4.0, 4.0);
        }

        // Center crisp tabular readout
        var (numText, unitText) = Formatters.FormatSpeedParts(SpeedBps, Language);
        var primaryBrush = new SolidColorBrush(isDark ? Color.Parse("#F8FAFC") : Color.Parse("#0F172A"));
        var mutedBrush = new SolidColorBrush(isDark ? Color.Parse("#7E90AE") : Color.Parse("#64748B"));

        var numFormatted = new FormattedText(
            numText,
            CultureInfo.InvariantCulture,
            FlowDirection.LeftToRight,
            new Typeface("Cascadia Mono, Segoe UI Variable Display, Segoe UI", FontStyle.Normal, FontWeight.Bold),
            27,
            primaryBrush);

        var unitFormatted = new FormattedText(
            unitText,
            CultureInfo.InvariantCulture,
            FlowDirection.LeftToRight,
            new Typeface("Segoe UI Variable Text, Segoe UI", FontStyle.Normal, FontWeight.SemiBold),
            10.5,
            mutedBrush);

        context.DrawText(numFormatted, new Point(cx - numFormatted.Width / 2.0, cy - numFormatted.Height * 0.62));
        context.DrawText(unitFormatted, new Point(cx - unitFormatted.Width / 2.0, cy + numFormatted.Height * 0.36));
    }

    private static void DrawArc(
        DrawingContext context,
        double cx,
        double cy,
        double radius,
        double startDeg,
        double sweepDeg,
        IBrush brush,
        double thickness)
    {
        if (sweepDeg <= 0.1) return;
        double startRad = startDeg * Math.PI / 180.0;
        double endRad = (startDeg + sweepDeg) * Math.PI / 180.0;

        var startPt = new Point(cx + radius * Math.Cos(startRad), cy + radius * Math.Sin(startRad));
        var endPt = new Point(cx + radius * Math.Cos(endRad), cy + radius * Math.Sin(endRad));

        var geo = new StreamGeometry();
        using (var g = geo.Open())
        {
            g.BeginFigure(startPt, false);
            g.ArcTo(
                endPt,
                new Size(radius, radius),
                rotationAngle: 0,
                isLargeArc: sweepDeg > 180.0,
                sweepDirection: SweepDirection.Clockwise);
            g.EndFigure(false);
        }

        var pen = new Pen(brush, thickness, lineCap: PenLineCap.Round);
        context.DrawGeometry(null, pen, geo);
    }
}
