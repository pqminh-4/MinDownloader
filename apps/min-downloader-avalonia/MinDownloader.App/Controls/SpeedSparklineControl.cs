using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;
using Avalonia.Styling;

namespace MinDownloader.App.Controls;

/// <summary>
/// Smooth Skia GPU real-time throughput sparkline area chart.
/// Used in Right Telemetry Sidebar, Transfer Popup, and Mini Dropzone.
/// </summary>
public sealed class SpeedSparklineControl : ThemeAwareControl
{
    public static readonly StyledProperty<IReadOnlyList<double>?> SamplesProperty =
        AvaloniaProperty.Register<SpeedSparklineControl, IReadOnlyList<double>?>(nameof(Samples));

    public static readonly StyledProperty<bool> ShowGridProperty =
        AvaloniaProperty.Register<SpeedSparklineControl, bool>(nameof(ShowGrid), false);

    public static readonly StyledProperty<Color?> StrokeColorProperty =
        AvaloniaProperty.Register<SpeedSparklineControl, Color?>(nameof(StrokeColor));

    public IReadOnlyList<double>? Samples
    {
        get => GetValue(SamplesProperty);
        set => SetValue(SamplesProperty, value);
    }

    public bool ShowGrid
    {
        get => GetValue(ShowGridProperty);
        set => SetValue(ShowGridProperty, value);
    }

    public Color? StrokeColor
    {
        get => GetValue(StrokeColorProperty);
        set => SetValue(StrokeColorProperty, value);
    }

    static SpeedSparklineControl()
    {
        AffectsRender<SpeedSparklineControl>(SamplesProperty, ShowGridProperty, StrokeColorProperty);
    }

    public SpeedSparklineControl()
    {
        Height = 46;
        ClipToBounds = true;
    }

    public override void Render(DrawingContext context)
    {
        var w = Bounds.Width;
        var h = Bounds.Height;
        if (w <= 4 || h <= 4) return;

        bool isDark = IsDarkTheme;
        Color lineColor = StrokeColor ?? (isDark ? Color.Parse("#38BDF8") : Color.Parse("#0284C7"));

        if (ShowGrid)
        {
            var gridPen = new Pen(
                new SolidColorBrush(isDark ? Color.FromArgb(26, 255, 255, 255) : Color.FromArgb(22, 15, 23, 42)),
                1.0,
                dashStyle: new DashStyle([3, 4], 0));
            for (int row = 1; row <= 3; row++)
            {
                double gy = h * (row / 4.0);
                context.DrawLine(gridPen, new Point(0, gy), new Point(w, gy));
            }
        }

        var data = Samples;
        if (data is null || data.Count < 2)
        {
            // Calm flat baseline when idle
            var idlePen = new Pen(new SolidColorBrush(Color.FromArgb(80, lineColor.R, lineColor.G, lineColor.B)), 1.5);
            context.DrawLine(idlePen, new Point(2, h - 4), new Point(w - 2, h - 4));
            return;
        }

        double maxVal = 1.0;
        for (int i = 0; i < data.Count; i++)
        {
            if (data[i] > maxVal) maxVal = data[i];
        }
        maxVal *= 1.15;

        double padTop = 5.0;
        double padBot = 3.0;
        double usableH = Math.Max(4.0, h - padTop - padBot);
        int n = data.Count;
        var pts = new Point[n];
        for (int i = 0; i < n; i++)
        {
            double x = (i / (double)(n - 1)) * w;
            double norm = Math.Clamp(data[i] / maxVal, 0.0, 1.0);
            double y = padTop + usableH * (1.0 - norm);
            pts[i] = new Point(x, y);
        }

        var strokeGeo = new StreamGeometry();
        var areaGeo = new StreamGeometry();

        using (var sg = strokeGeo.Open())
        using (var ag = areaGeo.Open())
        {
            sg.BeginFigure(pts[0], false);
            ag.BeginFigure(new Point(pts[0].X, h), true);
            ag.LineTo(pts[0]);

            for (int i = 0; i < n - 1; i++)
            {
                var p0 = pts[i];
                var p1 = pts[i + 1];
                double midX = (p0.X + p1.X) / 2.0;
                var c1 = new Point(midX, p0.Y);
                var c2 = new Point(midX, p1.Y);
                sg.CubicBezierTo(c1, c2, p1);
                ag.CubicBezierTo(c1, c2, p1);
            }

            ag.LineTo(new Point(pts[^1].X, h));
            ag.EndFigure(true);
            sg.EndFigure(false);
        }

        var fillBrush = new LinearGradientBrush
        {
            StartPoint = new RelativePoint(0, 0, RelativeUnit.Relative),
            EndPoint = new RelativePoint(0, 1, RelativeUnit.Relative),
            GradientStops =
            [
                new GradientStop(Color.FromArgb(isDark ? (byte)78 : (byte)58, lineColor.R, lineColor.G, lineColor.B), 0.0),
                new GradientStop(Color.FromArgb(0, lineColor.R, lineColor.G, lineColor.B), 1.0)
            ]
        };

        context.DrawGeometry(fillBrush, null, areaGeo);

        var lineBrush = new LinearGradientBrush
        {
            StartPoint = new RelativePoint(0, 0.5, RelativeUnit.Relative),
            EndPoint = new RelativePoint(1, 0.5, RelativeUnit.Relative),
            GradientStops =
            [
                new GradientStop(Color.Parse("#2563EB"), 0.0),
                new GradientStop(lineColor, 0.6),
                new GradientStop(Color.Parse("#10B981"), 1.0)
            ]
        };
        context.DrawGeometry(null, new Pen(lineBrush, 2.0, lineCap: PenLineCap.Round, lineJoin: PenLineJoin.Round), strokeGeo);

        // Subtle live leading dot
        if (data[^1] > 0)
        {
            context.DrawEllipse(new SolidColorBrush(lineColor), new Pen(Brushes.White, 1.4), pts[^1], 3.0, 3.0);
        }
    }
}
