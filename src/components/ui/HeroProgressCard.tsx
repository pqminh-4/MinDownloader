import React from "react";
import { Activity, Cpu, Clock, HardDrive } from "lucide-react";
import type { DownloadTaskSnapshot } from "../../types/ipc";
import { useI18n } from "../../hooks/useI18n";
import {
  formatBytes,
  formatEtaClock,
  formatSpeed,
  resolveTransferStreamMode,
} from "../../utils/formatters";
import { computeProgressVisualState } from "../../utils/telemetryDiff";
import { LiquidProgressBar } from "./LiquidProgressBar";
import { SegmentCanvas } from "./SegmentCanvas";

interface HeroProgressCardProps {
  task: DownloadTaskSnapshot;
  compact?: boolean;
}

/**
 * Unified Hero Progress Instrument shared by PopupTransferWindow & Right Inspector Panel.
 * Combines high-precision readout, smooth GPU LiquidProgressBar, and directly stacked
 * Canvas multi-segment allocation ribbon into one cohesive component.
 */
export const HeroProgressCard: React.FC<HeroProgressCardProps> = React.memo(
  ({ task, compact = false }) => {
    const { t } = useI18n();
    const { ratio, percent, indeterminate } = computeProgressVisualState(
      task.downloadedBytes,
      task.totalBytes,
      task.status
    );

    const hasSplit = task.segments.some(
      (s) => s.wasSplit && s.state === "downloading"
    );
    const isRunning =
      task.status === "downloading" ||
      task.status === "probing" ||
      task.status === "merging_media" ||
      task.status === "verifying_checksum";

    const statusLabel = (() => {
      switch (task.status) {
        case "downloading":
          return hasSplit
            ? t.table.statusSplitting
            : t.table.statusDownloadingTurbo;
        case "probing":
          return t.table.statusProbing;
        case "merging_media":
          return t.table.statusMerging;
        case "verifying_checksum":
          return t.table.statusVerifying;
        case "queued":
          return t.table.statusQueued;
        case "paused":
          return t.table.statusPaused;
        case "failed":
          return t.table.statusFailed;
        case "completed":
          return t.table.statusCompleted;
      }
    })();

    const statusToneClass =
      task.status === "completed"
        ? "text-emerald bg-emerald/10 border-emerald/25"
        : task.status === "failed"
          ? "text-crimson bg-crimson/10 border-crimson/25"
          : task.status === "paused" || task.status === "queued"
            ? "text-amber bg-amber/10 border-amber/25"
            : hasSplit
              ? "text-amber bg-amber/10 border-amber/25"
              : task.status === "merging_media"
                ? "text-violet bg-violet/10 border-violet/25"
                : "text-cobalt-hover bg-cobalt/10 border-cobalt/25";

    const streamMode = resolveTransferStreamMode(task);
    const streamBadgeLabel =
      streamMode === "hls"
        ? t.inspector.hlsStreamBadge
        : streamMode === "single"
          ? t.inspector.singleStreamBadge
          : "Range";
    const streamBadgeTone =
      streamMode === "hls"
        ? "text-cobalt-hover font-semibold"
        : streamMode === "single"
          ? "text-amber font-medium"
          : "text-emerald font-medium";

    return (
      <div
        className={`rounded-xl glass-card ${
          compact ? "p-3 space-y-2.5" : "p-4 space-y-3"
        }`}
      >
        {/* Top Precision Telemetry Row */}
        <div className="flex items-end justify-between gap-2">
          <div className="flex items-baseline gap-2 min-w-0">
            <span
              className={`font-mono font-semibold tracking-tight tabular-nums leading-none shrink-0 ${
                compact ? "text-[22px]" : "text-[28px]"
              } ${
                task.status === "completed"
                  ? "text-emerald"
                  : task.status === "failed"
                    ? "text-crimson"
                    : "text-fg"
              }`}
            >
              {indeterminate ? "—" : `${percent.toFixed(1)}%`}
            </span>
            <span
              className={`inline-flex items-center px-1.5 py-0.5 rounded-md border text-[9.5px] font-mono font-semibold whitespace-nowrap shrink-0 ${statusToneClass}`}
            >
              {statusLabel}
            </span>
          </div>

          <div className="flex items-center gap-2.5 font-mono tabular-nums text-right shrink-0">
            <div className="flex flex-col items-end">
              <span className="text-[10px] text-fg-muted flex items-center gap-1">
                <Activity className="w-3 h-3" />
                {t.table.colSpeed}
              </span>
              <span
                className={`text-xs font-semibold ${
                  isRunning && task.speedBps > 0 ? "text-emerald" : "text-fg-secondary"
                }`}
              >
                {isRunning ? formatSpeed(task.speedBps) : "—"}
              </span>
            </div>
            <div className="h-6 w-px bg-hairline" />
            <div className="flex flex-col items-end">
              <span className="text-[10px] text-fg-muted flex items-center gap-1">
                <Clock className="w-3 h-3" />
                {t.table.colEta}
              </span>
              <span className="text-xs font-semibold text-fg">
                {task.status === "completed"
                  ? "00:00:00"
                  : formatEtaClock(task.etaSeconds)}
              </span>
            </div>
          </div>
        </div>

        {/* Dual-Layer Unified Progress Track: Smooth Liquid Bar + Canvas Segment Ribbon */}
        <div className="space-y-1.5">
          <LiquidProgressBar
            ratio={ratio}
            status={task.status}
            indeterminate={indeterminate}
            isMediaStream={task.isMediaStream}
            hasDynamicSplit={hasSplit}
            size={compact ? "md" : "lg"}
          />
          {task.segments && task.segments.length > 0 && (
            <SegmentCanvas
              segments={task.segments}
              totalBytes={task.totalBytes}
              status={task.status}
              height={compact ? 5 : 6}
              interactive
            />
          )}
        </div>

        {/* Bottom Precision Metadata Strip */}
        <div className="flex flex-wrap items-center justify-between gap-2 pt-0.5 text-[11px] font-mono text-fg-muted tabular-nums">
          <span className="flex items-center gap-1.5 text-fg-secondary">
            <HardDrive className="w-3 h-3 text-fg-muted shrink-0" />
            <span>
              {formatBytes(task.downloadedBytes)}
              {task.totalBytes ? ` / ${formatBytes(task.totalBytes)}` : ""}
            </span>
          </span>

          <div className="flex items-center gap-2.5">
            <span className="flex items-center gap-1">
              <Cpu className="w-3 h-3 text-cobalt-hover" />
              <span className="text-fg-secondary font-medium">
                {task.activeConnections}/{task.maxConnections}
              </span>
              <span>{t.app.threads.toLowerCase()}</span>
            </span>
            <span className="text-hairline">|</span>
            <span className={streamBadgeTone}>{streamBadgeLabel}</span>
          </div>
        </div>
      </div>
    );
  }
);

HeroProgressCard.displayName = "HeroProgressCard";
