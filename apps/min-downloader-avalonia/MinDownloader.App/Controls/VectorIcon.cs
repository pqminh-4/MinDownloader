using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;

namespace MinDownloader.App.Controls;

/// <summary>
/// Renders a crisp 24x24 Lucide-style stroke StreamGeometry scaled cleanly to `Size`.
/// Guarantees razor-sharp 1.65px vector icons everywhere with zero emojis.
/// </summary>
public sealed class VectorIcon : Control
{
    public static readonly StyledProperty<Geometry?> DataProperty =
        AvaloniaProperty.Register<VectorIcon, Geometry?>(nameof(Data));

    public static readonly StyledProperty<IBrush?> ForegroundProperty =
        AvaloniaProperty.Register<VectorIcon, IBrush?>(nameof(Foreground), null);

    public static readonly StyledProperty<double> StrokeThicknessProperty =
        AvaloniaProperty.Register<VectorIcon, double>(nameof(StrokeThickness), 1.75);

    public static readonly StyledProperty<double> IconSizeProperty =
        AvaloniaProperty.Register<VectorIcon, double>(nameof(IconSize), 16.0);

    public Geometry? Data
    {
        get => GetValue(DataProperty);
        set => SetValue(DataProperty, value);
    }

    public IBrush? Foreground
    {
        get => GetValue(ForegroundProperty);
        set => SetValue(ForegroundProperty, value);
    }

    public double StrokeThickness
    {
        get => GetValue(StrokeThicknessProperty);
        set => SetValue(StrokeThicknessProperty, value);
    }

    public double IconSize
    {
        get => GetValue(IconSizeProperty);
        set => SetValue(IconSizeProperty, value);
    }

    static VectorIcon()
    {
        AffectsRender<VectorIcon>(DataProperty, ForegroundProperty, StrokeThicknessProperty, IconSizeProperty);
        AffectsMeasure<VectorIcon>(IconSizeProperty);
    }

    protected override Size MeasureOverride(Size availableSize)
    {
        return new Size(IconSize, IconSize);
    }

    public override void Render(DrawingContext context)
    {
        var geo = Data;
        if (geo is null) return;

        double s = Math.Min(Bounds.Width, Bounds.Height);
        if (s <= 0) s = IconSize;

        double scale = s / 24.0;
        double ox = (Bounds.Width - s) / 2.0;
        double oy = (Bounds.Height - s) / 2.0;

        var brush = Foreground ?? this.GetValue(Avalonia.Controls.Primitives.TemplatedControl.ForegroundProperty) ?? Brushes.Gray;
        var pen = new Pen(brush, StrokeThickness / Math.Max(0.4, scale), lineCap: PenLineCap.Round, lineJoin: PenLineJoin.Round);

        using (context.PushTransform(Matrix.CreateScale(scale, scale) * Matrix.CreateTranslation(ox, oy)))
        {
            context.DrawGeometry(null, pen, geo);
        }
    }
}
