import React, { useEffect, useRef, useState } from "react";
import { motion } from "motion/react";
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
import { GlassSwitch } from "../components/ui/GlassSwitch";
import { WindowControls } from "../components/ui/WindowControls";
import { handleSpotlightMove } from "../components/ui/spotlight";
import { useI18n } from "../hooks/useI18n";
import { tauriClient } from "../services/tauriClient";
import { useStudioStore } from "../stores/useStudioStore";
import {
  bpsToMbpsString,
  computeProgressPercent,
  formatBytes,
  formatEtaClock,
  formatIpcError,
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

  const task = taskId
    ? tasks.find((x) => x.id === taskId) ?? null
    : tasks.find((x) => x.status === "downloading") ?? tasks[0] ?? null;

  const [tab, setTab] = useState<"status" | "speed" | "post">("status");
  const [autoOpenFile, setAutoOpenFile] = useState(false);
  const [autoOpenFolder, setAutoOpenFolder] = useState(false);
  const [limitMbps, setLimitMbps] = useState("");
  const [statusFeedback, setStatusFeedback] = useState<{
    tone: "ok" | "err";
    text: string;
  } | null>(null);
  const [triggeredCompleteAction, setTriggeredCompleteAction] = useState(false);
  const prevTaskIdRef = useRef<string | null>(null);
  const prevStatusRef = useRef<string | null>(null);

  // Allow closing frameless transfer popup anytime via Escape key
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        void tauriClient.closeCurrentWindow();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  useEffect(() => {
    if (task?.id) {
      void loadTaskLogs(task.id);
      setLimitMbps(bpsToMbpsString(task.speedLimitBps) || "");
    }
  }, [task?.id, loadTaskLogs, task?.speedLimitBps]);

  useEffect(() => {
    if (!task) return;
    if (prevTaskIdRef.current !== task.id) {
      prevTaskIdRef.current = task.id;
      prevStatusRef.current = task.status;
      setTriggeredCompleteAction(false);
      return;
    }
    const prev = prevStatusRef.current;
    prevStatusRef.current = task.status;
    if (
      prev !== null &&
      prev !== "completed" &&
      task.status === "completed" &&
      !triggeredCompleteAction
    ) {
      setTriggeredCompleteAction(true);
      if (autoOpenFile) {
        void tauriClient.openTaskFile(task.id).catch((err) => {
          setStatusFeedback({
            tone: "err",
            text: formatIpcError(err, "Failed to open file"),
          });
        });
      }
      if (autoOpenFolder) {
        void tauriClient.openTaskFolder(task.id).catch((err) => {
          setStatusFeedback({
            tone: "err",
            text: formatIpcError(err, "Failed to open folder"),
          });
        });
      }
    }
  }, [task, autoOpenFile, autoOpenFolder, triggeredCompleteAction]);

  if (!task) {
    return (
      <div className="h-screen w-screen aurora-shell-bg text-fg flex flex-col overflow-hidden text-xs relative border border-hairline/80">
        <div className="noise-overlay absolute inset-0 z-0" aria-hidden="true" />
        <div
          data-tauri-drag-region
          className="relative z-20 px-4 py-2.5 glass-topbar aurora-top-beam flex items-center justify-between gap-2"
        >
          <span
            data-tauri-drag-region
            className="font-semibold text-fg tracking-tight"
          >
            Min Downloader
          </span>
          <WindowControls compact hideMaximize />
        </div>
        <div className="relative z-10 flex-1 flex flex-col items-center justify-center gap-3 p-6 text-fg-muted">
          <span>{t.inspector.noTaskSelected}</span>
          <button
            type="button"
            onClick={() => void tauriClient.closeCurrentWindow()}
            className="px-3.5 py-1.5 rounded-lg glass-card-interactive text-fg flex items-center gap-1.5 cursor-pointer"
          >
            <X className="w-3.5 h-3.5" />
            <span>{t.transferPopup.closeWindow}</span>
          </button>
        </div>
      </div>
    );
  }

  const pct = computeProgressPercent(task.downloadedBytes, task.totalBytes);
  const samples = taskSpeedHistory[task.id] ?? [task.speedBps, task.speedBps];

  const popupTabs = [
    {
      id: "status" as const,
      label: t.transferPopup.tabStatus,
      icon: <Activity className="w-3 h-3" />,
    },
    {
      id: "speed" as const,
      label: t.transferPopup.tabSpeed,
      icon: <Gauge className="w-3 h-3" />,
    },
    {
      id: "post" as const,
      label: t.transferPopup.tabPost,
      icon: <Sliders className="w-3 h-3" />,
    },
  ];

  return (
    <div className="h-screen w-screen aurora-shell-bg text-fg flex flex-col overflow-hidden text-xs relative border border-hairline/80">
      <div className="noise-overlay absolute inset-0 z-0" aria-hidden="true" />

      {/* Frameless Glass Drag Header */}
      <div
        data-tauri-drag-region
        className="relative z-20 px-4 py-2.5 glass-topbar aurora-top-beam flex items-center justify-between gap-2"
      >
        <div data-tauri-drag-region className="min-w-0 flex-1">
          <div data-tauri-drag-region className="flex items-center gap-2">
            <span
              className={`w-2 h-2 rounded-full shrink-0 ${
                task.status === "downloading"
                  ? "bg-emerald animate-pulse shadow-[0_0_8px_#10B981]"
                  : task.status === "completed"
                    ? "bg-emerald"
                    : "bg-amber"
              }`}
            />
            <span
              data-tauri-drag-region
              className="font-bold text-fg truncate tracking-tight"
            >
              {task.fileName}
            </span>
            <span className="font-mono text-[11px] text-aurora-cyan font-bold shrink-0">
              {pct.toFixed(1)}%
            </span>
          </div>
          <p
            data-tauri-drag-region
            className="font-mono text-[10px] text-fg-muted truncate"
          >
            {task.url}
          </p>
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          <div className="flex items-center gap-0.5 p-0.5 rounded-xl glass-pill">
            {popupTabs.map((item) => {
              const active = tab === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setTab(item.id)}
                  className={`relative px-2.5 py-1 rounded-lg font-medium flex items-center gap-1 transition-colors cursor-pointer ${
                    active ? "text-white font-semibold" : "text-fg-muted hover:text-fg"
                  }`}
                >
                  {active && (
                    <motion.span
                      layoutId="popup-transfer-tab"
                      transition={{ type: "spring", stiffness: 520, damping: 35 }}
                      className="absolute inset-0 rounded-lg bg-gradient-to-r from-indigo-500 to-sky-500 shadow-[0_0_12px_rgba(99,102,241,0.45)]"
                    />
                  )}
                  <span className="relative z-10">{item.icon}</span>
                  <span className="relative z-10">{item.label}</span>
                </button>
              );
            })}
          </div>
          <WindowControls compact hideMaximize />
        </div>
      </div>

      {/* Content */}
      <div className="relative z-10 flex-1 overflow-y-auto p-4 space-y-3.5">
        {tab === "status" && (
          <>
            <div className="grid grid-cols-2 sm:grid-cols-4 gap-2.5">
              <div
                onMouseMove={handleSpotlightMove}
                className="p-3 rounded-xl glass-card glass-spotlight"
              >
                <div className="text-[10px] font-mono uppercase tracking-wider text-fg-muted">
                  {t.transferPopup.currentSpeed}
                </div>
                <div className="font-mono text-sm font-bold text-emerald mt-1 tabular-nums drop-shadow-[0_0_8px_rgba(16,185,129,0.28)]">
                  {formatSpeed(task.speedBps)}
                </div>
              </div>
              <div
                onMouseMove={handleSpotlightMove}
                className="p-3 rounded-xl glass-card glass-spotlight"
              >
                <div className="text-[10px] font-mono uppercase tracking-wider text-fg-muted">
                  {t.transferPopup.etaRemaining}
                </div>
                <div className="font-mono text-sm font-bold text-fg mt-1 tabular-nums">
                  {formatEtaClock(task.etaSeconds)}
                </div>
              </div>
              <div
                onMouseMove={handleSpotlightMove}
                className="p-3 rounded-xl glass-card glass-spotlight"
              >
                <div className="text-[10px] font-mono uppercase tracking-wider text-fg-muted">
                  {t.transferPopup.downloadedTotal}
                </div>
                <div className="font-mono text-xs font-semibold text-fg mt-1.5 tabular-nums truncate">
                  {formatBytes(task.downloadedBytes)} /{" "}
                  {formatBytes(task.totalBytes)}
                </div>
              </div>
              <div
                onMouseMove={handleSpotlightMove}
                className="p-3 rounded-xl glass-card glass-spotlight"
              >
                <div className="text-[10px] font-mono uppercase tracking-wider text-fg-muted">
                  {t.transferPopup.connectionsMode}
                </div>
                <div className="font-mono text-sm font-bold text-aurora-cyan mt-1 tabular-nums">
                  {task.activeConnections}/{task.maxConnections}
                </div>
              </div>
            </div>

            <div className="space-y-1.5">
              <div className="text-[11px] font-medium text-fg-secondary">
                {t.transferPopup.speedChartTitle}
              </div>
              <SpeedSparkline samples={samples} height={68} showGrid />
            </div>

            <div className="p-3.5 rounded-xl glass-card">
              <SegmentMapBar task={task} compact />
            </div>

            <div className="p-3.5 rounded-xl glass-card">
              <ConnectionLog task={task} logs={taskLogs[task.id] ?? []} />
            </div>
          </>
        )}

        {tab === "speed" && (
          <div className="p-4 rounded-xl glass-card space-y-3">
            <p className="text-fg-secondary">{t.transferPopup.taskSpeedLimitDesc}</p>
            <div className="flex items-center gap-2">
              <input
                type="number"
                min={0}
                step={0.5}
                placeholder={t.addModal.speedLimitPlaceholder}
                value={limitMbps}
                onChange={(e) => setLimitMbps(e.target.value)}
                className="w-36 px-3 py-2 rounded-xl glass-input font-mono text-xs text-fg focus:outline-none"
              />
              <span className="font-mono text-fg-muted">MB/s</span>
              <button
                type="button"
                onClick={async () => {
                  try {
                    const bps = parseMbpsToBps(limitMbps);
                    await tauriClient.setTaskSpeedLimit(task.id, bps);
                    await refreshTasksAndQueues();
                    setStatusFeedback({
                      tone: "ok",
                      text: bps ? `${bpsToMbpsString(bps)} MB/s` : "Unlimited",
                    });
                  } catch (err) {
                    setStatusFeedback({
                      tone: "err",
                      text: formatIpcError(err, "Failed to update speed limit"),
                    });
                  }
                }}
                className="px-3.5 py-2 rounded-xl aurora-cta font-semibold cursor-pointer"
              >
                {t.transferPopup.applyLimit}
              </button>
            </div>
            {statusFeedback && (
              <p
                className={`text-[11px] font-mono ${
                  statusFeedback.tone === "err" ? "text-crimson" : "text-emerald"
                }`}
              >
                {statusFeedback.text}
              </p>
            )}
          </div>
        )}

        {tab === "post" && (
          <div className="p-4 rounded-xl glass-card divide-y divide-hairline/60">
            <div
              onClick={() => setAutoOpenFile(!autoOpenFile)}
              className="flex items-center justify-between py-2.5 cursor-pointer"
            >
              <span className="text-fg font-medium">
                {t.transferPopup.autoOpenFile}
              </span>
              <GlassSwitch
                tone="cobalt"
                checked={autoOpenFile}
                onChange={setAutoOpenFile}
              />
            </div>
            <div
              onClick={() => setAutoOpenFolder(!autoOpenFolder)}
              className="flex items-center justify-between py-2.5 cursor-pointer"
            >
              <span className="text-fg font-medium">
                {t.transferPopup.autoOpenFolder}
              </span>
              <GlassSwitch
                tone="cobalt"
                checked={autoOpenFolder}
                onChange={setAutoOpenFolder}
              />
            </div>
          </div>
        )}
      </div>

      {/* Footer Actions */}
      <div className="relative z-20 px-4 py-2.5 glass-drawer flex items-center justify-between">
        <button
          type="button"
          onClick={() => {
            void tauriClient.openTaskFolder(task.id).catch((err) => {
              setStatusFeedback({
                tone: "err",
                text: formatIpcError(err, "Failed to open folder"),
              });
            });
          }}
          className="px-3 py-1.5 rounded-lg glass-card-interactive text-fg flex items-center gap-1.5 cursor-pointer"
        >
          <FolderOpen className="w-3.5 h-3.5" />
          <span>{t.table.actionOpenFolder}</span>
        </button>

        <div className="flex items-center gap-2">
          {task.status === "downloading" ? (
            <button
              type="button"
              onClick={async () => {
                try {
                  await tauriClient.pauseDownload(task.id);
                  await refreshTasksAndQueues();
                } catch (err) {
                  setStatusFeedback({
                    tone: "err",
                    text: formatIpcError(err, "Failed to pause download"),
                  });
                }
              }}
              className="px-3.5 py-1.5 rounded-lg bg-amber/15 hover:bg-amber/22 border border-amber/40 text-amber font-semibold flex items-center gap-1.5 transition-colors cursor-pointer"
            >
              <Pause className="w-3.5 h-3.5" />
              <span>{t.toolbar.pause}</span>
            </button>
          ) : task.status === "completed" ? (
            <span className="px-3 py-1.5 rounded-lg bg-emerald/15 border border-emerald/30 text-emerald font-semibold flex items-center gap-1.5">
              <CheckCircle2 className="w-3.5 h-3.5" />
              <span>{t.table.statusCompleted}</span>
            </span>
          ) : task.status === "merging_media" ||
            task.status === "verifying_checksum" ? (
            <span className="px-3 py-1.5 rounded-lg bg-violet/15 border border-violet/30 text-violet font-semibold">
              {task.status === "merging_media"
                ? t.table.statusMerging
                : t.table.statusVerifying}
            </span>
          ) : (
            <button
              type="button"
              onClick={async () => {
                try {
                  await tauriClient.resumeDownload(task.id);
                  await refreshTasksAndQueues();
                } catch (err) {
                  setStatusFeedback({
                    tone: "err",
                    text: formatIpcError(err, "Failed to resume download"),
                  });
                }
              }}
              className="px-3.5 py-1.5 rounded-lg aurora-cta font-semibold flex items-center gap-1.5 cursor-pointer"
            >
              <Play className="w-3.5 h-3.5" />
              <span>{t.toolbar.resume}</span>
            </button>
          )}

          <button
            type="button"
            onClick={() => void tauriClient.closeCurrentWindow()}
            className="px-3 py-1.5 rounded-lg glass-card-interactive text-fg-muted hover:text-fg flex items-center gap-1 cursor-pointer"
          >
            <X className="w-3.5 h-3.5" />
            <span>{t.transferPopup.closeWindow}</span>
          </button>
        </div>
      </div>
    </div>
  );
};
