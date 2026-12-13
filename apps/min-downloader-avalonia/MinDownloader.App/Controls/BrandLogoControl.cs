using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;

namespace MinDownloader.App.Controls;

/// <summary>
/// Authentic Min Downloader M-Prism brand mark drawn directly via Skia vector primitives.
/// </summary>
public sealed class BrandLogoControl : Control
{
    public BrandLogoControl()
    {
        Width = 34;
        Height = 34;
    }

    public override void Render(DrawingContext context)
    {
        var w = Bounds.Width;
        var h = Bounds.Height;
        if (w <= 0 || h <= 0) return;

        var s = Math.Min(w, h);
        var ox = (w - s) / 2.0;
        var oy = (h - s) / 2.0;
        var rect = new Rect(ox, oy, s, s);
        var corner = s * 0.28;

        // Sapphire-to-cobalt sculpted rounded squircle
        var bgBrush = new LinearGradientBrush
        {
            StartPoint = new RelativePoint(0, 0, RelativeUnit.Relative),
            EndPoint = new RelativePoint(1, 1, RelativeUnit.Relative),
            GradientStops =
            [
                new GradientStop(Color.Parse("#3B82F6"), 0.0),
                new GradientStop(Color.Parse("#2563EB"), 0.55),
                new GradientStop(Color.Parse("#1D4ED8"), 1.0)
            ]
        };
        context.DrawRectangle(bgBrush, null, rect, corner, corner);

        // Subtle specular top sheen
        var sheenPen = new Pen(new SolidColorBrush(Color.FromArgb(75, 255, 255, 255)), 1.0);
        context.DrawRectangle(null, sheenPen, rect.Deflate(0.5), corner, corner);

        // Crisp white geometric M glyph
        var mGeo = new StreamGeometry();
        using (var g = mGeo.Open())
        {
            g.BeginFigure(new Point(ox + s * 0.25, oy + s * 0.64), false);
            g.LineTo(new Point(ox + s * 0.25, oy + s * 0.29));
            g.LineTo(new Point(ox + s * 0.50, oy + s * 0.52));
            g.LineTo(new Point(ox + s * 0.75, oy + s * 0.29));
            g.LineTo(new Point(ox + s * 0.75, oy + s * 0.64));
            g.EndFigure(false);
        }

        var mPen = new Pen(Brushes.White, Math.Max(2.0, s * 0.088), lineCap: PenLineCap.Round, lineJoin: PenLineJoin.Round);
        context.DrawGeometry(null, mPen, mGeo);

        // Multi-segment cyan/emerald velocity micro-bar underneath M
        double barY = oy + s * 0.76;
        double barH = Math.Max(2.0, s * 0.075);
        double barR = barH / 2.0;
        context.DrawRectangle(new SolidColorBrush(Color.Parse("#34D399")), null,
            new Rect(ox + s * 0.23, barY, s * 0.24, barH), barR, barR);
        context.DrawRectangle(new SolidColorBrush(Color.Parse("#38BDF8")), null,
            new Rect(ox + s * 0.50, barY, s * 0.16, barH), barR, barR);
        context.DrawRectangle(new SolidColorBrush(Color.FromArgb(145, 255, 255, 255)), null,
            new Rect(ox + s * 0.69, barY, s * 0.09, barH), barR, barR);
    }
}
