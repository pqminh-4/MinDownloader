using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Media;
using Avalonia.Styling;
using MinDownloader.App.Models;
using MinDownloader.App.Utils;

namespace MinDownloader.App.Controls;

/// <summary>
/// Concept A's Slim Multi-Segment Micro-Ribbon rendered directly via Skia DrawingContext.
/// Supports 1-64 proportional byte ranges with dynamic split coloring and pointer-hover hit-testing.
/// </summary>
public sealed class SegmentRibbonControl : ThemeAwareControl
{
    public static readonly StyledProperty<IReadOnlyList<SegmentSnapshot>?> SegmentsProperty =
        AvaloniaProperty.Register<SegmentRibbonControl, IReadOnlyList<SegmentSnapshot>?>(nameof(Segments));

    public static readonly StyledProperty<double> FallbackProgressProperty =
        AvaloniaProperty.Register<SegmentRibbonControl, double>(nameof(FallbackProgress), 0.0);

    public static readonly StyledProperty<string> StatusProperty =
        AvaloniaProperty.Register<SegmentRibbonControl, string>(nameof(Status), "queued");

    public static readonly StyledProperty<double> GapProperty =
        AvaloniaProperty.Register<SegmentRibbonControl, double>(nameof(Gap), 2.0);

    public IReadOnlyList<SegmentSnapshot>? Segments
    {
        get => GetValue(SegmentsProperty);
        set => SetValue(SegmentsProperty, value);
    }

    public double FallbackProgress
    {
        get => GetValue(FallbackProgressProperty);
        set => SetValue(FallbackProgressProperty, value);
    }

    public string Status
    {
        get => GetValue(StatusProperty);
        set => SetValue(StatusProperty, value);
    }

    public double Gap
    {
        get => GetValue(GapProperty);
        set => SetValue(GapProperty, value);
    }

    private int _hoveredIndex = -1;

    static SegmentRibbonControl()
    {
        AffectsRender<SegmentRibbonControl>(SegmentsProperty, FallbackProgressProperty, StatusProperty, GapProperty);
    }

    public SegmentRibbonControl()
    {
        Height = 5.0;
        ClipToBounds = true;
    }

    /// <summary>
    /// Pure geometry helper (unit-tested): computes which segment index contains `pointerX`.
    /// </summary>
    public static int HitTestSegmentIndex(double pointerX, double totalWidth, int segmentCount)
    {
        if (segmentCount <= 0 || totalWidth <= 0 || pointerX < 0 || pointerX > totalWidth)
            return -1;
        int idx = (int)Math.Floor((pointerX / totalWidth) * segmentCount);
        return Math.Clamp(idx, 0, segmentCount - 1);
    }

    protected override void OnPointerMoved(PointerEventArgs e)
    {
        base.OnPointerMoved(e);
        var segs = Segments;
        if (segs is null || segs.Count == 0)
        {
            if (_hoveredIndex != -1)
            {
                _hoveredIndex = -1;
                ToolTip.SetTip(this, null);
                InvalidateVisual();
            }
            return;
        }

        var pos = e.GetPosition(this);
        int idx = HitTestSegmentIndex(pos.X, Bounds.Width, segs.Count);
        if (idx != _hoveredIndex)
        {
            _hoveredIndex = idx;
            if (idx >= 0 && idx < segs.Count)
            {
                var seg = segs[idx];
                double segLen = seg.EndByte >= seg.StartByte ? (seg.EndByte - seg.StartByte + 1) : 1;
                double segDone = seg.CurrentByte >= seg.StartByte ? (seg.CurrentByte - seg.StartByte) : 0;
                double pct = seg.State == "completed" ? 100.0 : Math.Clamp((segDone / segLen) * 100.0, 0, 100);
                string splitTag = seg.WasSplit ? " · Split" : string.Empty;
                ToolTip.SetTip(this, $"#{seg.Index + 1:D2} · {pct:F0}% · {Formatters.FormatSpeed(seg.SpeedBps)}{splitTag}");
            }
            else
            {
                ToolTip.SetTip(this, null);
            }
            InvalidateVisual();
        }
    }

    protected override void OnPointerExited(PointerEventArgs e)
    {
        base.OnPointerExited(e);
        if (_hoveredIndex != -1)
        {
            _hoveredIndex = -1;
            InvalidateVisual();
        }
    }

    public override void Render(DrawingContext context)
    {
        var w = Bounds.Width;
        var h = Bounds.Height;
        if (w <= 1 || h <= 0.5) return;

        bool isDark = IsDarkTheme;
        double corner = Math.Min(h / 2.0, 3.0);

        var trackBrush = new SolidColorBrush(isDark ? Color.Parse("#222C42") : Color.Parse("#E3EAF5"));
        var doneBrush = new SolidColorBrush(Color.Parse("#10B981"));
        var activeBrush = new SolidColorBrush(isDark ? Color.Parse("#38BDF8") : Color.Parse("#2563EB"));
        var splitBrush = new SolidColorBrush(Color.Parse("#F59E0B"));
        var failBrush = new SolidColorBrush(Color.Parse("#EF4444"));

        var segs = Segments;
        if (segs is null || segs.Count <= 1)
        {
            // Clean continuous single-stream / HLS ribbon (no artificial multi-block dividers)
            context.DrawRectangle(trackBrush, null, new Rect(0, 0, w, h), corner, corner);
            double ratio = Math.Clamp(FallbackProgress, 0.0, 1.0);
            if (segs is { Count: 1 })
            {
                var s0 = segs[0];
                if (s0.State == "completed")
                {
                    ratio = 1.0;
                }
                else if (s0.EndByte >= s0.StartByte && s0.EndByte < ulong.MaxValue)
                {
                    double len = s0.EndByte - s0.StartByte + 1.0;
                    double done = s0.CurrentByte >= s0.StartByte ? (s0.CurrentByte - s0.StartByte) : 0.0;
                    ratio = Math.Clamp(Math.Max(ratio, done / len), 0.0, 1.0);
                }
            }
            if (ratio > 0.002)
            {
                var fillBrush = (Status ?? "").ToLowerInvariant() switch
                {
                    "completed" => doneBrush,
                    "paused" => splitBrush,
                    "failed" => failBrush,
                    _ => activeBrush
                };
                context.DrawRectangle(fillBrush, null, new Rect(0, 0, Math.Max(h, w * ratio), h), corner, corner);
            }
            return;
        }

        int count = segs.Count;
        double gap = count > 24 ? 1.0 : Gap;
        double totalGaps = gap * (count - 1);
        double cellW = Math.Max(2.0, (w - totalGaps) / count);

        for (int i = 0; i < count; i++)
        {
            var seg = segs[i];
            double x = i * (cellW + gap);
            if (x >= w) break;
            double drawW = Math.Min(cellW, w - x);

            // Base slot track
            context.DrawRectangle(trackBrush, null, new Rect(x, 0, drawW, h), corner, corner);

            double segLen = seg.EndByte >= seg.StartByte ? (double)(seg.EndByte - seg.StartByte + 1) : 1.0;
            double segDone = seg.CurrentByte >= seg.StartByte ? (double)(seg.CurrentByte - seg.StartByte) : 0.0;
            double pct = seg.State == "completed" ? 1.0 : Math.Clamp(segDone / segLen, 0.0, 1.0);

            if (pct > 0.01 || seg.State is "downloading" or "connecting")
            {
                double fillW = Math.Max(Math.Min(drawW, 3.0), drawW * Math.Max(pct, seg.State == "downloading" ? 0.14 : 0.0));
                IBrush brush = seg.State switch
                {
                    "completed" => doneBrush,
                    "failed" or "retrying" => failBrush,
                    _ when seg.WasSplit => splitBrush,
                    _ => activeBrush
                };
                context.DrawRectangle(brush, null, new Rect(x, 0, fillW, h), corner, corner);
            }

            if (i == _hoveredIndex)
            {
                var hoverPen = new Pen(isDark ? Brushes.White : new SolidColorBrush(Color.Parse("#0F172A")), 1.0);
                context.DrawRectangle(null, hoverPen, new Rect(x, 0, drawW, h), corner, corner);
            }
        }
    }
}
