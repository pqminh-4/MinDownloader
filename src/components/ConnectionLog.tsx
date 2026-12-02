import React from "react";
import type {
  ConnectionLogEntry,
  DownloadTaskSnapshot,
  SegmentState,
} from "../types/ipc";
import { useI18n } from "../hooks/useI18n";
import { formatBytes, formatSpeed } from "../utils/formatters";

interface ConnectionLogProps {
  task: DownloadTaskSnapshot;
  logs: ConnectionLogEntry[];
}

export const ConnectionLog: React.FC<ConnectionLogProps> = ({ task, logs }) => {
  const { t } = useI18n();

  const renderSegmentState = (state: SegmentState, wasSplit: boolean) => {
    switch (state) {
      case "completed":
        return (
          <span className="text-emerald font-semibold">
            {t.inspector.segCompleted}
          </span>
        );
      case "downloading":
        return (
          <span
            className={
              wasSplit ? "text-amber font-semibold" : "text-aurora-cyan font-semibold"
            }
          >
            {wasSplit ? t.inspector.legendSplit : t.inspector.segDownloading}
          </span>
        );
      case "connecting":
        return <span className="text-cobalt-hover">{t.inspector.segConnecting}</span>;
      case "retrying":
        return <span className="text-amber">{t.inspector.segRetrying}</span>;
      case "failed":
        return <span className="text-crimson font-semibold">{t.inspector.segFailed}</span>;
      default:
        return <span className="text-fg-muted">{t.inspector.segIdle}</span>;
    }
  };

  return (
    <div className="grid grid-cols-1 lg:grid-cols-12 gap-3">
      {/* Per-Worker Byte Range Table */}
      <div className="lg:col-span-7 rounded-xl glass-card overflow-hidden flex flex-col">
        <div className="max-h-44 overflow-y-auto">
          <table className="w-full text-left font-mono text-[11px] tabular-nums border-collapse">
            <thead className="sticky top-0 bg-elevated/90 backdrop-blur-sm border-b border-hairline text-fg-muted text-[10px]">
              <tr>
                <th className="py-1.5 px-2.5">{t.inspector.workerCol}</th>
                <th className="py-1.5 px-2.5">{t.inspector.rangeCol}</th>
                <th className="py-1.5 px-2.5">{t.inspector.downloadedCol}</th>
                <th className="py-1.5 px-2.5 text-right">{t.inspector.speedCol}</th>
                <th className="py-1.5 px-2.5 text-right">{t.inspector.stateCol}</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-hairline/45">
              {task.segments.map((seg) => {
                const unknownLength =
                  task.totalBytes === null ||
                  (seg.endByte === 0 && seg.currentByte > 0);
                const segTotal = Math.max(1, seg.endByte - seg.startByte + 1);
                const segDone = unknownLength
                  ? Math.max(0, seg.currentByte - seg.startByte)
                  : Math.max(
                      0,
                      Math.min(segTotal, seg.currentByte - seg.startByte)
                    );
                const pct = unknownLength
                  ? null
                  : seg.state === "completed"
                    ? 100
                    : Math.round((segDone / segTotal) * 100);

                return (
                  <tr
                    key={seg.index}
                    className="hover:bg-[var(--glass-row-hover)] transition-colors"
                  >
                    <td className="py-1.5 px-2.5 font-bold text-aurora-cyan">
                      #{(seg.index + 1).toString().padStart(2, "0")}
                    </td>
                    <td className="py-1.5 px-2.5 text-fg-muted">
                      {unknownLength
                        ? `bytes=${seg.startByte}-*`
                        : `bytes=${seg.startByte}-${seg.endByte}`}
                    </td>
                    <td className="py-1.5 px-2.5 text-fg-secondary">
                      {formatBytes(segDone)}
                      {pct !== null ? ` (${pct}%)` : ""}
                    </td>
                    <td className="py-1.5 px-2.5 text-right font-semibold text-emerald">
                      {formatSpeed(seg.speedBps, true)}
                    </td>
                    <td className="py-1.5 px-2.5 text-right">
                      {renderSegmentState(seg.state, seg.wasSplit)}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </div>

      {/* Live Server / Worker Terminal Log Stream */}
      <div className="lg:col-span-5 rounded-xl bg-[var(--bg-input)] border border-hairline p-3 flex flex-col gap-2">
        <div className="flex items-center justify-between text-[10px] font-mono uppercase tracking-[0.08em] text-fg-muted font-semibold pb-1 border-b border-hairline/60">
          <span className="flex items-center gap-1.5">
            <span className="w-1.5 h-1.5 rounded-full bg-emerald animate-pulse" />
            {t.inspector.liveServerLog}
          </span>
          {task.etag && (
            <span className="text-aurora-cyan truncate max-w-[140px]">
              ETag: {task.etag}
            </span>
          )}
        </div>
        <div className="max-h-32 overflow-y-auto space-y-1 font-mono text-[10.5px] tabular-nums">
          {logs.length === 0 ? (
            <div className="text-fg-muted py-4 text-center">
              {t.inspector.noLogsYet}
            </div>
          ) : (
            logs.map((entry, idx) => {
              const dt = new Date(entry.timestampMs);
              const ts = dt.toTimeString().slice(0, 8);
              const levelTone =
                entry.level === "error"
                  ? "text-crimson"
                  : entry.level === "warn"
                    ? "text-amber"
                    : "text-emerald";
              return (
                <div
                  key={`${entry.timestampMs}-${idx}`}
                  className="flex items-start gap-1.5 leading-snug"
                >
                  <span className="text-fg-muted/80 shrink-0">[{ts}]</span>
                  <span className={`font-semibold shrink-0 ${levelTone}`}>
                    #{entry.segmentIndex + 1}
                  </span>
                  <span className="text-fg-secondary break-all">
                    {entry.message}
                  </span>
                </div>
              );
            })
          )}
        </div>
      </div>
    </div>
  );
};
