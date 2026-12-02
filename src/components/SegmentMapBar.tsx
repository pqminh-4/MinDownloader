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
      <div className="w-full h-2 rounded-full bg-[var(--bg-input)] border border-hairline/70 p-[1px] overflow-hidden">
        <div className="h-full w-full rounded-full bg-gradient-to-r from-emerald-500 to-teal-400 shadow-[0_0_8px_rgba(16,185,129,0.4)] transition-all duration-200" />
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
            ? "bg-gradient-to-r from-violet-500 to-fuchsia-400"
            : "segment-active-shimmer";
    return (
      <div className="w-full h-2 rounded-full bg-[var(--bg-input)] border border-hairline/70 p-[1px] overflow-hidden">
        <div
          className={`h-full rounded-full ${barTone} transition-all duration-150`}
          style={{ width: `${Math.max(2, overallPct)}%` }}
        />
      </div>
    );
  }

  return (
    <div className="w-full h-2 rounded-full bg-[var(--bg-input)] border border-hairline/80 p-[1px] flex gap-[1.5px] overflow-hidden shadow-[inset_0_1px_2px_rgba(0,0,0,0.28)]">
      {task.segments.map((seg) => {
        const len = Math.max(1, seg.endByte - seg.startByte + 1);
        const done = Math.max(0, Math.min(len, seg.currentByte - seg.startByte));
        const pct = (done / len) * 100;
        const weight = Math.max(1, (len / (task.totalBytes ?? 1)) * 100);

        let fillClass = "bg-cobalt";
        if (seg.state === "failed") {
          fillClass = "bg-crimson";
        } else if (seg.state === "completed") {
          fillClass = "bg-emerald";
        } else if (seg.wasSplit && seg.state === "downloading") {
          fillClass = "bg-gradient-to-r from-amber-500 to-yellow-300";
        } else if (seg.state === "downloading") {
          fillClass = "segment-active-shimmer";
        } else if (task.status === "paused") {
          fillClass = "bg-slate-400/75 dark:bg-slate-500/80";
        }

        return (
          <div
            key={seg.index}
            className="h-full bg-subtle/50 relative overflow-hidden rounded-[2px]"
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
                ? "bg-aurora-cyan animate-pulse shadow-[0_0_8px_#38BDF8]"
                : task.status === "completed"
                  ? "bg-emerald shadow-[0_0_8px_#10B981]"
                  : "bg-amber"
            }`}
          />
          <span>{t.inspector.matrixTitle}</span>
          <span
            className={`px-2 py-0.5 rounded-full text-[10px] font-mono ${
              task.resumable
                ? "bg-emerald/14 text-emerald border border-emerald/30"
                : "bg-amber/14 text-amber border border-amber/30"
            }`}
          >
            {task.resumable ? t.inspector.acceptRanges : t.inspector.singleStream}
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-3 text-[10px] font-mono text-fg-muted">
          <span className="flex items-center gap-1.5">
            <span className="w-2.5 h-2.5 rounded-[3px] bg-emerald inline-block shadow-[0_0_6px_rgba(16,185,129,0.5)]" />
            <span>
              {t.inspector.legendCompleted} ({overallPct.toFixed(0)}%)
            </span>
          </span>
          <span className="flex items-center gap-1.5">
            <span className="w-2.5 h-2.5 rounded-[3px] bg-gradient-to-r from-indigo-500 to-sky-400 inline-block shadow-[0_0_6px_rgba(56,189,248,0.5)]" />
            <span>{t.inspector.legendDownloading}</span>
          </span>
          <span className="flex items-center gap-1.5">
            <span className="w-2.5 h-2.5 rounded-[3px] bg-amber inline-block shadow-[0_0_6px_rgba(245,158,11,0.5)]" />
            <span>{t.inspector.legendSplit}</span>
          </span>
          <span className="flex items-center gap-1.5">
            <span className="w-2.5 h-2.5 rounded-[3px] bg-subtle border border-hairline inline-block" />
            <span>{t.inspector.legendPending}</span>
          </span>
        </div>
      </div>

      {/* Continuous Proportional Optical Byte Ribbon */}
      <div className="w-full h-3.5 rounded-lg bg-[var(--bg-input)] border border-hairline p-0.5 flex gap-[1.5px] overflow-hidden shadow-[inset_0_1px_3px_rgba(0,0,0,0.3)]">
        {segments.length > 0 && totalBytes > 0 ? (
          segments.map((seg) => {
            const len = Math.max(1, seg.endByte - seg.startByte + 1);
            const done = Math.max(0, Math.min(len, seg.currentByte - seg.startByte));
            const pct = seg.state === "completed" ? 100 : (done / len) * 100;
            const weight = Math.max(0.5, (len / totalBytes) * 100);

            let barTone = "bg-cobalt";
            if (seg.state === "failed") {
              barTone = "bg-crimson";
            } else if (seg.state === "completed") {
              barTone = "bg-gradient-to-r from-emerald-500 to-teal-400";
            } else if (seg.wasSplit && seg.state === "downloading") {
              barTone = "bg-gradient-to-r from-amber-500 to-yellow-300";
            } else if (seg.state === "downloading") {
              barTone = "segment-active-shimmer";
            }

            return (
              <div
                key={`ribbon-${seg.index}`}
                className="h-full bg-subtle/45 relative overflow-hidden rounded-[2px]"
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
            className="h-full bg-gradient-to-r from-emerald-500 to-teal-400 rounded-[2px] transition-all"
            style={{ width: `${overallPct}%` }}
          />
        )}
      </div>

      {/* 16 / 32 Optical Micro-Tile Matrix Grid */}
      {segments.length > 0 && (
        <div
          className={`grid ${
            segments.length > 16
              ? "grid-cols-8 sm:grid-cols-16"
              : "grid-cols-8 md:grid-cols-16"
          } gap-1.5 glass-card p-2 rounded-xl`}
        >
          {segments.map((seg) => {
            const unknownTotal = task.totalBytes === null;
            const pct = getSegmentPercent(seg, unknownTotal);
            const label = `#${(seg.index + 1).toString().padStart(2, "0")}`;

            let cardClasses =
              "bg-[var(--bg-input)] text-fg-muted border-hairline hover:border-strong";
            let fillBg = "bg-indigo-500/20";

            if (seg.state === "failed") {
              cardClasses = "bg-crimson/20 text-crimson border-crimson/50";
              fillBg = "bg-crimson/25";
            } else if (seg.state === "completed") {
              cardClasses =
                "bg-emerald/85 text-slate-950 border-emerald/90 font-semibold shadow-[0_0_12px_-3px_rgba(16,185,129,0.5)]";
              fillBg = "bg-transparent";
            } else if (seg.wasSplit && seg.state === "downloading") {
              cardClasses =
                "bg-gradient-to-br from-amber-400 to-amber-500 text-slate-950 border-amber-300/80 shadow-[0_0_14px_-2px_rgba(245,158,11,0.55)] font-semibold";
              fillBg = "bg-transparent";
            } else if (seg.state === "downloading") {
              cardClasses =
                "bg-gradient-to-br from-indigo-500/90 to-sky-500/90 text-white border-sky-300/50 shadow-[0_0_14px_-2px_rgba(56,189,248,0.45)]";
              fillBg = "bg-white/15";
            }

            return (
              <div
                key={`block-${seg.index}`}
                title={`${label} | bytes=${seg.startByte}-${unknownTotal ? "*" : seg.endByte} (${formatBytes(
                  seg.currentByte - seg.startByte
                )}${unknownTotal ? "" : ` / ${formatBytes(seg.endByte - seg.startByte + 1)}`}) | ${formatSpeed(
                  seg.speedBps,
                  true
                )}${seg.wasSplit ? " | Dynamic Split" : ""}`}
                className={`relative overflow-hidden rounded-md border px-1.5 py-1 flex flex-col justify-between transition-colors tabular-nums font-mono ${
                  compact ? "h-7" : "h-10"
                } ${cardClasses}`}
              >
                {pct !== null &&
                  pct > 0 &&
                  pct < 100 &&
                  fillBg !== "bg-transparent" && (
                  <div
                    className={`absolute inset-y-0 left-0 pointer-events-none ${fillBg}`}
                    style={{ width: `${pct}%` }}
                  />
                )}
                <div className="relative z-10 flex items-center justify-between text-[9px] leading-none">
                  <span className="font-bold">{label}</span>
                  {seg.wasSplit && (
                    <span className="w-1.5 h-1.5 rounded-full bg-amber-200 ring-1 ring-slate-950/60" />
                  )}
                </div>
                {!compact && (
                  <span className="relative z-10 text-[9px] leading-none text-right font-semibold">
                    {pct !== null ? `${pct}%` : "—"}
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
