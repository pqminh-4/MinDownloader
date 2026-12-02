import React from "react";
import { motion } from "motion/react";
import {
  Archive,
  CheckCircle2,
  Clock,
  Download,
  File,
  FileText,
  Film,
  HardDrive,
  Inbox,
  Music,
  Play,
  PlugZap,
  Square,
  Terminal,
} from "lucide-react";
import { useI18n } from "../hooks/useI18n";
import { isTauriRuntime, tauriClient } from "../services/tauriClient";
import { useStudioStore, type CategoryFilter } from "../stores/useStudioStore";
import {
  formatIpcError,
  formatSpeed,
  formatSpeedParts,
} from "../utils/formatters";
import { SpeedSparkline } from "./SpeedSparkline";
import { handleSpotlightMove } from "./ui/spotlight";

export const SmartSidebar: React.FC = () => {
  const { t } = useI18n();

  const tasks = useStudioStore((s) => s.tasks);
  const queues = useStudioStore((s) => s.queues);
  const settings = useStudioStore((s) => s.settings);
  const rpcStatus = useStudioStore((s) => s.rpcStatus);
  const activeCategory = useStudioStore((s) => s.activeCategory);
  const activeQueueFilter = useStudioStore((s) => s.activeQueueFilter);
  const setActiveCategory = useStudioStore((s) => s.setActiveCategory);
  const setActiveQueueFilter = useStudioStore((s) => s.setActiveQueueFilter);
  const openQueueModal = useStudioStore((s) => s.openQueueModal);
  const openSettingsModal = useStudioStore((s) => s.openSettingsModal);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const pushToast = useStudioStore((s) => s.pushToast);

  const totalDownloadSpeedBps = useStudioStore((s) => s.totalDownloadSpeedBps);
  const peakSpeedBps = useStudioStore((s) => s.peakSpeedBps);
  const speedHistory = useStudioStore((s) => s.speedHistory);

  const activeCount = tasks.filter(
    (x) =>
      x.status === "downloading" ||
      x.status === "probing" ||
      x.status === "merging_media" ||
      x.status === "verifying_checksum"
  ).length;
  const completedCount = tasks.filter((x) => x.status === "completed").length;

  const countByCategory = (cat: string) =>
    tasks.filter((x) => x.category === cat).length;

  const categories: {
    id: CategoryFilter;
    label: string;
    count: number;
    icon: React.ReactNode;
  }[] = [
    {
      id: "all",
      label: t.sidebar.catAll,
      count: tasks.length,
      icon: <Inbox className="w-3.5 h-3.5 text-cobalt-hover" />,
    },
    {
      id: "active",
      label: t.sidebar.catActive,
      count: activeCount,
      icon: <Download className="w-3.5 h-3.5 text-emerald" />,
    },
    {
      id: "completed",
      label: t.sidebar.catCompleted,
      count: completedCount,
      icon: <CheckCircle2 className="w-3.5 h-3.5 text-emerald" />,
    },
    {
      id: "compressed",
      label: t.sidebar.catCompressed,
      count: countByCategory("compressed"),
      icon: <Archive className="w-3.5 h-3.5 text-amber" />,
    },
    {
      id: "programs",
      label: t.sidebar.catPrograms,
      count: countByCategory("programs"),
      icon: <Terminal className="w-3.5 h-3.5 text-aurora-cyan" />,
    },
    {
      id: "video",
      label: t.sidebar.catVideo,
      count: countByCategory("video"),
      icon: <Film className="w-3.5 h-3.5 text-violet" />,
    },
    {
      id: "music",
      label: t.sidebar.catMusic,
      count: countByCategory("music"),
      icon: <Music className="w-3.5 h-3.5 text-cyan-400" />,
    },
    {
      id: "documents",
      label: t.sidebar.catDocuments,
      count: countByCategory("documents"),
      icon: <FileText className="w-3.5 h-3.5 text-fg-muted" />,
    },
    {
      id: "other",
      label: t.sidebar.catOther,
      count: countByCategory("other"),
      icon: <File className="w-3.5 h-3.5 text-fg-muted" />,
    },
  ];

  const handleToggleQueueRunning = async (
    e: React.MouseEvent,
    queueId: string,
    currentlyRunning: boolean
  ) => {
    e.stopPropagation();
    try {
      if (currentlyRunning) {
        await tauriClient.stopQueue(queueId);
      } else {
        await tauriClient.startQueue(queueId);
      }
      await refreshTasksAndQueues();
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to update queue state"));
    }
  };

  const speedParts = formatSpeedParts(totalDownloadSpeedBps);
  const activeSockets = tasks.reduce((sum, task) => sum + task.activeConnections, 0);
  const rpcPreviewMode = !isTauriRuntime();
  const rpcOnline = !rpcPreviewMode && Boolean(rpcStatus?.running);
  const rpcDisplayPort = rpcStatus?.boundPort ?? settings.rpcPort;

  return (
    <aside className="w-56 xl:w-60 shrink-0 glass-sidebar flex flex-col justify-between overflow-y-auto">
      <div className="p-2.5 flex flex-col gap-3.5">
        {/* Extension Bridge Spotlight Card */}
        <button
          type="button"
          onMouseMove={handleSpotlightMove}
          onClick={() => openSettingsModal("extension")}
          className="w-full px-2.5 py-2 rounded-xl glass-card-interactive glass-spotlight flex items-center justify-between cursor-pointer text-left"
        >
          <div className="flex items-center gap-2 min-w-0">
            <span className="relative flex h-2.5 w-2.5 shrink-0 items-center justify-center">
              {rpcOnline && (
                <span className="animate-ping absolute inline-flex h-full w-full rounded-full bg-emerald opacity-60" />
              )}
              <span
                className={`relative inline-flex rounded-full h-2 w-2 ${
                  rpcOnline
                    ? "bg-emerald shadow-[0_0_8px_#10B981]"
                    : rpcPreviewMode
                      ? "bg-amber shadow-[0_0_8px_#F59E0B]"
                      : "bg-crimson shadow-[0_0_8px_#F43F5E]"
                }`}
              />
            </span>
            <div className="flex flex-col min-w-0">
              <span className="text-[11px] font-semibold text-fg flex items-center gap-1 truncate">
                <PlugZap className="w-3 h-3 text-aurora-cyan shrink-0" />
                {t.sidebar.extBridge}
              </span>
              <span className="text-[10px] font-mono text-fg-muted">
                127.0.0.1:{rpcDisplayPort}
              </span>
            </div>
          </div>
          <span
            className={`px-1.5 py-0.5 rounded-md text-[9px] font-mono font-bold border shrink-0 ${
              rpcOnline
                ? "bg-emerald/14 text-emerald border-emerald/30"
                : rpcPreviewMode
                  ? "bg-amber/14 text-amber border-amber/30"
                  : "bg-crimson/14 text-crimson border-crimson/30"
            }`}
          >
            {rpcOnline
              ? t.sidebar.extConnected
              : rpcPreviewMode
                ? t.sidebar.extPreview
                : t.sidebar.extOffline}
          </span>
        </button>

        {/* Smart Categories with Smooth Spring Active Indicator */}
        <div className="flex flex-col gap-0.5">
          <div className="px-2.5 py-1 text-[10px] font-mono uppercase tracking-[0.09em] text-fg-muted font-semibold">
            {t.sidebar.smartCategories}
          </div>
          {categories.map((cat) => {
            const isSelected = activeQueueFilter === null && activeCategory === cat.id;
            return (
              <button
                key={cat.id}
                type="button"
                onClick={() => setActiveCategory(cat.id)}
                className={`relative w-full flex items-center justify-between px-2.5 py-1.5 rounded-lg text-xs transition-colors cursor-pointer ${
                  isSelected
                    ? "text-fg font-semibold"
                    : "text-fg-secondary hover:bg-elevated/60 hover:text-fg"
                }`}
              >
                {isSelected && (
                  <motion.div
                    layoutId="sidebar-category-active"
                    transition={{ type: "spring", stiffness: 480, damping: 34 }}
                    className="absolute inset-0 rounded-lg bg-gradient-to-r from-indigo-500/20 via-sky-500/12 to-transparent border border-indigo-400/35 shadow-[inset_0_1px_0_rgba(255,255,255,0.14)]"
                  >
                    <span className="absolute left-0 top-1.5 bottom-1.5 w-[2.5px] rounded-r-full bg-gradient-to-b from-indigo-400 via-sky-400 to-violet-400 shadow-[0_0_10px_rgba(56,189,248,0.8)]" />
                  </motion.div>
                )}

                <span className="relative z-10 flex items-center gap-2 min-w-0">
                  <span>{cat.icon}</span>
                  <span className="truncate">{cat.label}</span>
                </span>
                <span
                  className={`relative z-10 font-mono text-[10px] px-1.5 py-0.5 rounded-md tabular-nums ${
                    isSelected
                      ? "bg-indigo-500/25 text-fg border border-indigo-400/30 font-bold"
                      : "bg-elevated/80 text-fg-muted"
                  }`}
                >
                  {cat.count}
                </span>
              </button>
            );
          })}
        </div>

        {/* Queue Quick Switcher */}
        <div className="flex flex-col gap-1.5 pt-2 border-t border-hairline">
          <div className="px-2 py-0.5 flex items-center justify-between">
            <span className="text-[10px] font-mono uppercase tracking-[0.09em] text-fg-muted font-semibold">
              {t.sidebar.queuesHeader}
            </span>
            <button
              type="button"
              onClick={() => openQueueModal()}
              className="text-[10px] font-mono text-aurora-cyan hover:underline cursor-pointer"
            >
              {t.sidebar.manageQueues}
            </button>
          </div>

          {queues.map((q) => {
            const selected = activeQueueFilter === q.id;
            const qTaskCount = tasks.filter((x) => x.queueId === q.id).length;
            return (
              <div
                key={q.id}
                onMouseMove={handleSpotlightMove}
                onClick={() => setActiveQueueFilter(selected ? null : q.id)}
                className={`p-2.5 rounded-xl glass-spotlight border transition-all cursor-pointer flex flex-col gap-1.5 ${
                  selected
                    ? "bg-indigo-500/14 border-indigo-400/50 shadow-[0_0_18px_-4px_rgba(99,102,241,0.35)]"
                    : "glass-card-interactive"
                }`}
              >
                <div className="flex items-center justify-between gap-1.5">
                  <span className="text-xs font-semibold text-fg truncate flex items-center gap-1.5">
                    <Clock
                      className={`w-3.5 h-3.5 shrink-0 ${
                        q.isRunning ? "text-emerald" : "text-amber"
                      }`}
                    />
                    <span className="truncate">{q.name}</span>
                  </span>

                  <button
                    type="button"
                    onClick={(e) => void handleToggleQueueRunning(e, q.id, q.isRunning)}
                    title={q.isRunning ? t.sidebar.stopQueue : t.sidebar.startQueue}
                    className={`p-1 rounded-md border transition-colors cursor-pointer shrink-0 ${
                      q.isRunning
                        ? "bg-emerald/15 border-emerald/35 text-emerald hover:bg-emerald/25"
                        : "bg-elevated/80 border-hairline text-fg-secondary hover:text-emerald hover:border-emerald/40"
                    }`}
                  >
                    {q.isRunning ? (
                      <Square className="w-2.5 h-2.5 fill-current" />
                    ) : (
                      <Play className="w-2.5 h-2.5 fill-current" />
                    )}
                  </button>
                </div>

                <div className="flex items-center justify-between text-[10px] font-mono text-fg-muted tabular-nums">
                  <span>
                    {qTaskCount} {t.sidebar.tasksCount} • max {q.maxConcurrent}
                  </span>
                  <span
                    className={
                      q.isRunning
                        ? "text-emerald font-semibold"
                        : q.enabledSchedule
                          ? "text-amber font-semibold"
                          : "text-fg-muted"
                    }
                  >
                    {q.isRunning
                      ? t.sidebar.queueRunning
                      : q.enabledSchedule
                        ? `${q.startTime ?? "00:00"}`
                        : t.sidebar.queueStopped}
                  </span>
                </div>
              </div>
            );
          })}
        </div>
      </div>

      {/* Bottom Live Network Throughput Hero Card */}
      <div className="p-2.5">
        <div className="p-2.5 rounded-xl glass-card aurora-border-subtle aurora-top-beam flex flex-col gap-2">
          <div className="flex items-center justify-between gap-1.5 min-w-0">
            <span className="text-[9px] font-mono uppercase tracking-[0.07em] text-fg-muted font-semibold truncate">
              {t.sidebar.liveThroughput}
            </span>
            <span className="text-[8.5px] font-mono px-1.5 py-0.5 rounded-md bg-elevated/80 border border-hairline text-fg-muted flex items-center gap-1 whitespace-nowrap shrink-0">
              <HardDrive className="w-2.5 h-2.5 text-aurora-cyan shrink-0" />
              .minpart
            </span>
          </div>

          <div className="flex items-baseline justify-between tabular-nums">
            <div className="flex items-baseline gap-1 font-mono">
              <span className="text-xl font-bold tracking-tight text-emerald drop-shadow-[0_0_12px_rgba(16,185,129,0.28)]">
                {speedParts.value}
              </span>
              <span className="text-xs text-emerald/80 font-medium">
                {speedParts.unit}
              </span>
            </div>
            <div className="text-right font-mono">
              <span className="block text-[9px] text-fg-muted">
                {t.sidebar.peakSession}
              </span>
              <span className="text-[11px] font-bold text-aurora-cyan">
                {formatSpeed(peakSpeedBps)}
              </span>
            </div>
          </div>

          <SpeedSparkline samples={speedHistory} height={48} accent="emerald" />

          <div className="flex items-center justify-between text-[10px] font-mono text-fg-muted tabular-nums pt-0.5">
            <span>{t.sidebar.activeSockets}:</span>
            <span className="text-fg font-semibold">{activeSockets} HTTP/2+3</span>
          </div>
        </div>
      </div>
    </aside>
  );
};
