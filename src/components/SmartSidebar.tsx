import React from "react";
import { useShallow } from "zustand/react/shallow";
import {
  Archive,
  CheckCircle2,
  Clock,
  Download,
  File,
  FileText,
  Film,
  Inbox,
  Music,
  Play,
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
  localizeDefaultQueueName,
} from "../utils/formatters";
import { SpeedSparkline } from "./SpeedSparkline";

/**
 * Isolated Category Navigation: subscribes ONLY to shallow count snapshot so
 * 140ms byte/speed telemetry ticks never re-render the sidebar nav.
 */
const SidebarCategoryNav: React.FC = React.memo(() => {
  const { t } = useI18n();
  const activeCategory = useStudioStore((s) => s.activeCategory);
  const activeQueueFilter = useStudioStore((s) => s.activeQueueFilter);
  const setActiveCategory = useStudioStore((s) => s.setActiveCategory);

  const counts = useStudioStore(
    useShallow((s) => {
      let active = 0;
      let completed = 0;
      let compressed = 0;
      let programs = 0;
      let video = 0;
      let music = 0;
      let documents = 0;
      let other = 0;

      for (let i = 0; i < s.tasks.length; i++) {
        const task = s.tasks[i];
        if (
          task.status === "downloading" ||
          task.status === "probing" ||
          task.status === "merging_media" ||
          task.status === "verifying_checksum"
        ) {
          active += 1;
        } else if (task.status === "completed") {
          completed += 1;
        }
        switch (task.category) {
          case "compressed":
            compressed += 1;
            break;
          case "programs":
            programs += 1;
            break;
          case "video":
            video += 1;
            break;
          case "music":
            music += 1;
            break;
          case "documents":
            documents += 1;
            break;
          default:
            other += 1;
            break;
        }
      }
      return {
        all: s.tasks.length,
        active,
        completed,
        compressed,
        programs,
        video,
        music,
        documents,
        other,
      };
    })
  );

  const primaryItems: {
    id: CategoryFilter;
    label: string;
    count: number;
    icon: React.ReactNode;
    tint: string;
  }[] = [
    {
      id: "all",
      label: t.sidebar.catAll,
      count: counts.all,
      icon: <Inbox className="w-3.5 h-3.5" />,
      tint: "text-cobalt-hover",
    },
    {
      id: "active",
      label: t.sidebar.catActive,
      count: counts.active,
      icon: <Download className="w-3.5 h-3.5" />,
      tint: "text-emerald",
    },
    {
      id: "completed",
      label: t.sidebar.catCompleted,
      count: counts.completed,
      icon: <CheckCircle2 className="w-3.5 h-3.5" />,
      tint: "text-aurora-cyan",
    },
  ];

  const typeItems: {
    id: CategoryFilter;
    label: string;
    count: number;
    icon: React.ReactNode;
    tint: string;
  }[] = [
    {
      id: "compressed",
      label: t.sidebar.catCompressed.replace(/\s*\(.*\)$/, ""),
      count: counts.compressed,
      icon: <Archive className="w-3.5 h-3.5" />,
      tint: "text-amber",
    },
    {
      id: "programs",
      label: t.sidebar.catPrograms.replace(/\s*\(.*\)$/, ""),
      count: counts.programs,
      icon: <Terminal className="w-3.5 h-3.5" />,
      tint: "text-cobalt-hover",
    },
    {
      id: "video",
      label: t.sidebar.catVideo.replace(/\s*\(.*\)$/, ""),
      count: counts.video,
      icon: <Film className="w-3.5 h-3.5" />,
      tint: "text-violet",
    },
    {
      id: "music",
      label: t.sidebar.catMusic.replace(/\s*\(.*\)$/, ""),
      count: counts.music,
      icon: <Music className="w-3.5 h-3.5" />,
      tint: "text-aurora-cyan",
    },
    {
      id: "documents",
      label: t.sidebar.catDocuments.replace(/\s*\(.*\)$/, ""),
      count: counts.documents,
      icon: <FileText className="w-3.5 h-3.5" />,
      tint: "text-fg-secondary",
    },
    {
      id: "other",
      label: t.sidebar.catOther,
      count: counts.other,
      icon: <File className="w-3.5 h-3.5" />,
      tint: "text-fg-muted",
    },
  ];

  const renderItem = (item: (typeof primaryItems)[number]) => {
    const isSelected = activeQueueFilter === null && activeCategory === item.id;
    return (
      <button
        key={item.id}
        type="button"
        onClick={() => setActiveCategory(item.id)}
        className={`w-full flex items-center justify-between px-2.5 py-1.5 rounded-lg text-[12.5px] cursor-pointer ${
          isSelected
            ? "bg-[var(--accent-soft)] text-fg font-medium border border-[var(--accent-border)]"
            : "text-fg-secondary border border-transparent hover:bg-[var(--glass-row-hover)] hover:text-fg"
        }`}
      >
        <span className="flex items-center gap-2 min-w-0">
          <span className={isSelected ? item.tint : `${item.tint} opacity-80`}>
            {item.icon}
          </span>
          <span className="truncate">{item.label}</span>
        </span>
        {item.count > 0 && (
          <span
            className={`font-mono text-[10.5px] tabular-nums ${
              isSelected ? "text-cobalt-hover font-semibold" : "text-fg-muted"
            }`}
          >
            {item.count}
          </span>
        )}
      </button>
    );
  };

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-col gap-0.5">{primaryItems.map(renderItem)}</div>

      <div className="flex flex-col gap-0.5 pt-2.5 border-t border-hairline">
        <div className="px-2.5 pb-1 text-[10px] font-medium uppercase tracking-[0.06em] text-fg-muted">
          {t.sidebar.smartCategories}
        </div>
        {typeItems.map(renderItem)}
      </div>
    </div>
  );
});

SidebarCategoryNav.displayName = "SidebarCategoryNav";

/**
 * Isolated Queue List: subscribes only to queue metadata & per-queue counts.
 */
const SidebarQueueList: React.FC = React.memo(() => {
  const { t, lang } = useI18n();
  const queues = useStudioStore((s) => s.queues);
  const activeQueueFilter = useStudioStore((s) => s.activeQueueFilter);
  const setActiveQueueFilter = useStudioStore((s) => s.setActiveQueueFilter);
  const openQueueModal = useStudioStore((s) => s.openQueueModal);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const pushToast = useStudioStore((s) => s.pushToast);

  const queueCounts = useStudioStore(
    useShallow((s) => {
      const map: Record<string, number> = {};
      for (let i = 0; i < s.tasks.length; i++) {
        const qId = s.tasks[i].queueId;
        if (qId) {
          map[qId] = (map[qId] ?? 0) + 1;
        }
      }
      return map;
    })
  );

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

  return (
    <div className="flex flex-col gap-1 pt-2.5 border-t border-hairline">
      <div className="px-2.5 pb-0.5 flex items-center justify-between">
        <span className="text-[10px] font-medium uppercase tracking-[0.06em] text-fg-muted">
          {t.sidebar.queuesHeader}
        </span>
        <button
          type="button"
          onClick={() => openQueueModal()}
          className="text-[10.5px] text-cobalt-hover hover:underline cursor-pointer"
        >
          {t.sidebar.manageQueues}
        </button>
      </div>

      {queues.map((q) => {
        const selected = activeQueueFilter === q.id;
        const count = queueCounts[q.id] ?? 0;
        return (
          <div
            key={q.id}
            role="button"
            tabIndex={0}
            onClick={() => setActiveQueueFilter(selected ? null : q.id)}
            onKeyDown={(e) => {
              if (e.key === "Enter" || e.key === " ") {
                e.preventDefault();
                setActiveQueueFilter(selected ? null : q.id);
              }
            }}
            className={`group px-2.5 py-1.5 rounded-lg cursor-pointer flex items-center justify-between gap-1.5 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-cobalt/60 ${
              selected
                ? "bg-[var(--accent-soft)] text-fg"
                : "text-fg-secondary hover:bg-[var(--glass-row-hover)] hover:text-fg"
            }`}
          >
            <div className="flex items-center gap-2 min-w-0">
              <Clock
                className={`w-3.5 h-3.5 shrink-0 ${
                  q.isRunning
                    ? "text-emerald"
                    : q.enabledSchedule
                      ? "text-amber"
                      : "text-fg-muted"
                }`}
              />
              <div className="min-w-0">
                <div className="text-xs font-medium truncate">
                  {localizeDefaultQueueName(q.name, lang)}
                </div>
                <div className="text-[10px] font-mono text-fg-muted tabular-nums">
                  {count} ·{" "}
                  {q.isRunning
                    ? t.sidebar.queueRunning
                    : q.enabledSchedule
                      ? q.startTime ?? "00:00"
                      : `${t.toolbar.maxThreadsShort} ${q.maxConcurrent}`}
                </div>
              </div>
            </div>

            <button
              type="button"
              onClick={(e) => void handleToggleQueueRunning(e, q.id, q.isRunning)}
              title={q.isRunning ? t.sidebar.stopQueue : t.sidebar.startQueue}
              className={`p-1 rounded-md transition-all cursor-pointer shrink-0 focus:opacity-100 group-focus-within:opacity-100 ${
                q.isRunning
                  ? "text-emerald bg-emerald/12 hover:bg-emerald/20"
                  : "text-fg-muted opacity-0 group-hover:opacity-100 hover:text-emerald hover:bg-emerald/12"
              }`}
            >
              {q.isRunning ? (
                <Square className="w-2.5 h-2.5 fill-current" />
              ) : (
                <Play className="w-2.5 h-2.5 fill-current" />
              )}
            </button>
          </div>
        );
      })}
    </div>
  );
});

SidebarQueueList.displayName = "SidebarQueueList";

/**
 * Isolated Telemetry Card: only this small footer widget updates on 140ms speed ticks.
 */
const SidebarTelemetryCard: React.FC = React.memo(() => {
  const { t } = useI18n();
  const totalDownloadSpeedBps = useStudioStore((s) => s.totalDownloadSpeedBps);
  const peakSpeedBps = useStudioStore((s) => s.peakSpeedBps);
  const speedHistory = useStudioStore((s) => s.speedHistory);
  const speedParts = formatSpeedParts(totalDownloadSpeedBps);
  const isActive = totalDownloadSpeedBps > 0;

  return (
    <div className="p-2.5 rounded-xl bg-[var(--bg-surface)] border border-hairline flex flex-col gap-2">
      <div className="flex items-baseline justify-between gap-2 tabular-nums">
        <div className="flex items-baseline gap-1 font-mono">
          <span
            className={`text-base font-semibold tracking-tight ${
              isActive ? "text-emerald" : "text-fg-secondary"
            }`}
          >
            {speedParts.value}
          </span>
          <span className="text-[10.5px] text-fg-muted">{speedParts.unit}</span>
        </div>
        <span
          className="text-[10px] font-mono text-fg-muted truncate"
          title={t.sidebar.peakSession}
        >
          ↑ {formatSpeed(peakSpeedBps)}
        </span>
      </div>

      <SpeedSparkline samples={speedHistory} height={36} accent="emerald" />
    </div>
  );
});

SidebarTelemetryCard.displayName = "SidebarTelemetryCard";

const SidebarExtensionStatus: React.FC = React.memo(() => {
  const { t } = useI18n();
  const rpcStatus = useStudioStore((s) => s.rpcStatus);
  const rpcPort = useStudioStore((s) => s.settings.rpcPort);
  const openSettingsModal = useStudioStore((s) => s.openSettingsModal);

  const rpcPreviewMode = !isTauriRuntime();
  const rpcOnline = !rpcPreviewMode && Boolean(rpcStatus?.running);
  const displayPort = rpcStatus?.boundPort ?? rpcPort;

  return (
    <button
      type="button"
      onClick={() => openSettingsModal("extension")}
      className="w-full px-2 py-1.5 rounded-lg hover:bg-[var(--glass-row-hover)] flex items-center justify-between gap-2 cursor-pointer text-left"
    >
      <span className="flex items-center gap-2 min-w-0 text-[11px] text-fg-secondary">
        <span
          className={`w-2 h-2 rounded-full shrink-0 ${
            rpcOnline
              ? "bg-emerald"
              : rpcPreviewMode
                ? "bg-amber"
                : "bg-crimson"
          }`}
        />
        <span className="truncate">{t.sidebar.extBridge}</span>
      </span>
      <span className="font-mono text-[10px] text-fg-muted shrink-0 tabular-nums">
        :{displayPort}
      </span>
    </button>
  );
});

SidebarExtensionStatus.displayName = "SidebarExtensionStatus";

export const SmartSidebar: React.FC = () => {
  return (
    <aside className="w-[216px] shrink-0 glass-sidebar flex flex-col justify-between min-h-0">
      <div className="flex-1 overflow-y-auto px-2.5 py-3 flex flex-col gap-3">
        <SidebarCategoryNav />
        <SidebarQueueList />
      </div>

      <div className="shrink-0 p-2.5 pt-2 border-t border-hairline flex flex-col gap-1.5">
        <SidebarTelemetryCard />
        <SidebarExtensionStatus />
      </div>
    </aside>
  );
};
