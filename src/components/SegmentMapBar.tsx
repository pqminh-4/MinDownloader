import React from "react";
import type { DownloadTaskSnapshot, SegmentSnapshot } from "../types/ipc";
import { useI18n } from "../hooks/useI18n";
import { computeProgressPercent, formatBytes, formatSpeed } from "../utils/formatters";

interface MiniSegmentBarProps {
  task: DownloadTaskSnapshot;
}

export const MiniSegmentBar: React.FC<MiniSegmentBarProps> = ({ task }) => {
  const overallPct = computeProgressPercent(task.downloadedBytes, task.totalBytes);

  if (task.status === "completed") {
    return (
      <div className="w-full h-2 rounded-sm bg-subtle overflow-hidden">
        <div className="h-full w-full bg-emerald transition-all duration-150" />
      </div>
    );
  }

  if (!task.segments || task.segments.length === 0 || !task.totalBytes) {
    const barTone =
      task.status === "failed"
        ? "bg-crimson"
        : task.status === "paused"
          ? "bg-amber"
          : task.isMediaStream
            ? "bg-violet"
            : "bg-cobalt";
    return (
      <div className="w-full h-2 rounded-sm bg-subtle overflow-hidden">
        <div
          className={`h-full ${barTone} transition-all duration-150`}
          style={{ width: `${Math.max(2, overallPct)}%` }}
        />
      </div>
    );
  }

  return (
    <div className="w-full h-2 rounded-sm bg-canvas border border-hairline/80 p-[1px] flex gap-[1px] overflow-hidden">
      {task.segments.map((seg) => {
        const len = Math.max(1, seg.endByte - seg.startByte + 1);
        const done = Math.max(0, Math.min(len, seg.currentByte - seg.startByte));
        const pct = (done / len) * 100;
        const weight = Math.max(1, (len / (task.totalBytes ?? 1)) * 100);

        let fillClass = "bg-cobalt";
        if (seg.state === "completed" || pct >= 99.9) {
          fillClass = "bg-emerald";
        } else if (seg.state === "failed") {
          fillClass = "bg-crimson";
        } else if (seg.wasSplit && seg.state === "downloading") {
          fillClass = "bg-amber";
        } else if (seg.state === "downloading") {
          fillClass = "segment-active-shimmer";
        } else if (task.status === "paused") {
          fillClass = "bg-slate-400 dark:bg-slate-500";
        }

        return (
          <div
            key={seg.index}
            className="h-full bg-subtle/70 relative overflow-hidden rounded-[1px]"
            style={{ flexGrow: weight, flexBasis: 0 }}
          >
            {pct > 0 && (
              <div
                className={`h-full ${fillClass}`}
                style={{ width: `${Math.min(100, pct)}%` }}
              />
            )}
          </div>
        );
      })}
    </div>
  );
};

interface SegmentMapBarProps {
  task: DownloadTaskSnapshot;
  compact?: boolean;
}

function getSegmentPercent(seg: SegmentSnapshot): number {
  const len = Math.max(1, seg.endByte - seg.startByte + 1);
  const done = Math.max(0, Math.min(len, seg.currentByte - seg.startByte));
  if (seg.state === "completed") return 100;
  return Math.max(0, Math.min(100, Math.round((done / len) * 100)));
}

export const SegmentMapBar: React.FC<SegmentMapBarProps> = ({
  task,
  compact = false,
}) => {
  const { t } = useI18n();
  const segments = task.segments ?? [];
  const totalBytes = task.totalBytes ?? 0;
  const overallPct = computeProgressPercent(task.downloadedBytes, task.totalBytes);

  return (
    <div className="flex flex-col gap-2.5">
      {/* Header + Legend */}
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
        <div className="flex items-center gap-2 font-semibold text-fg">
          <span
            className={`w-2 h-2 rounded-full ${
              task.status === "downloading"
                ? "bg-cobalt animate-pulse"
                : task.status === "completed"
                  ? "bg-emerald"
                  : "bg-amber"
            }`}
          />
          <span>{t.inspector.matrixTitle}</span>
          <span
            className={`px-1.5 py-0.5 rounded text-[10px] font-mono ${
              task.resumable
                ? "bg-emerald/15 text-emerald border border-emerald/25"
                : "bg-amber/15 text-amber border border-amber/25"
            }`}
          >
            {task.resumable ? t.inspector.acceptRanges : t.inspector.singleStream}
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-3 text-[10px] font-mono text-fg-muted">
          <span className="flex items-center gap-1.5">
            <span className="w-2.5 h-2.5 rounded-[2px] bg-emerald inline-block" />
            <span>
              {t.inspector.legendCompleted} ({overallPct.toFixed(0)}%)
            </span>
          </span>
          <span className="flex items-center gap-1.5">
            <span className="w-2.5 h-2.5 rounded-[2px] bg-cobalt inline-block" />
            <span>{t.inspector.legendDownloading}</span>
          </span>
          <span className="flex items-center gap-1.5">
            <span className="w-2.5 h-2.5 rounded-[2px] bg-amber inline-block" />
            <span>{t.inspector.legendSplit}</span>
          </span>
          <span className="flex items-center gap-1.5">
            <span className="w-2.5 h-2.5 rounded-[2px] bg-subtle border border-hairline inline-block" />
            <span>{t.inspector.legendPending}</span>
          </span>
        </div>
      </div>

      {/* Continuous Proportional Byte Ribbon */}
      <div className="w-full h-3.5 rounded bg-canvas border border-hairline p-0.5 flex gap-[1px] overflow-hidden">
        {segments.length > 0 && totalBytes > 0 ? (
          segments.map((seg) => {
            const len = Math.max(1, seg.endByte - seg.startByte + 1);
            const done = Math.max(0, Math.min(len, seg.currentByte - seg.startByte));
            const pct = seg.state === "completed" ? 100 : (done / len) * 100;
            const weight = Math.max(0.5, (len / totalBytes) * 100);

            let barTone = "bg-cobalt";
            if (seg.state === "completed" || pct >= 99.9) {
              barTone = "bg-emerald";
            } else if (seg.state === "failed") {
              barTone = "bg-crimson";
            } else if (seg.wasSplit && seg.state === "downloading") {
              barTone = "bg-amber";
            } else if (seg.state === "downloading") {
              barTone = "segment-active-shimmer";
            }

            return (
              <div
                key={`ribbon-${seg.index}`}
                className="h-full bg-subtle/60 relative overflow-hidden rounded-[1px]"
                style={{ flexGrow: weight, flexBasis: 0 }}
                title={`#${(seg.index + 1).toString().padStart(2, "0")} • bytes=${seg.startByte}-${seg.endByte} • ${pct.toFixed(0)}%`}
              >
                {pct > 0 && (
                  <div
                    className={`h-full ${barTone}`}
                    style={{ width: `${Math.min(100, pct)}%` }}
                  />
                )}
              </div>
            );
          })
        ) : (
          <div
            className="h-full bg-emerald rounded-[1px] transition-all"
            style={{ width: `${overallPct}%` }}
          />
        )}
      </div>

      {/* 16 / 32 Block Segment Matrix Grid */}
      {segments.length > 0 && (
        <div
          className={`grid ${
            segments.length > 16
              ? "grid-cols-8 sm:grid-cols-16"
              : "grid-cols-8 md:grid-cols-16"
          } gap-1 bg-elevated/60 p-1.5 rounded-lg border border-hairline`}
        >
          {segments.map((seg) => {
            const pct = getSegmentPercent(seg);
            const label = `#${(seg.index + 1).toString().padStart(2, "0")}`;

            let cardClasses =
              "bg-canvas text-fg-muted border-hairline hover:border-strong";
            let fillBg = "bg-cobalt/20";

            if (seg.state === "completed" || pct === 100) {
              cardClasses =
                "bg-emerald/90 text-slate-950 border-emerald font-semibold";
              fillBg = "bg-transparent";
            } else if (seg.state === "failed") {
              cardClasses = "bg-crimson/20 text-crimson border-crimson/50";
              fillBg = "bg-crimson/25";
            } else if (seg.wasSplit && seg.state === "downloading") {
              cardClasses =
                "bg-amber/90 text-slate-950 border-amber shadow-sm font-semibold";
              fillBg = "bg-transparent";
            } else if (seg.state === "downloading") {
              cardClasses =
                "bg-cobalt text-white border-cobalt-hover shadow-sm";
              fillBg = "bg-white/15";
            }

            return (
              <div
                key={`block-${seg.index}`}
                title={`${label} | bytes=${seg.startByte}-${seg.endByte} (${formatBytes(
                  seg.currentByte - seg.startByte
                )} / ${formatBytes(seg.endByte - seg.startByte + 1)}) | ${formatSpeed(
                  seg.speedBps,
                  true
                )}${seg.wasSplit ? " | Dynamic Split" : ""}`}
                className={`relative overflow-hidden rounded border px-1 py-0.5 flex flex-col justify-between transition-colors tabular-nums font-mono ${
                  compact ? "h-7" : "h-10"
                } ${cardClasses}`}
              >
                {pct > 0 && pct < 100 && fillBg !== "bg-transparent" && (
                  <div
                    className={`absolute inset-y-0 left-0 pointer-events-none ${fillBg}`}
                    style={{ width: `${pct}%` }}
                  />
                )}
                <div className="relative z-10 flex items-center justify-between text-[9px] leading-none">
                  <span className="font-bold">{label}</span>
                  {seg.wasSplit && (
                    <span className="w-1.5 h-1.5 rounded-full bg-amber-300 ring-1 ring-slate-900" />
                  )}
                </div>
                {!compact && (
                  <span className="relative z-10 text-[9px] leading-none text-right font-semibold">
                    {pct}%
                  </span>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
};
