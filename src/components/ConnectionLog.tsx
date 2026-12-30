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
  layout?: "split" | "stacked";
}

export const ConnectionLog: React.FC<ConnectionLogProps> = React.memo(
  ({ task, logs, layout = "split" }) => {
    const { t } = useI18n();

    const renderSegmentState = (state: SegmentState, wasSplit: boolean) => {
      switch (state) {
        case "completed":
          return (
            <span className="text-emerald font-medium">
              {t.inspector.segCompleted}
            </span>
          );
        case "downloading":
          return (
            <span
              className={
                wasSplit
                  ? "text-amber font-medium"
                  : "text-cobalt-hover font-medium"
              }
            >
              {wasSplit ? t.table.splitBadge : t.inspector.segDownloading}
            </span>
          );
        case "connecting":
          return (
            <span className="text-cobalt-hover">{t.inspector.segConnecting}</span>
          );
        case "retrying":
          return <span className="text-amber">{t.inspector.segRetrying}</span>;
        case "failed":
          return (
            <span className="text-crimson font-medium">
              {t.inspector.segFailed}
            </span>
          );
        default:
          return <span className="text-fg-muted">{t.inspector.segIdle}</span>;
      }
    };

    const isStacked = layout === "stacked";

    return (
      <div
        className={
          isStacked
            ? "flex flex-col gap-3"
            : "grid grid-cols-1 lg:grid-cols-12 gap-3"
        }
      >
        {/* Per-Worker Byte Range Table */}
        <div
          className={`${
            isStacked ? "" : "lg:col-span-7"
          } rounded-xl glass-card overflow-hidden flex flex-col`}
        >
          <div className={isStacked ? "max-h-52 overflow-y-auto" : "max-h-44 overflow-y-auto"}>
            <table className="w-full text-left font-mono text-[10.5px] tabular-nums border-collapse">
              <thead className="sticky top-0 bg-[var(--bg-elevated)] border-b border-hairline text-fg-muted text-[9.5px] uppercase tracking-wider">
                <tr>
                  <th className="py-1.5 px-2">#</th>
                  {!isStacked && (
                    <th className="py-1.5 px-2">{t.inspector.rangeCol}</th>
                  )}
                  <th className="py-1.5 px-2">{t.inspector.downloadedCol}</th>
                  <th className="py-1.5 px-2 text-right">{t.inspector.speedCol}</th>
                  <th className="py-1.5 px-2 text-right">{t.inspector.stateCol}</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-hairline/50">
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
                      <td className="py-1.5 px-2 font-semibold text-fg-secondary">
                        #{(seg.index + 1).toString().padStart(2, "0")}
                      </td>
                      {!isStacked && (
                        <td className="py-1.5 px-2 text-fg-muted">
                          {unknownLength
                            ? `${seg.startByte}-*`
                            : `${seg.startByte}-${seg.endByte}`}
                        </td>
                      )}
                      <td className="py-1.5 px-2 text-fg-secondary">
                        {formatBytes(segDone)}
                        {pct !== null ? ` (${pct}%)` : ""}
                      </td>
                      <td className="py-1.5 px-2 text-right font-medium text-emerald">
                        {formatSpeed(seg.speedBps, true)}
                      </td>
                      <td className="py-1.5 px-2 text-right">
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
        <div
          className={`${
            isStacked ? "" : "lg:col-span-5"
          } rounded-xl bg-[var(--bg-input)] border border-hairline p-3 flex flex-col gap-2`}
        >
          <div className="flex items-center justify-between text-[10px] font-mono uppercase tracking-[0.06em] text-fg-muted font-medium pb-1.5 border-b border-hairline">
            <span className="flex items-center gap-1.5">
              <span className="w-1.5 h-1.5 rounded-full bg-emerald" />
              {t.inspector.liveServerLog}
            </span>
            {task.etag && (
              <span className="text-fg-secondary truncate max-w-[120px]">
                {task.etag}
              </span>
            )}
          </div>
          <div className="max-h-40 overflow-y-auto space-y-1 font-mono text-[10.5px] tabular-nums">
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
                    <span className="text-fg-muted shrink-0">[{ts}]</span>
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
  }
);

ConnectionLog.displayName = "ConnectionLog";
