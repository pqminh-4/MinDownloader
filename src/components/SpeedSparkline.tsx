import React, { useId } from "react";
import { formatSpeed } from "../utils/formatters";

interface SpeedSparklineProps {
  samples: number[];
  height?: number;
  accent?: "emerald" | "cobalt";
  showGrid?: boolean;
  className?: string;
}

interface Point {
  x: number;
  y: number;
}

/**
 * Generates a smooth monotone-clamped cubic Bezier SVG path through telemetry points
 * so real-time bandwidth graphs flow smoothly without overshoot below baseline.
 */
function buildSmoothPath(points: Point[], minY: number, maxY: number): string {
  if (points.length === 0) return "";
  if (points.length === 1) {
    return `M ${points[0].x.toFixed(1)} ${points[0].y.toFixed(1)}`;
  }
  const clamp = (v: number) => Math.max(minY, Math.min(maxY, v));
  let d = `M ${points[0].x.toFixed(1)} ${points[0].y.toFixed(1)}`;
  for (let i = 0; i < points.length - 1; i++) {
    const p0 = points[Math.max(0, i - 1)];
    const p1 = points[i];
    const p2 = points[i + 1];
    const p3 = points[Math.min(points.length - 1, i + 2)];

    const cp1x = p1.x + (p2.x - p0.x) / 6;
    const cp1y = clamp(p1.y + (p2.y - p0.y) / 6);
    const cp2x = p2.x - (p3.x - p1.x) / 6;
    const cp2y = clamp(p2.y - (p3.y - p1.y) / 6);

    d += ` C ${cp1x.toFixed(1)} ${cp1y.toFixed(1)}, ${cp2x.toFixed(1)} ${cp2y.toFixed(1)}, ${p2.x.toFixed(1)} ${p2.y.toFixed(1)}`;
  }
  return d;
}

export const SpeedSparkline: React.FC<SpeedSparklineProps> = ({
  samples,
  height = 48,
  accent = "emerald",
  showGrid = false,
  className = "",
}) => {
  const uid = useId().replace(/:/g, "");
  const areaGradId = `spark-area-${uid}`;
  const strokeGradId = `spark-stroke-${uid}`;
  const glowId = `spark-glow-${uid}`;

  const width = 240;
  const vbHeight = height;

  const clean = samples.length >= 2 ? samples : [0, 0];
  const peak = Math.max(1024 * 1024, ...clean);
  const topHeadroom = peak * 1.24;
  const topPad = 7;
  const bottomY = vbHeight - 3;

  const points: Point[] = clean.map((val, idx) => {
    const x = (idx / (clean.length - 1)) * width;
    const clamped = Math.max(0, val);
    const y = bottomY - (clamped / topHeadroom) * (bottomY - topPad);
    return { x, y };
  });

  const strokePath = buildSmoothPath(points, topPad, bottomY);
  const lastPoint = points[points.length - 1];
  const latestSample = clean[clean.length - 1] ?? 0;
  const areaPath = `${strokePath} L ${width} ${vbHeight} L 0 ${vbHeight} Z`;

  const startColor = accent === "emerald" ? "#38BDF8" : "#6366F1";
  const endColor = accent === "emerald" ? "#10B981" : "#38BDF8";
  const areaTop = accent === "emerald" ? "#10B981" : "#6366F1";
  const tipTopPct = (lastPoint.y / vbHeight) * 100;

  return (
    <div
      className={`relative w-full overflow-hidden rounded-lg bg-[var(--bg-input)] border border-hairline ${className}`}
      style={{ height }}
    >
      {showGrid && (
        <div className="pointer-events-none absolute inset-0 z-20 flex flex-col justify-between px-2 py-1 text-[9px] font-mono text-fg-muted/75">
          <div className="border-b border-dashed border-hairline/60 flex justify-start">
            <span className="px-1 rounded bg-[var(--bg-input)]/75">
              {formatSpeed(topHeadroom)}
            </span>
          </div>
          <div className="border-b border-dashed border-hairline/40 flex justify-start">
            <span className="px-1 rounded bg-[var(--bg-input)]/75">
              {formatSpeed(topHeadroom * 0.5)}
            </span>
          </div>
          <div className="flex justify-start">
            <span className="px-1 rounded bg-[var(--bg-input)]/75">0 B/s</span>
          </div>
        </div>
      )}

      <svg
        className="w-full h-full block relative z-10"
        viewBox={`0 0 ${width} ${vbHeight}`}
        preserveAspectRatio="none"
      >
        <defs>
          <linearGradient id={areaGradId} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor={areaTop} stopOpacity="0.34" />
            <stop offset="65%" stopColor={startColor} stopOpacity="0.10" />
            <stop offset="100%" stopColor={startColor} stopOpacity="0.0" />
          </linearGradient>
          <linearGradient id={strokeGradId} x1="0" y1="0" x2="1" y2="0">
            <stop offset="0%" stopColor={startColor} />
            <stop offset="100%" stopColor={endColor} />
          </linearGradient>
          <filter id={glowId} x="-20%" y="-40%" width="140%" height="180%">
            <feGaussianBlur stdDeviation="1.5" result="blur" />
            <feMerge>
              <feMergeNode in="blur" />
              <feMergeNode in="SourceGraphic" />
            </feMerge>
          </filter>
        </defs>

        <path d={areaPath} fill={`url(#${areaGradId})`} />
        <path
          d={strokePath}
          fill="none"
          stroke={`url(#${strokeGradId})`}
          strokeWidth="1.9"
          strokeLinecap="round"
          strokeLinejoin="round"
          filter={`url(#${glowId})`}
        />
      </svg>

      {/* Aspect-ratio-independent circular live telemetry beacon */}
      {latestSample > 0 && (
        <span
          className="pointer-events-none absolute z-30 right-1 -translate-y-1/2 flex items-center justify-center"
          style={{ top: `${tipTopPct.toFixed(1)}%` }}
        >
          <span
            className="absolute w-3.5 h-3.5 rounded-full animate-ping opacity-45"
            style={{ backgroundColor: endColor }}
          />
          <span
            className="relative w-2 h-2 rounded-full ring-1 ring-white/90"
            style={{
              backgroundColor: endColor,
              boxShadow: `0 0 8px ${endColor}`,
            }}
          />
        </span>
      )}
    </div>
  );
};
