import React from "react";
import {
  Archive,
  CheckCircle2,
  Clock,
  Download,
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
import { tauriClient } from "../services/tauriClient";
import { useStudioStore, type CategoryFilter } from "../stores/useStudioStore";
import { formatSpeed, formatSpeedParts } from "../utils/formatters";
import { SpeedSparkline } from "./SpeedSparkline";

export const SmartSidebar: React.FC = () => {
  const { t } = useI18n();

  const tasks = useStudioStore((s) => s.tasks);
  const queues = useStudioStore((s) => s.queues);
  const settings = useStudioStore((s) => s.settings);
  const activeCategory = useStudioStore((s) => s.activeCategory);
  const activeQueueFilter = useStudioStore((s) => s.activeQueueFilter);
  const setActiveCategory = useStudioStore((s) => s.setActiveCategory);
  const setActiveQueueFilter = useStudioStore((s) => s.setActiveQueueFilter);
  const openQueueModal = useStudioStore((s) => s.openQueueModal);
  const openSettingsModal = useStudioStore((s) => s.openSettingsModal);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);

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
      icon: <Inbox className="w-3.5 h-3.5 text-cobalt" />,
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
      icon: <Terminal className="w-3.5 h-3.5 text-cobalt" />,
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
      icon: <Music className="w-3.5 h-3.5 text-cyan-500" />,
    },
    {
      id: "documents",
      label: t.sidebar.catDocuments,
      count: countByCategory("documents"),
      icon: <FileText className="w-3.5 h-3.5 text-fg-muted" />,
    },
  ];

  const handleToggleQueueRunning = async (
    e: React.MouseEvent,
    queueId: string,
    currentlyRunning: boolean
  ) => {
    e.stopPropagation();
    if (currentlyRunning) {
      await tauriClient.stopQueue(queueId);
    } else {
      await tauriClient.startQueue(queueId);
    }
    await refreshTasksAndQueues();
  };

  const speedParts = formatSpeedParts(totalDownloadSpeedBps);
  const activeSockets = tasks.reduce((sum, task) => sum + task.activeConnections, 0);

  return (
    <aside className="w-60 lg:w-64 shrink-0 bg-surface border-r border-hairline flex flex-col justify-between overflow-y-auto">
      <div className="p-2.5 flex flex-col gap-3">
        {/* Extension Bridge Badge */}
        <button
          type="button"
          onClick={() => openSettingsModal("extension")}
          className="w-full px-2.5 py-2 rounded-md bg-elevated hover:bg-subtle border border-hairline flex items-center justify-between transition-colors cursor-pointer text-left"
        >
          <div className="flex items-center gap-2 min-w-0">
            <span className="relative flex h-2 w-2 shrink-0">
              <span className="animate-ping absolute inline-flex h-full w-full rounded-full bg-emerald opacity-75" />
              <span className="relative inline-flex rounded-full h-2 w-2 bg-emerald" />
            </span>
            <div className="flex flex-col min-w-0">
              <span className="text-[11px] font-semibold text-fg flex items-center gap-1 truncate">
                <PlugZap className="w-3 h-3 text-cobalt shrink-0" />
                {t.sidebar.extBridge}
              </span>
              <span className="text-[10px] font-mono text-fg-muted">
                127.0.0.1:{settings.rpcPort}
              </span>
            </div>
          </div>
          <span className="px-1.5 py-0.5 rounded text-[9px] font-mono font-bold bg-emerald/15 text-emerald border border-emerald/25 shrink-0">
            {t.sidebar.extConnected}
          </span>
        </button>

        {/* Smart Categories */}
        <div className="flex flex-col gap-0.5">
          <div className="px-2 py-1 text-[10px] font-mono uppercase tracking-wider text-fg-muted font-semibold">
            {t.sidebar.smartCategories}
          </div>
          {categories.map((cat) => {
            const isSelected = activeQueueFilter === null && activeCategory === cat.id;
            return (
              <button
                key={cat.id}
                type="button"
                onClick={() => setActiveCategory(cat.id)}
                className={`w-full flex items-center justify-between px-2.5 py-1.5 rounded text-xs transition-colors cursor-pointer ${
                  isSelected
                    ? "bg-cobalt text-white font-semibold shadow-xs"
                    : "text-fg-secondary hover:bg-elevated hover:text-fg"
                }`}
              >
                <span className="flex items-center gap-2 min-w-0">
                  <span className={isSelected ? "[&>svg]:!text-white" : ""}>
                    {cat.icon}
                  </span>
                  <span className="truncate">{cat.label}</span>
                </span>
                <span
                  className={`font-mono text-[10px] px-1.5 py-0.5 rounded tabular-nums ${
                    isSelected
                      ? "bg-white/20 text-white font-bold"
                      : "bg-elevated text-fg-muted"
                  }`}
                >
                  {cat.count}
                </span>
              </button>
            );
          })}
        </div>

        {/* Queue Quick Switcher */}
        <div className="flex flex-col gap-1 pt-1 border-t border-hairline">
          <div className="px-2 py-0.5 flex items-center justify-between">
            <span className="text-[10px] font-mono uppercase tracking-wider text-fg-muted font-semibold">
              {t.sidebar.queuesHeader}
            </span>
            <button
              type="button"
              onClick={() => openQueueModal()}
              className="text-[10px] font-mono text-cobalt hover:underline cursor-pointer"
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
                onClick={() => setActiveQueueFilter(selected ? null : q.id)}
                className={`p-2 rounded border transition-colors cursor-pointer flex flex-col gap-1 ${
                  selected
                    ? "bg-cobalt/10 border-cobalt"
                    : "bg-elevated/60 hover:bg-elevated border-hairline"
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
                    className={`p-1 rounded transition-colors cursor-pointer shrink-0 ${
                      q.isRunning
                        ? "bg-emerald/15 text-emerald hover:bg-emerald/25"
                        : "bg-subtle text-fg-secondary hover:text-emerald"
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

      {/* Bottom Live Network Throughput Card + 60-Sample Sparkline */}
      <div className="p-2.5 border-t border-hairline bg-elevated/50 flex flex-col gap-2">
        <div className="flex items-center justify-between">
          <span className="text-[10px] font-mono uppercase tracking-wider text-fg-muted font-semibold">
            {t.sidebar.liveThroughput}
          </span>
          <span className="text-[9px] font-mono px-1.5 py-0.5 rounded bg-surface border border-hairline text-fg-muted flex items-center gap-1">
            <HardDrive className="w-2.5 h-2.5 text-cobalt" />
            {t.sidebar.zeroMergeEngine}
          </span>
        </div>

        <div className="flex items-baseline justify-between tabular-nums">
          <div className="flex items-baseline gap-1 font-mono">
            <span className="text-xl font-bold tracking-tight text-emerald">
              {speedParts.value}
            </span>
            <span className="text-xs text-emerald/80 font-medium">
              {speedParts.unit}
            </span>
          </div>
          <div className="text-right font-mono">
            <span className="block text-[9.5px] text-fg-muted">
              {t.sidebar.peakSession}
            </span>
            <span className="text-[11px] font-bold text-cobalt">
              {formatSpeed(peakSpeedBps)}
            </span>
          </div>
        </div>

        <SpeedSparkline samples={speedHistory} height={46} accent="emerald" />

        <div className="flex items-center justify-between text-[10px] font-mono text-fg-muted tabular-nums">
          <span>{t.sidebar.activeSockets}:</span>
          <span className="text-fg font-semibold">{activeSockets} HTTP/2+3</span>
        </div>
      </div>
    </aside>
  );
};
