import React, { useId } from "react";
import { formatSpeed } from "../utils/formatters";

interface SpeedSparklineProps {
  samples: number[];
  height?: number;
  accent?: "emerald" | "cobalt";
  showGrid?: boolean;
  className?: string;
}

export const SpeedSparkline: React.FC<SpeedSparklineProps> = ({
  samples,
  height = 48,
  accent = "emerald",
  showGrid = false,
  className = "",
}) => {
  const gradId = useId();
  const width = 240;
  const vbHeight = height;

  const clean = samples.length >= 2 ? samples : [0, 0];
  const peak = Math.max(1024 * 1024, ...clean);
  const topHeadroom = peak * 1.12;

  const points = clean.map((val, idx) => {
    const x = (idx / (clean.length - 1)) * width;
    const clamped = Math.max(0, val);
    const y = vbHeight - 3 - (clamped / topHeadroom) * (vbHeight - 8);
    return { x, y };
  });

  const strokePath = points
    .map((p, i) => `${i === 0 ? "M" : "L"} ${p.x.toFixed(1)} ${p.y.toFixed(1)}`)
    .join(" ");

  const areaPath = `${strokePath} L ${width} ${vbHeight} L 0 ${vbHeight} Z`;

  const strokeColor = accent === "emerald" ? "#10B981" : "#2563EB";
  const stopColorTop = accent === "emerald" ? "#10B981" : "#3B82F6";

  return (
    <div
      className={`relative w-full overflow-hidden rounded bg-canvas border border-hairline ${className}`}
      style={{ height }}
    >
      {showGrid && (
        <div className="pointer-events-none absolute inset-0 flex flex-col justify-between px-1.5 py-1 text-[9px] font-mono text-fg-muted/60">
          <div className="border-b border-dashed border-hairline/70 flex justify-end">
            <span>{formatSpeed(peak)}</span>
          </div>
          <div className="border-b border-dashed border-hairline/50 flex justify-end">
            <span>{formatSpeed(peak * 0.5)}</span>
          </div>
          <div className="flex justify-end">
            <span>0 B/s</span>
          </div>
        </div>
      )}

      <svg
        className="w-full h-full block relative z-10"
        viewBox={`0 0 ${width} ${vbHeight}`}
        preserveAspectRatio="none"
      >
        <defs>
          <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor={stopColorTop} stopOpacity="0.42" />
            <stop offset="100%" stopColor={stopColorTop} stopOpacity="0.02" />
          </linearGradient>
        </defs>
        <path d={areaPath} fill={`url(#${gradId})`} />
        <path
          d={strokePath}
          fill="none"
          stroke={strokeColor}
          strokeWidth="1.75"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </svg>
    </div>
  );
};
