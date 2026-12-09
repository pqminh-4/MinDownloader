import React, { useEffect, useRef, useState } from "react";
import { motion } from "motion/react";
import { getCurrentWindow, ProgressBarStatus } from "@tauri-apps/api/window";
import {
  Activity,
  AlertTriangle,
  AppWindow,
  CheckCircle2,
  ExternalLink,
  FolderOpen,
  Gauge,
  Loader2,
  Pause,
  Pin,
  PinOff,
  Play,
  RotateCcw,
  Sliders,
  X,
} from "lucide-react";
import type { DownloadTaskSnapshot } from "../types/ipc";
import { ConnectionLog } from "../components/ConnectionLog";
import { SegmentMapBar } from "../components/SegmentMapBar";
import { SpeedSparkline } from "../components/SpeedSparkline";
import { GlassSwitch } from "../components/ui/GlassSwitch";
import { WindowControls } from "../components/ui/WindowControls";
import { handleSpotlightMove } from "../components/ui/spotlight";
import { useI18n } from "../hooks/useI18n";
import { isTauriRuntime, tauriClient } from "../services/tauriClient";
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

export const PopupTransferWindow: React.FC<{
  taskId: string | null;
  initialTask?: DownloadTaskSnapshot | null;
}> = ({ taskId, initialTask = null }) => {
  const { t } = useI18n();
  const initialized = useStudioStore((s) => s.initialized);
  const settings = useStudioStore((s) => s.settings);
  const tasks = useStudioStore((s) => s.tasks);
  const taskSpeedHistory = useStudioStore((s) => s.taskSpeedHistory);
  const taskLogs = useStudioStore((s) => s.taskLogs);
  const loadTaskLogs = useStudioStore((s) => s.loadTaskLogs);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);

  const liveTask = taskId
    ? tasks.find((x) => x.id === taskId) ?? null
    : tasks.find((x) => x.status === "downloading") ?? tasks[0] ?? null;
  const task = liveTask ?? initialTask;

  const [tab, setTab] = useState<"status" | "speed" | "post">("status");
  const [autoOpenFile, setAutoOpenFile] = useState(false);
  const [autoOpenFolder, setAutoOpenFolder] = useState(false);
  const [autoCloseOnComplete, setAutoCloseOnComplete] = useState(
    settings.autoCloseTransferOnComplete
  );
  const autoCloseDirtyRef = useRef(false);
  const [pinnedOnTop, setPinnedOnTop] = useState(false);
  const [limitMbps, setLimitMbps] = useState("");
  const [statusFeedback, setStatusFeedback] = useState<{
    tone: "ok" | "err";
    text: string;
  } | null>(null);
  const triggeredCompleteActionRef = useRef(false);
  const autoCloseTimerRef = useRef<number | null>(null);
  const prevTaskIdRef = useRef<string | null>(null);
  const prevStatusRef = useRef<string | null>(null);
  const lastTitleSyncMsRef = useRef(0);
  const lastTitleStatusRef = useRef<string | null>(null);

  // Sync default autoCloseOnComplete setting until user toggles it manually for this window
  useEffect(() => {
    if (!autoCloseDirtyRef.current) {
      setAutoCloseOnComplete(settings.autoCloseTransferOnComplete);
    }
  }, [settings.autoCloseTransferOnComplete]);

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

  // Live Windows Taskbar progress overlay & dynamic title (`42.5% · 18.4 MB/s — file.zip`)
  useEffect(() => {
    if (!isTauriRuntime() || !task) return;
    const now = Date.now();
    const statusChanged = lastTitleStatusRef.current !== task.status;
    if (!statusChanged && now - lastTitleSyncMsRef.current < 450) {
      return;
    }
    lastTitleSyncMsRef.current = now;
    lastTitleStatusRef.current = task.status;

    const win = getCurrentWindow();
    const pct = computeProgressPercent(task.downloadedBytes, task.totalBytes);
    const pctInt = Math.max(0, Math.min(100, Math.round(pct)));

    let title = `${pct.toFixed(1)}% — ${task.fileName} — Min Downloader`;
    let barState: { status: ProgressBarStatus; progress?: number } = {
      status: ProgressBarStatus.None,
    };

    switch (task.status) {
      case "downloading":
        title = `${pct.toFixed(1)}% · ${formatSpeed(task.speedBps)} — ${task.fileName} — Min Downloader`;
        barState =
          task.totalBytes && task.totalBytes > 0
            ? { status: ProgressBarStatus.Normal, progress: pctInt }
            : { status: ProgressBarStatus.Indeterminate };
        break;
      case "probing":
      case "merging_media":
      case "verifying_checksum":
        title = `${pct.toFixed(1)}% — ${task.fileName} — Min Downloader`;
        barState = { status: ProgressBarStatus.Indeterminate };
        break;
      case "paused":
      case "queued":
        title = `[${t.transferPopup.statusPausedPrefix}] ${pct.toFixed(1)}% — ${task.fileName}`;
        barState = { status: ProgressBarStatus.Paused, progress: pctInt };
        break;
      case "failed":
        title = `[${t.transferPopup.statusFailedPrefix}] ${task.fileName} — Min Downloader`;
        barState = { status: ProgressBarStatus.Error, progress: pctInt };
        break;
      case "completed":
        title = `[${t.transferPopup.statusCompletedPrefix}] ${task.fileName} — Min Downloader`;
        barState = { status: ProgressBarStatus.None };
        break;
    }

    void win.setTitle(title).catch(() => {});
    void win.setProgressBar(barState).catch(() => {});
  }, [
    task,
    t.transferPopup.statusPausedPrefix,
    t.transferPopup.statusCompletedPrefix,
    t.transferPopup.statusFailedPrefix,
  ]);

  // Clear taskbar progress bar and any pending auto-close timer on unmount
  useEffect(() => {
    return () => {
      if (autoCloseTimerRef.current !== null) {
        window.clearTimeout(autoCloseTimerRef.current);
        autoCloseTimerRef.current = null;
      }
      if (isTauriRuntime()) {
        void getCurrentWindow()
          .setProgressBar({ status: ProgressBarStatus.None })
          .catch(() => {});
      }
    };
  }, []);

  // Post-completion actions (open file / open folder / optional auto-close)
  useEffect(() => {
    if (!task) return;
    if (prevTaskIdRef.current !== task.id) {
      prevTaskIdRef.current = task.id;
      prevStatusRef.current = task.status;
      triggeredCompleteActionRef.current = false;
      return;
    }
    const prev = prevStatusRef.current;
    prevStatusRef.current = task.status;
    if (
      prev !== null &&
      prev !== "completed" &&
      task.status === "completed" &&
      !triggeredCompleteActionRef.current
    ) {
      triggeredCompleteActionRef.current = true;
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
      if (autoCloseOnComplete) {
        if (autoCloseTimerRef.current !== null) {
          window.clearTimeout(autoCloseTimerRef.current);
        }
        autoCloseTimerRef.current = window.setTimeout(() => {
          autoCloseTimerRef.current = null;
          void tauriClient.closeCurrentWindow();
        }, 650);
      }
    }
  }, [task, autoOpenFile, autoOpenFolder, autoCloseOnComplete]);

  const handleTogglePin = async () => {
    const next = !pinnedOnTop;
    setPinnedOnTop(next);
    if (isTauriRuntime()) {
      try {
        await getCurrentWindow().setAlwaysOnTop(next);
      } catch {
        setPinnedOnTop(!next);
      }
    }
  };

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
          {!initialized ? (
            <>
              <Loader2 className="w-5 h-5 text-aurora-cyan animate-spin" />
              <span>{t.transferPopup.loadingTask}</span>
            </>
          ) : (
            <>
              <span>{t.inspector.noTaskSelected}</span>
              <button
                type="button"
                onClick={() => void tauriClient.closeCurrentWindow()}
                className="px-3.5 py-1.5 rounded-lg glass-card-interactive text-fg flex items-center gap-1.5 cursor-pointer"
              >
                <X className="w-3.5 h-3.5" />
                <span>{t.transferPopup.closeWindow}</span>
              </button>
            </>
          )}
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

  const statusDotClass =
    task.status === "downloading"
      ? "bg-emerald animate-pulse shadow-[0_0_8px_#10B981]"
      : task.status === "completed"
        ? "bg-emerald"
        : task.status === "failed"
          ? "bg-crimson shadow-[0_0_8px_#F43F5E]"
          : task.status === "merging_media" || task.status === "verifying_checksum"
            ? "bg-violet animate-pulse"
            : "bg-amber";

  const progressBarGradient =
    task.status === "completed"
      ? "from-emerald-400 to-teal-400 shadow-[0_0_14px_rgba(16,185,129,0.55)]"
      : task.status === "failed"
        ? "from-rose-500 to-crimson"
        : task.status === "paused" || task.status === "queued"
          ? "from-amber-400 to-orange-400"
          : "from-indigo-500 via-sky-400 to-emerald-400 shadow-[0_0_16px_rgba(56,189,248,0.45)]";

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
            <span className={`w-2 h-2 rounded-full shrink-0 ${statusDotClass}`} />
            <span
              data-tauri-drag-region
              className="font-bold text-fg truncate tracking-tight"
            >
              {task.fileName}
            </span>
            <span className="font-mono text-[11px] text-aurora-cyan font-bold shrink-0 tabular-nums">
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

        <div className="flex items-center gap-1 shrink-0">
          <div className="flex items-center gap-0.5 p-0.5 rounded-xl glass-pill">
            {popupTabs.map((item) => {
              const active = tab === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setTab(item.id)}
                  className={`relative px-2 py-1 rounded-lg font-medium flex items-center gap-1 transition-colors cursor-pointer ${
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
                  <span className="relative z-10 hidden sm:inline">{item.label}</span>
                </button>
              );
            })}
          </div>

          <button
            type="button"
            onClick={() => void handleTogglePin()}
            title={pinnedOnTop ? t.transferPopup.unpinOnTop : t.transferPopup.pinOnTop}
            aria-label={pinnedOnTop ? t.transferPopup.unpinOnTop : t.transferPopup.pinOnTop}
            className={`w-7 h-7 rounded-md flex items-center justify-center transition-colors cursor-pointer ${
              pinnedOnTop
                ? "bg-indigo-500/20 text-aurora-cyan border border-indigo-400/40"
                : "text-fg-muted hover:text-fg hover:bg-subtle/80"
            }`}
          >
            {pinnedOnTop ? <Pin className="w-3.5 h-3.5" /> : <PinOff className="w-3.5 h-3.5" />}
          </button>

          <button
            type="button"
            onClick={() => void tauriClient.revealMainWindow(task.id)}
            title={t.transferPopup.openMainStudio}
            aria-label={t.transferPopup.openMainStudio}
            className="w-7 h-7 rounded-md flex items-center justify-center text-fg-muted hover:text-fg hover:bg-subtle/80 transition-colors cursor-pointer"
          >
            <AppWindow className="w-3.5 h-3.5" />
          </button>

          <WindowControls compact hideMaximize />
        </div>
      </div>

      {/* Content */}
      <div className="relative z-10 flex-1 overflow-y-auto p-4 space-y-3.5">
        {tab === "status" && (
          <>
            {/* IDM-Style Completion Banner */}
            {task.status === "completed" && (
              <div className="p-3.5 rounded-xl bg-emerald/14 border border-emerald/40 flex flex-wrap items-center justify-between gap-3">
                <div className="flex items-start gap-2.5 min-w-0">
                  <CheckCircle2 className="w-5 h-5 text-emerald shrink-0 mt-0.5" />
                  <div className="min-w-0">
                    <div className="font-bold text-fg text-xs">
                      {t.transferPopup.completedBannerTitle}
                    </div>
                    <div className="font-mono text-[10.5px] text-fg-secondary truncate mt-0.5">
                      {t.transferPopup.completedBannerSavedAt}{" "}
                      <span className="text-fg">{task.saveDir}</span>
                    </div>
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => {
                    void tauriClient.openTaskFile(task.id).catch((err) => {
                      setStatusFeedback({
                        tone: "err",
                        text: formatIpcError(err, "Failed to open file"),
                      });
                    });
                  }}
                  className="px-3.5 py-1.5 rounded-lg aurora-cta font-semibold flex items-center gap-1.5 shrink-0 cursor-pointer"
                >
                  <ExternalLink className="w-3.5 h-3.5" />
                  <span>{t.transferPopup.openFileBtn}</span>
                </button>
              </div>
            )}

            {/* Failure Banner */}
            {task.status === "failed" && (
              <div className="p-3 rounded-xl bg-crimson/14 border border-crimson/40 text-crimson flex items-start justify-between gap-3">
                <div className="flex items-start gap-2 min-w-0">
                  <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" />
                  <p className="font-mono text-[11px] break-words">
                    {task.errorMessage || t.table.statusFailed}
                  </p>
                </div>
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      await tauriClient.resumeDownload(task.id);
                      await refreshTasksAndQueues();
                    } catch (err) {
                      setStatusFeedback({
                        tone: "err",
                        text: formatIpcError(err, "Failed to retry download"),
                      });
                    }
                  }}
                  className="px-3 py-1 rounded-lg bg-crimson text-white font-semibold flex items-center gap-1 shrink-0 cursor-pointer"
                >
                  <RotateCcw className="w-3 h-3" />
                  <span>{t.transferPopup.retryDownload}</span>
                </button>
              </div>
            )}

            {/* Master IDM Progress Bar */}
            <div className="p-3 rounded-xl glass-card space-y-2">
              <div className="flex items-center justify-between gap-2 text-[11px] font-mono">
                <span className="text-fg-secondary truncate">
                  {formatBytes(task.downloadedBytes)} / {formatBytes(task.totalBytes)}
                </span>
                <span className="font-bold text-aurora-cyan tabular-nums shrink-0">
                  {pct.toFixed(1)}%
                </span>
              </div>
              <div className="h-2.5 w-full rounded-full bg-subtle/80 border border-hairline/70 overflow-hidden">
                <div
                  className={`h-full rounded-full bg-gradient-to-r transition-[width] duration-150 ${progressBarGradient}`}
                  style={{ width: `${Math.max(0, Math.min(100, pct))}%` }}
                />
              </div>
            </div>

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
              <SpeedSparkline samples={samples} height={62} showGrid />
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
            <div
              onClick={() => {
                autoCloseDirtyRef.current = true;
                setAutoCloseOnComplete(!autoCloseOnComplete);
              }}
              className="flex items-center justify-between py-2.5 cursor-pointer"
            >
              <span className="text-fg font-medium">
                {t.transferPopup.autoCloseOnComplete}
              </span>
              <GlassSwitch
                tone="cobalt"
                checked={autoCloseOnComplete}
                onChange={(v) => {
                  autoCloseDirtyRef.current = true;
                  setAutoCloseOnComplete(v);
                }}
              />
            </div>
          </div>
        )}

        {statusFeedback && (
          <p
            className={`text-[11px] font-mono px-1 ${
              statusFeedback.tone === "err" ? "text-crimson" : "text-emerald"
            }`}
          >
            {statusFeedback.text}
          </p>
        )}
      </div>

      {/* Footer Actions */}
      <div className="relative z-20 px-4 py-2.5 glass-drawer flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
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

          {task.status === "completed" && (
            <button
              type="button"
              onClick={() => {
                void tauriClient.openTaskFile(task.id).catch((err) => {
                  setStatusFeedback({
                    tone: "err",
                    text: formatIpcError(err, "Failed to open file"),
                  });
                });
              }}
              className="px-3.5 py-1.5 rounded-lg aurora-cta font-semibold flex items-center gap-1.5 cursor-pointer"
            >
              <ExternalLink className="w-3.5 h-3.5" />
              <span>{t.transferPopup.openFileBtn}</span>
            </button>
          )}
        </div>

        <div className="flex items-center gap-2">
          {task.status === "downloading" || task.status === "probing" ? (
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
            title={t.transferPopup.closeWindowHint}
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
