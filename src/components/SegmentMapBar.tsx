import React from "react";
import type { DownloadTaskSnapshot, SegmentSnapshot } from "../types/ipc";
import { useI18n } from "../hooks/useI18n";
import {
  computeProgressPercent,
  formatBytes,
  formatSpeed,
} from "../utils/formatters";
import { computeProgressVisualState } from "../utils/telemetryDiff";
import { LiquidProgressBar } from "./ui/LiquidProgressBar";
import { SegmentCanvas } from "./ui/SegmentCanvas";

interface MiniSegmentBarProps {
  task: DownloadTaskSnapshot;
}

/**
 * Backward-compatible compact progress bar wrapper delegating to the GPU LiquidProgressBar.
 */
export const MiniSegmentBar: React.FC<MiniSegmentBarProps> = React.memo(
  ({ task }) => {
    const { ratio, indeterminate } = computeProgressVisualState(
      task.downloadedBytes,
      task.totalBytes,
      task.status
    );
    const hasSplit = task.segments.some(
      (s) => s.wasSplit && s.state === "downloading"
    );
    return (
      <LiquidProgressBar
        ratio={ratio}
        status={task.status}
        indeterminate={indeterminate}
        isMediaStream={task.isMediaStream}
        hasDynamicSplit={hasSplit}
        size="sm"
      />
    );
  }
);

MiniSegmentBar.displayName = "MiniSegmentBar";

interface SegmentMapBarProps {
  task: DownloadTaskSnapshot;
  compact?: boolean;
  hideRibbon?: boolean;
}

function getSegmentPercent(
  seg: SegmentSnapshot,
  unknownTotal: boolean
): number | null {
  if (seg.state === "completed") return 100;
  if (unknownTotal || (seg.endByte === 0 && seg.currentByte > 0)) return null;
  const len = Math.max(1, seg.endByte - seg.startByte + 1);
  const done = Math.max(0, Math.min(len, seg.currentByte - seg.startByte));
  return Math.max(0, Math.min(100, Math.round((done / len) * 100)));
}

/**
 * Minimalist Multi-Segment Visualizer:
 * - Optional Retina HTML5 Canvas proportional ribbon with hover hit-test tooltips
 * - Clean neutral Worker Lane grid with slim GPU top micro-bars (replaces harsh solid tiles)
 */
export const SegmentMapBar: React.FC<SegmentMapBarProps> = React.memo(
  ({ task, compact = false, hideRibbon = false }) => {
    const { t } = useI18n();
    const segments = task.segments ?? [];
    const overallPct = computeProgressPercent(
      task.downloadedBytes,
      task.totalBytes
    );

    return (
      <div className="flex flex-col gap-2.5">
        {/* Compact Legend Row */}
        <div className="flex flex-wrap items-center justify-between gap-2 text-[10.5px]">
          <div className="flex items-center gap-1.5 text-fg-secondary font-medium">
            <span>{t.inspector.tabSegments}</span>
            <span className="font-mono text-fg-muted">
              ({segments.length})
            </span>
          </div>

          <div className="flex flex-wrap items-center gap-2.5 text-[10px] font-mono text-fg-muted">
            <span className="flex items-center gap-1">
              <span className="w-2 h-2 rounded-full bg-emerald inline-block" />
              <span>{overallPct.toFixed(0)}%</span>
            </span>
            <span className="flex items-center gap-1">
              <span className="w-2 h-2 rounded-full bg-cobalt inline-block" />
              <span>{t.inspector.segDownloading}</span>
            </span>
            <span className="flex items-center gap-1">
              <span className="w-2 h-2 rounded-full bg-amber inline-block" />
              <span>Split</span>
            </span>
          </div>
        </div>

        {/* Continuous Proportional Canvas Byte Ribbon */}
        {!hideRibbon && (
          <div className="p-1.5 rounded-lg bg-[var(--bg-input)] border border-hairline">
            <SegmentCanvas
              segments={segments}
              totalBytes={task.totalBytes}
              status={task.status}
              height={compact ? 8 : 10}
              interactive
            />
          </div>
        )}

        {/* Minimalist Neutral Worker Lane Matrix */}
        {segments.length > 0 && (
          <div
            className={`grid ${
              compact
                ? "grid-cols-4 sm:grid-cols-8"
                : "grid-cols-4"
            } gap-1.5`}
          >
            {segments.map((seg) => {
              const unknownTotal = task.totalBytes === null;
              const pct = getSegmentPercent(seg, unknownTotal);
              const ratio = pct !== null ? pct / 100 : 0;
              const label = `#${(seg.index + 1).toString().padStart(2, "0")}`;

              let barColor = "bg-cobalt";
              let textTone = "text-fg-muted";
              let borderTone = "border-hairline";

              if (seg.state === "failed") {
                barColor = "bg-crimson";
                textTone = "text-crimson";
                borderTone = "border-crimson/35";
              } else if (seg.state === "completed") {
                barColor = "bg-emerald";
                textTone = "text-emerald";
                borderTone = "border-emerald/25";
              } else if (seg.wasSplit && seg.state === "downloading") {
                barColor = "bg-amber";
                textTone = "text-amber";
                borderTone = "border-amber/35";
              } else if (seg.state === "downloading") {
                barColor = "bg-cobalt";
                textTone = "text-cobalt-hover";
                borderTone = "border-cobalt/35";
              }

              return (
                <div
                  key={`lane-${seg.index}`}
                  title={`${label} | bytes=${seg.startByte}-${
                    unknownTotal ? "*" : seg.endByte
                  } (${formatBytes(seg.currentByte - seg.startByte)}${
                    unknownTotal
                      ? ""
                      : ` / ${formatBytes(seg.endByte - seg.startByte + 1)}`
                  }) | ${formatSpeed(seg.speedBps, true)}${
                    seg.wasSplit ? " | Dynamic Split" : ""
                  }`}
                  className={`relative overflow-hidden rounded-lg bg-[var(--bg-input)] border ${borderTone} px-1.5 py-1.5 flex flex-col justify-between gap-1 font-mono tabular-nums`}
                >
                  <div className="flex items-center justify-between gap-1 text-[10px] leading-none whitespace-nowrap">
                    <span className="font-semibold text-fg-secondary">
                      {label}
                    </span>
                    <span className={`font-semibold ${textTone}`}>
                      {pct !== null ? `${pct}%` : "—"}
                    </span>
                  </div>

                  {/* Slim GPU scaleX lane micro-bar */}
                  <div className="h-[3px] w-full rounded-full bg-[var(--progress-track)] overflow-hidden">
                    <div
                      className={`h-full w-full rounded-full origin-left ${barColor}`}
                      style={{
                        transform: `scaleX(${ratio})`,
                        transition: "transform 180ms cubic-bezier(0.22, 1, 0.36, 1)",
                      }}
                    />
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>
    );
  }
);

SegmentMapBar.displayName = "SegmentMapBar";
