using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;

namespace MinDownloader.App.Controls;

/// <summary>
/// Sculpted 3D-shaded layered vector file-type icon badges matching Concept A (Crystal Frost).
/// ZERO Unicode emojis — pure crisp Skia geometry per file extension/category.
/// </summary>
public sealed class FileIconBadgeControl : Control
{
    public static readonly StyledProperty<string> FileNameProperty =
        AvaloniaProperty.Register<FileIconBadgeControl, string>(nameof(FileName), string.Empty);

    public static readonly StyledProperty<string> CategoryProperty =
        AvaloniaProperty.Register<FileIconBadgeControl, string>(nameof(Category), "other");

    public static readonly StyledProperty<bool> IsMediaStreamProperty =
        AvaloniaProperty.Register<FileIconBadgeControl, bool>(nameof(IsMediaStream), false);

    public string FileName
    {
        get => GetValue(FileNameProperty);
        set => SetValue(FileNameProperty, value);
    }

    public string Category
    {
        get => GetValue(CategoryProperty);
        set => SetValue(CategoryProperty, value);
    }

    public bool IsMediaStream
    {
        get => GetValue(IsMediaStreamProperty);
        set => SetValue(IsMediaStreamProperty, value);
    }

    static FileIconBadgeControl()
    {
        AffectsRender<FileIconBadgeControl>(FileNameProperty, CategoryProperty, IsMediaStreamProperty);
    }

    public FileIconBadgeControl()
    {
        Width = 42;
        Height = 42;
    }

    private string ResolveVisualKind()
    {
        var ext = Path.GetExtension(FileName ?? string.Empty).TrimStart('.').ToLowerInvariant();
        if (IsMediaStream || ext is "mp4" or "mkv" or "webm" or "mov" or "avi" or "m3u8" or "ts") return "video";
        if (ext is "iso" or "img") return "iso";
        if (ext is "zip" or "rar" or "7z" or "tar" or "gz" or "xz" or "zst") return "archive";
        if (ext is "dmg" or "exe" or "msi" or "msix" or "apk" or "deb" or "rpm") return "package";
        if (ext is "mp3" or "flac" or "wav" or "aac" or "ogg" or "m4a" or "opus") return "music";
        if (ext is "pdf" or "doc" or "docx" or "xls" or "xlsx" or "ppt" or "pptx" or "epub" or "txt") return "document";

        return (Category ?? "other").ToLowerInvariant() switch
        {
            "video" => "video",
            "compressed" => "archive",
            "programs" => "package",
            "music" => "music",
            "documents" => "document",
            _ => "other"
        };
    }

    public override void Render(DrawingContext context)
    {
        var s = Math.Min(Bounds.Width, Bounds.Height);
        if (s <= 0) return;

        var ox = (Bounds.Width - s) / 2.0;
        var oy = (Bounds.Height - s) / 2.0;
        var rect = new Rect(ox, oy, s, s);
        var radius = s * 0.29;
        var kind = ResolveVisualKind();

        (string c1, string c2) = kind switch
        {
            "iso" => ("#2563EB", "#0284C7"),
            "archive" => ("#F97316", "#EA580C"),
            "video" => ("#7C3AED", "#5B21B6"),
            "package" => ("#0D9488", "#0F766E"),
            "music" => ("#EC4899", "#DB2777"),
            "document" => ("#4F46E5", "#3730A3"),
            _ => ("#475569", "#334155")
        };

        var grad = new LinearGradientBrush
        {
            StartPoint = new RelativePoint(0.1, 0, RelativeUnit.Relative),
            EndPoint = new RelativePoint(0.9, 1, RelativeUnit.Relative),
            GradientStops =
            [
                new GradientStop(Color.Parse(c1), 0),
                new GradientStop(Color.Parse(c2), 1)
            ]
        };

        // Main sculpted squircle tile
        context.DrawRectangle(grad, null, rect, radius, radius);

        // Top-rim crisp specular highlight
        var rimBrush = new LinearGradientBrush
        {
            StartPoint = new RelativePoint(0, 0, RelativeUnit.Relative),
            EndPoint = new RelativePoint(0, 1, RelativeUnit.Relative),
            GradientStops =
            [
                new GradientStop(Color.FromArgb(115, 255, 255, 255), 0),
                new GradientStop(Color.FromArgb(12, 255, 255, 255), 0.5),
                new GradientStop(Color.FromArgb(0, 0, 0, 0), 1)
            ]
        };
        context.DrawRectangle(null, new Pen(rimBrush, 1.0), rect.Deflate(0.5), radius, radius);

        double cx = ox + s * 0.5;
        double cy = oy + s * 0.5;
        var whitePen = new Pen(Brushes.White, Math.Max(1.6, s * 0.048), lineCap: PenLineCap.Round, lineJoin: PenLineJoin.Round);
        var softFill = new SolidColorBrush(Color.FromArgb(46, 255, 255, 255));

        switch (kind)
        {
            case "iso":
                // Precision optical disc icon (matching Concept A's ubuntu.iso tile)
                context.DrawEllipse(softFill, whitePen, new Point(cx, cy), s * 0.26, s * 0.26);
                context.DrawEllipse(Brushes.White, null, new Point(cx, cy), s * 0.085, s * 0.085);
                break;

            case "archive":
                // Sculpted zipper box (matching Concept A's unreal-engine.zip tile)
                var box = new Rect(ox + s * 0.25, oy + s * 0.26, s * 0.50, s * 0.48);
                context.DrawRectangle(softFill, whitePen, box, s * 0.10, s * 0.10);
                context.DrawLine(whitePen, new Point(cx, oy + s * 0.26), new Point(cx, oy + s * 0.74));
                context.DrawRectangle(Brushes.White, null, new Rect(cx - s * 0.06, cy - s * 0.06, s * 0.12, s * 0.12), 2, 2);
                break;

            case "video":
                // Crisp Cinema Play triangle (matching Concept A's 4K-Dolby.mp4 tile)
                var playGeo = new StreamGeometry();
                using (var g = playGeo.Open())
                {
                    g.BeginFigure(new Point(ox + s * 0.40, oy + s * 0.30), true);
                    g.LineTo(new Point(ox + s * 0.70, cy));
                    g.LineTo(new Point(ox + s * 0.40, oy + s * 0.70));
                    g.EndFigure(true);
                }
                context.DrawGeometry(Brushes.White, null, playGeo);
                break;

            case "package":
                // Isometric 3D package cube (matching Concept A's Adobe-Photoshop.dmg tile)
                var top = new Point(cx, oy + s * 0.23);
                var right = new Point(ox + s * 0.74, oy + s * 0.37);
                var botRight = new Point(ox + s * 0.74, oy + s * 0.64);
                var bot = new Point(cx, oy + s * 0.77);
                var botLeft = new Point(ox + s * 0.26, oy + s * 0.64);
                var left = new Point(ox + s * 0.26, oy + s * 0.37);
                var mid = new Point(cx, oy + s * 0.50);

                var hex = new StreamGeometry();
                using (var g = hex.Open())
                {
                    g.BeginFigure(top, true);
                    g.LineTo(right);
                    g.LineTo(botRight);
                    g.LineTo(bot);
                    g.LineTo(botLeft);
                    g.LineTo(left);
                    g.EndFigure(true);
                }
                context.DrawGeometry(softFill, whitePen, hex);
                context.DrawLine(whitePen, left, mid);
                context.DrawLine(whitePen, right, mid);
                context.DrawLine(whitePen, mid, bot);
                break;

            case "music":
                // Clean eighth-note beam glyph
                context.DrawEllipse(Brushes.White, null, new Point(ox + s * 0.35, oy + s * 0.66), s * 0.085, s * 0.07);
                context.DrawEllipse(Brushes.White, null, new Point(ox + s * 0.65, oy + s * 0.60), s * 0.085, s * 0.07);
                var noteGeo = new StreamGeometry();
                using (var g = noteGeo.Open())
                {
                    g.BeginFigure(new Point(ox + s * 0.42, oy + s * 0.65), false);
                    g.LineTo(new Point(ox + s * 0.42, oy + s * 0.30));
                    g.LineTo(new Point(ox + s * 0.72, oy + s * 0.24));
                    g.LineTo(new Point(ox + s * 0.72, oy + s * 0.59));
                    g.EndFigure(false);
                }
                context.DrawGeometry(null, whitePen, noteGeo);
                break;

            default:
                // Clean folded document sheet
                var doc = new StreamGeometry();
                using (var g = doc.Open())
                {
                    g.BeginFigure(new Point(ox + s * 0.30, oy + s * 0.23), true);
                    g.LineTo(new Point(ox + s * 0.57, oy + s * 0.23));
                    g.LineTo(new Point(ox + s * 0.71, oy + s * 0.37));
                    g.LineTo(new Point(ox + s * 0.71, oy + s * 0.77));
                    g.LineTo(new Point(ox + s * 0.30, oy + s * 0.77));
                    g.EndFigure(true);
                }
                context.DrawGeometry(softFill, whitePen, doc);
                context.DrawLine(whitePen, new Point(ox + s * 0.39, oy + s * 0.52), new Point(ox + s * 0.61, oy + s * 0.52));
                context.DrawLine(whitePen, new Point(ox + s * 0.39, oy + s * 0.64), new Point(ox + s * 0.56, oy + s * 0.64));
                break;
        }
    }
}
