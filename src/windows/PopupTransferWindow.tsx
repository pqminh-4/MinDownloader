import React, { useEffect, useRef, useState } from "react";
import { getCurrentWindow, ProgressBarStatus } from "@tauri-apps/api/window";
import {
  Activity,
  AlertTriangle,
  AppWindow,
  CheckCircle2,
  ExternalLink,
  FolderOpen,
  Gauge,
  Grid,
  Loader2,
  Pause,
  Pin,
  PinOff,
  Play,
  RotateCcw,
  Sliders,
  Terminal,
  X,
} from "lucide-react";
import type { DownloadTaskSnapshot } from "../types/ipc";
import { ConnectionLog } from "../components/ConnectionLog";
import { SegmentMapBar } from "../components/SegmentMapBar";
import { SpeedSparkline } from "../components/SpeedSparkline";
import { GlassSwitch } from "../components/ui/GlassSwitch";
import { HeroProgressCard } from "../components/ui/HeroProgressCard";
import { WindowControls } from "../components/ui/WindowControls";
import { useI18n } from "../hooks/useI18n";
import { isTauriRuntime, tauriClient } from "../services/tauriClient";
import { useStudioStore } from "../stores/useStudioStore";
import {
  bpsToMbpsString,
  computeProgressPercent,
  extractDomain,
  formatIpcError,
  formatSpeed,
  parseMbpsToBps,
} from "../utils/formatters";

const EMPTY_LOGS: never[] = [];

export const PopupTransferWindow: React.FC<{
  taskId: string | null;
  initialTask?: DownloadTaskSnapshot | null;
}> = ({ taskId, initialTask = null }) => {
  const { t } = useI18n();
  const initialized = useStudioStore((s) => s.initialized);
  const autoCloseSetting = useStudioStore(
    (s) => s.settings.autoCloseTransferOnComplete
  );

  // Scoped subscription: only tracks this popup's task instead of entire tasks list
  const liveTask = useStudioStore((s) => {
    if (taskId) return s.tasksById[taskId] ?? null;
    return (
      s.tasks.find((x) => x.status === "downloading") ?? s.tasks[0] ?? null
    );
  });
  const task = liveTask ?? initialTask;
  const resolvedId = task?.id ?? "";

  const samples = useStudioStore(
    (s) => s.taskSpeedHistory[resolvedId] ?? undefined
  );
  const logs = useStudioStore((s) => s.taskLogs[resolvedId] ?? EMPTY_LOGS);
  const loadTaskLogs = useStudioStore((s) => s.loadTaskLogs);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);

  const [tab, setTab] = useState<"status" | "speed" | "post">("status");
  const [detailView, setDetailView] = useState<"segments" | "logs">("segments");
  const [autoOpenFile, setAutoOpenFile] = useState(false);
  const [autoOpenFolder, setAutoOpenFolder] = useState(false);
  const [autoCloseOnComplete, setAutoCloseOnComplete] =
    useState(autoCloseSetting);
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

  useEffect(() => {
    if (!autoCloseDirtyRef.current) {
      setAutoCloseOnComplete(autoCloseSetting);
    }
  }, [autoCloseSetting]);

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

  // Live Windows Taskbar progress overlay & dynamic window title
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

  // Post-completion actions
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
      <div className="h-screen w-screen aurora-shell-bg text-fg flex flex-col overflow-hidden text-xs relative border border-hairline">
        <div
          data-tauri-drag-region
          className="h-11 px-3.5 glass-topbar flex items-center justify-between gap-2 shrink-0"
        >
          <span
            data-tauri-drag-region
            className="font-semibold text-fg tracking-tight"
          >
            Min Downloader
          </span>
          <WindowControls compact hideMaximize />
        </div>
        <div className="flex-1 flex flex-col items-center justify-center gap-3 p-6 text-fg-muted">
          {!initialized ? (
            <>
              <Loader2 className="w-5 h-5 text-cobalt-hover animate-spin" />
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

  const effectiveSamples = samples ?? [task.speedBps, task.speedBps];
  const domain = extractDomain(task.url);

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
      ? "bg-emerald"
      : task.status === "completed"
        ? "bg-emerald"
        : task.status === "failed"
          ? "bg-crimson"
          : task.status === "merging_media" || task.status === "verifying_checksum"
            ? "bg-violet"
            : "bg-amber";

  return (
    <div className="h-screen w-screen aurora-shell-bg text-fg flex flex-col overflow-hidden text-xs relative border border-hairline">
      {/* Compact Frameless Drag Titlebar */}
      <div
        data-tauri-drag-region
        className="h-11 px-3.5 glass-topbar flex items-center justify-between gap-2.5 shrink-0"
      >
        <div data-tauri-drag-region className="flex items-center gap-2 min-w-0 flex-1">
          <span className={`w-2 h-2 rounded-full shrink-0 ${statusDotClass}`} />
          <div data-tauri-drag-region className="min-w-0">
            <div
              data-tauri-drag-region
              className="font-semibold text-[12.5px] text-fg truncate leading-tight"
              title={task.fileName}
            >
              {task.fileName}
            </div>
            <div
              data-tauri-drag-region
              className="font-mono text-[10px] text-fg-muted truncate leading-tight"
              title={task.url}
            >
              {domain}
            </div>
          </div>
        </div>

        <div className="flex items-center gap-1 shrink-0">
          <div className="flex items-center gap-0.5 p-0.5 rounded-lg bg-[var(--bg-elevated)] border border-hairline">
            {popupTabs.map((item) => {
              const active = tab === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setTab(item.id)}
                  className={`px-2 py-1 rounded-md text-[11px] font-medium flex items-center gap-1 transition-colors cursor-pointer ${
                    active
                      ? "bg-[var(--bg-surface)] text-fg shadow-xs"
                      : "text-fg-muted hover:text-fg"
                  }`}
                >
                  <span className={active ? "text-cobalt-hover" : ""}>
                    {item.icon}
                  </span>
                  <span className="hidden sm:inline">{item.label}</span>
                </button>
              );
            })}
          </div>

          <button
            type="button"
            onClick={() => void handleTogglePin()}
            title={
              pinnedOnTop
                ? t.transferPopup.unpinOnTop
                : t.transferPopup.pinOnTop
            }
            aria-label={
              pinnedOnTop
                ? t.transferPopup.unpinOnTop
                : t.transferPopup.pinOnTop
            }
            className={`w-7 h-7 rounded-md flex items-center justify-center transition-colors cursor-pointer ${
              pinnedOnTop
                ? "bg-[var(--accent-soft)] text-cobalt-hover"
                : "icon-btn-ghost"
            }`}
          >
            {pinnedOnTop ? (
              <Pin className="w-3.5 h-3.5" />
            ) : (
              <PinOff className="w-3.5 h-3.5" />
            )}
          </button>

          <button
            type="button"
            onClick={() => void tauriClient.revealMainWindow(task.id)}
            title={t.transferPopup.openMainStudio}
            aria-label={t.transferPopup.openMainStudio}
            className="w-7 h-7 icon-btn-ghost cursor-pointer"
          >
            <AppWindow className="w-3.5 h-3.5" />
          </button>

          <WindowControls compact hideMaximize />
        </div>
      </div>

      {/* Main Transfer Body */}
      <div className="flex-1 overflow-y-auto p-3.5 space-y-3">
        {tab === "status" && (
          <>
            {task.status === "completed" && (
              <div className="p-3 rounded-xl bg-emerald/10 border border-emerald/30 flex items-center justify-between gap-3">
                <div className="flex items-center gap-2.5 min-w-0">
                  <CheckCircle2 className="w-4 h-4 text-emerald shrink-0" />
                  <div className="min-w-0">
                    <div className="font-semibold text-fg text-xs">
                      {t.transferPopup.completedBannerTitle}
                    </div>
                    <div className="font-mono text-[10.5px] text-fg-secondary truncate">
                      {task.saveDir}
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
                  className="px-3 py-1.5 rounded-lg aurora-cta text-xs font-medium flex items-center gap-1.5 shrink-0 cursor-pointer"
                >
                  <ExternalLink className="w-3.5 h-3.5" />
                  <span>{t.transferPopup.openFileBtn}</span>
                </button>
              </div>
            )}

            {task.status === "failed" && (
              <div className="p-3 rounded-xl bg-crimson/10 border border-crimson/30 text-crimson flex items-center justify-between gap-3">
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
                  className="px-3 py-1.5 rounded-lg bg-[var(--btn-crimson-bg)] text-white font-medium flex items-center gap-1 shrink-0 cursor-pointer"
                >
                  <RotateCcw className="w-3 h-3" />
                  <span>{t.transferPopup.retryDownload}</span>
                </button>
              </div>
            )}

            {/* Unified Hero Progress Card (Smooth Liquid Bar + Canvas Segment Ribbon) */}
            <HeroProgressCard task={task} />

            {/* Crisp Canvas Speed Sparkline */}
            <SpeedSparkline
              samples={effectiveSamples}
              height={58}
              accent="emerald"
              showGrid
            />

            {/* Clean Switchable Telemetry Detail Card (Worker Lanes vs Connection Logs) */}
            <div className="rounded-xl glass-card overflow-hidden">
              <div className="px-3 py-2 border-b border-hairline flex items-center justify-between gap-2">
                <div className="flex items-center gap-1 p-0.5 rounded-lg bg-[var(--bg-elevated)] border border-hairline">
                  <button
                    type="button"
                    onClick={() => setDetailView("segments")}
                    className={`px-2.5 py-1 rounded-md text-[11px] font-medium flex items-center gap-1.5 transition-colors cursor-pointer ${
                      detailView === "segments"
                        ? "bg-[var(--bg-surface)] text-fg shadow-xs"
                        : "text-fg-muted hover:text-fg"
                    }`}
                  >
                    <Grid className="w-3 h-3" />
                    <span>{t.inspector.shortTabSegments}</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => setDetailView("logs")}
                    className={`px-2.5 py-1 rounded-md text-[11px] font-medium flex items-center gap-1.5 transition-colors cursor-pointer ${
                      detailView === "logs"
                        ? "bg-[var(--bg-surface)] text-fg shadow-xs"
                        : "text-fg-muted hover:text-fg"
                    }`}
                  >
                    <Terminal className="w-3 h-3" />
                    <span>{t.inspector.shortTabLogs}</span>
                  </button>
                </div>

                <span className="font-mono text-[10px] text-fg-muted tabular-nums">
                  {task.activeConnections}/{task.maxConnections}{" "}
                  {t.app.threads.toLowerCase()}
                </span>
              </div>

              <div className="p-3">
                {detailView === "segments" ? (
                  <SegmentMapBar task={task} compact hideRibbon />
                ) : (
                  <ConnectionLog task={task} logs={logs} layout="split" />
                )}
              </div>
            </div>
          </>
        )}

        {tab === "speed" && (
          <div className="p-4 rounded-xl glass-card space-y-3">
            <p className="text-fg-secondary">
              {t.transferPopup.taskSpeedLimitDesc}
            </p>
            <div className="flex items-center gap-2">
              <input
                type="number"
                min={0}
                step={0.5}
                placeholder={t.addModal.speedLimitPlaceholder}
                value={limitMbps}
                onChange={(e) => setLimitMbps(e.target.value)}
                className="w-36 px-3 py-1.5 rounded-lg glass-input font-mono text-xs text-fg focus:outline-none"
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
                      text: bps
                        ? `${bpsToMbpsString(bps)} MB/s`
                        : t.transferPopup.unlimitedLabel,
                    });
                  } catch (err) {
                    setStatusFeedback({
                      tone: "err",
                      text: formatIpcError(err, "Failed to update speed limit"),
                    });
                  }
                }}
                className="px-3.5 py-1.5 rounded-lg aurora-cta font-medium cursor-pointer"
              >
                {t.transferPopup.applyLimit}
              </button>
            </div>
          </div>
        )}

        {tab === "post" && (
          <div className="p-4 rounded-xl glass-card divide-y divide-hairline">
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

      {/* Clean Minimal Footer */}
      <div className="px-3.5 py-2.5 glass-drawer border-t border-hairline flex items-center justify-between gap-2 shrink-0">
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
            <FolderOpen className="w-3.5 h-3.5 text-fg-secondary" />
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
              className="px-3 py-1.5 rounded-lg aurora-cta font-medium flex items-center gap-1.5 cursor-pointer"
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
              className="px-3 py-1.5 rounded-lg bg-amber/12 hover:bg-amber/20 border border-amber/30 text-amber font-medium flex items-center gap-1.5 transition-colors cursor-pointer"
            >
              <Pause className="w-3.5 h-3.5" />
              <span>{t.toolbar.pause}</span>
            </button>
          ) : task.status === "completed" ? (
            <span className="px-3 py-1.5 rounded-lg bg-emerald/12 text-emerald font-medium flex items-center gap-1.5">
              <CheckCircle2 className="w-3.5 h-3.5" />
              <span>{t.table.statusCompleted}</span>
            </span>
          ) : task.status === "merging_media" ||
            task.status === "verifying_checksum" ? (
            <span className="px-3 py-1.5 rounded-lg bg-violet/12 text-violet font-medium">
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
              className="px-3 py-1.5 rounded-lg aurora-cta font-medium flex items-center gap-1.5 cursor-pointer"
            >
              <Play className="w-3.5 h-3.5" />
              <span>{t.toolbar.resume}</span>
            </button>
          )}

          <button
            type="button"
            title={t.transferPopup.closeWindowHint}
            onClick={() => void tauriClient.closeCurrentWindow()}
            className="px-3 py-1.5 rounded-lg glass-card-interactive text-fg-secondary hover:text-fg flex items-center gap-1 cursor-pointer"
          >
            <X className="w-3.5 h-3.5" />
            <span>{t.transferPopup.closeWindow}</span>
          </button>
        </div>
      </div>
    </div>
  );
};
