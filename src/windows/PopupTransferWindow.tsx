import React, { useEffect, useState } from "react";
import {
  Activity,
  CheckCircle2,
  FolderOpen,
  Gauge,
  Pause,
  Play,
  Sliders,
  X,
} from "lucide-react";
import { ConnectionLog } from "../components/ConnectionLog";
import { SegmentMapBar } from "../components/SegmentMapBar";
import { SpeedSparkline } from "../components/SpeedSparkline";
import { useI18n } from "../hooks/useI18n";
import { tauriClient } from "../services/tauriClient";
import { useStudioStore } from "../stores/useStudioStore";
import {
  bpsToMbpsString,
  computeProgressPercent,
  formatBytes,
  formatEtaClock,
  formatSpeed,
  parseMbpsToBps,
} from "../utils/formatters";

export const PopupTransferWindow: React.FC<{ taskId: string | null }> = ({
  taskId,
}) => {
  const { t } = useI18n();
  const tasks = useStudioStore((s) => s.tasks);
  const taskSpeedHistory = useStudioStore((s) => s.taskSpeedHistory);
  const taskLogs = useStudioStore((s) => s.taskLogs);
  const loadTaskLogs = useStudioStore((s) => s.loadTaskLogs);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);

  const task =
    tasks.find((x) => x.id === taskId) ??
    tasks.find((x) => x.status === "downloading") ??
    tasks[0] ??
    null;

  const [tab, setTab] = useState<"status" | "speed" | "post">("status");
  const [autoOpenFile, setAutoOpenFile] = useState(false);
  const [autoOpenFolder, setAutoOpenFolder] = useState(true);
  const [limitMbps, setLimitMbps] = useState("");
  const [triggeredCompleteAction, setTriggeredCompleteAction] = useState(false);

  useEffect(() => {
    if (task?.id) {
      void loadTaskLogs(task.id);
      setLimitMbps(bpsToMbpsString(task.speedLimitBps) || "");
    }
  }, [task?.id, loadTaskLogs, task?.speedLimitBps]);

  useEffect(() => {
    if (!task || task.status !== "completed" || triggeredCompleteAction) return;
    setTriggeredCompleteAction(true);
    if (autoOpenFile) {
      void tauriClient.openTaskFile(task.id);
    } else if (autoOpenFolder) {
      void tauriClient.openTaskFolder(task.id);
    }
  }, [task, autoOpenFile, autoOpenFolder, triggeredCompleteAction]);

  if (!task) {
    return (
      <div className="h-screen w-screen bg-canvas text-fg flex items-center justify-center text-xs text-fg-muted">
        {t.inspector.noTaskSelected}
      </div>
    );
  }

  const pct = computeProgressPercent(task.downloadedBytes, task.totalBytes);
  const samples = taskSpeedHistory[task.id] ?? [task.speedBps, task.speedBps];

  return (
    <div className="h-screen w-screen bg-canvas text-fg flex flex-col overflow-hidden text-xs">
      {/* Header */}
      <div className="px-4 py-2.5 bg-surface border-b border-hairline flex items-center justify-between gap-2">
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <span className="w-2 h-2 rounded-full bg-emerald animate-pulse" />
            <span className="font-semibold text-fg truncate">{task.fileName}</span>
            <span className="font-mono text-[11px] text-cobalt font-bold">
              {pct.toFixed(1)}%
            </span>
          </div>
          <p className="font-mono text-[10px] text-fg-muted truncate">{task.url}</p>
        </div>

        <div className="flex items-center gap-1">
          {(
            [
              { id: "status", label: t.transferPopup.tabStatus, icon: <Activity className="w-3 h-3" /> },
              { id: "speed", label: t.transferPopup.tabSpeed, icon: <Gauge className="w-3 h-3" /> },
              { id: "post", label: t.transferPopup.tabPost, icon: <Sliders className="w-3 h-3" /> },
            ] as const
          ).map((item) => (
            <button
              key={item.id}
              type="button"
              onClick={() => setTab(item.id)}
              className={`px-2.5 py-1 rounded font-medium flex items-center gap-1 cursor-pointer ${
                tab === item.id
                  ? "bg-cobalt text-white"
                  : "text-fg-muted hover:text-fg hover:bg-elevated"
              }`}
            >
              {item.icon}
              <span>{item.label}</span>
            </button>
          ))}
        </div>
      </div>

      {/* Content */}
      <div className="flex-1 overflow-y-auto p-4 space-y-3.5">
        {tab === "status" && (
          <>
            <div className="grid grid-cols-4 gap-2.5">
              <div className="p-2.5 rounded-lg bg-surface border border-hairline">
                <div className="text-[10px] text-fg-muted">{t.transferPopup.currentSpeed}</div>
                <div className="font-mono text-sm font-bold text-emerald mt-0.5 tabular-nums">
                  {formatSpeed(task.speedBps)}
                </div>
              </div>
              <div className="p-2.5 rounded-lg bg-surface border border-hairline">
                <div className="text-[10px] text-fg-muted">{t.transferPopup.etaRemaining}</div>
                <div className="font-mono text-sm font-bold text-fg mt-0.5 tabular-nums">
                  {formatEtaClock(task.etaSeconds)}
                </div>
              </div>
              <div className="p-2.5 rounded-lg bg-surface border border-hairline">
                <div className="text-[10px] text-fg-muted">{t.transferPopup.downloadedTotal}</div>
                <div className="font-mono text-xs font-semibold text-fg mt-1 tabular-nums truncate">
                  {formatBytes(task.downloadedBytes)} / {formatBytes(task.totalBytes)}
                </div>
              </div>
              <div className="p-2.5 rounded-lg bg-surface border border-hairline">
                <div className="text-[10px] text-fg-muted">{t.transferPopup.connectionsMode}</div>
                <div className="font-mono text-sm font-bold text-cobalt mt-0.5 tabular-nums">
                  {task.activeConnections}/{task.maxConnections}
                </div>
              </div>
            </div>

            <div className="space-y-1">
              <div className="text-[11px] font-medium text-fg-secondary">
                {t.transferPopup.speedChartTitle}
              </div>
              <SpeedSparkline samples={samples} height={64} showGrid />
            </div>

            <div className="p-3 rounded-lg bg-surface border border-hairline">
              <SegmentMapBar task={task} compact />
            </div>

            <div className="p-3 rounded-lg bg-surface border border-hairline">
              <ConnectionLog task={task} logs={taskLogs[task.id] ?? []} />
            </div>
          </>
        )}

        {tab === "speed" && (
          <div className="p-4 rounded-lg bg-surface border border-hairline space-y-3">
            <p className="text-fg-secondary">{t.transferPopup.taskSpeedLimitDesc}</p>
            <div className="flex items-center gap-2">
              <input
                type="number"
                min={0}
                step={0.5}
                placeholder={t.addModal.speedLimitPlaceholder}
                value={limitMbps}
                onChange={(e) => setLimitMbps(e.target.value)}
                className="w-36 px-3 py-2 rounded-lg bg-canvas border border-hairline font-mono text-xs text-fg"
              />
              <span className="font-mono text-fg-muted">MB/s</span>
              <button
                type="button"
                onClick={async () => {
                  const bps = parseMbpsToBps(limitMbps);
                  const cur = useStudioStore.getState().settings;
                  await useStudioStore.getState().saveSettings({
                    ...cur,
                    speedLimiterEnabled: bps !== null && bps > 0,
                    globalSpeedLimitBps: bps,
                  });
                }}
                className="px-3.5 py-2 rounded-lg bg-cobalt text-white font-semibold cursor-pointer"
              >
                {t.transferPopup.applyLimit}
              </button>
            </div>
          </div>
        )}

        {tab === "post" && (
          <div className="p-4 rounded-lg bg-surface border border-hairline space-y-3">
            <label className="flex items-center gap-2.5 cursor-pointer">
              <input
                type="checkbox"
                checked={autoOpenFile}
                onChange={(e) => setAutoOpenFile(e.target.checked)}
                className="accent-blue-600"
              />
              <span className="text-fg">{t.transferPopup.autoOpenFile}</span>
            </label>
            <label className="flex items-center gap-2.5 cursor-pointer">
              <input
                type="checkbox"
                checked={autoOpenFolder}
                onChange={(e) => setAutoOpenFolder(e.target.checked)}
                className="accent-blue-600"
              />
              <span className="text-fg">{t.transferPopup.autoOpenFolder}</span>
            </label>
          </div>
        )}
      </div>

      {/* Footer Actions */}
      <div className="px-4 py-2.5 bg-surface border-t border-hairline flex items-center justify-between">
        <button
          type="button"
          onClick={() => tauriClient.openTaskFolder(task.id)}
          className="px-3 py-1.5 rounded-lg border border-hairline bg-elevated hover:bg-subtle text-fg flex items-center gap-1.5 cursor-pointer"
        >
          <FolderOpen className="w-3.5 h-3.5" />
          <span>{t.table.actionOpenFolder}</span>
        </button>

        <div className="flex items-center gap-2">
          {task.status === "downloading" ? (
            <button
              type="button"
              onClick={async () => {
                await tauriClient.pauseDownload(task.id);
                await refreshTasksAndQueues();
              }}
              className="px-3.5 py-1.5 rounded-lg bg-amber/15 border border-amber/40 text-amber font-semibold flex items-center gap-1.5 cursor-pointer"
            >
              <Pause className="w-3.5 h-3.5" />
              <span>{t.toolbar.pause}</span>
            </button>
          ) : task.status === "completed" ? (
            <span className="px-3 py-1.5 rounded-lg bg-emerald/15 text-emerald font-semibold flex items-center gap-1.5">
              <CheckCircle2 className="w-3.5 h-3.5" />
              <span>{t.table.statusCompleted}</span>
            </span>
          ) : (
            <button
              type="button"
              onClick={async () => {
                await tauriClient.resumeDownload(task.id);
                await refreshTasksAndQueues();
              }}
              className="px-3.5 py-1.5 rounded-lg bg-cobalt text-white font-semibold flex items-center gap-1.5 cursor-pointer"
            >
              <Play className="w-3.5 h-3.5" />
              <span>{t.toolbar.resume}</span>
            </button>
          )}

          <button
            type="button"
            onClick={() => tauriClient.closeCurrentWindow()}
            className="px-3 py-1.5 rounded-lg border border-hairline text-fg-muted hover:text-fg flex items-center gap-1 cursor-pointer"
          >
            <X className="w-3.5 h-3.5" />
            <span>{t.transferPopup.closeWindow}</span>
          </button>
        </div>
      </div>
    </div>
  );
};
