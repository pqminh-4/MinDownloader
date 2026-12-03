import React, { useEffect, useMemo, useRef, useState } from "react";
import { motion } from "motion/react";
import {
  ArrowUpCircle,
  CalendarClock,
  CornerDownLeft,
  FastForward,
  FileDown,
  Film,
  Gauge,
  Globe,
  Layers,
  Moon,
  PauseCircle,
  PictureInPicture2,
  Plus,
  Search,
  Settings,
} from "lucide-react";
import { useI18n } from "../../hooks/useI18n";
import { tauriClient } from "../../services/tauriClient";
import { useStudioStore } from "../../stores/useStudioStore";
import {
  computeProgressPercent,
  formatBytes,
  formatIpcError,
  formatSpeed,
} from "../../utils/formatters";
import { BrandLogo } from "./BrandLogo";
import { GlassModal } from "./GlassModal";

interface CommandItem {
  id: string;
  group: "actions" | "tasks";
  label: string;
  subtitle?: string;
  shortcut?: string;
  keywords: string;
  icon: React.ReactNode;
  run: () => void | Promise<void>;
}

export const CommandPalette: React.FC = () => {
  const { t, lang, setLanguage } = useI18n();

  const open = useStudioStore((s) => s.commandPaletteOpen);
  const closeCommandPalette = useStudioStore((s) => s.closeCommandPalette);
  const tasks = useStudioStore((s) => s.tasks);
  const settings = useStudioStore((s) => s.settings);
  const selectTask = useStudioStore((s) => s.selectTask);
  const setInspectorOpen = useStudioStore((s) => s.setInspectorOpen);
  const setTheme = useStudioStore((s) => s.setTheme);
  const toggleGlobalSpeedLimiter = useStudioStore((s) => s.toggleGlobalSpeedLimiter);
  const toggleMiniWidget = useStudioStore((s) => s.toggleMiniWidget);
  const openAddModal = useStudioStore((s) => s.openAddModal);
  const openMediaModal = useStudioStore((s) => s.openMediaModal);
  const openBatchModal = useStudioStore((s) => s.openBatchModal);
  const openQueueModal = useStudioStore((s) => s.openQueueModal);
  const openSettingsModal = useStudioStore((s) => s.openSettingsModal);
  const checkForUpdates = useStudioStore((s) => s.checkForUpdates);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const pushToast = useStudioStore((s) => s.pushToast);

  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const itemRefs = useRef<(HTMLButtonElement | null)[]>([]);

  useEffect(() => {
    if (open) {
      setQuery("");
      setActiveIndex(0);
      requestAnimationFrame(() => inputRef.current?.focus());
    }
  }, [open]);

  const { actions, taskItems } = useMemo(() => {
    const actionsList: CommandItem[] = [
      {
        id: "act-add",
        group: "actions",
        label: t.toolbar.addUrl.replace(/^\+\s*/, ""),
        subtitle: t.toolbar.addUrlHint,
        shortcut: "Ctrl+N",
        keywords: "add url new download them tai",
        icon: <Plus className="w-4 h-4 text-cobalt-hover" />,
        run: () => openAddModal(),
      },
      {
        id: "act-media",
        group: "actions",
        label: t.toolbar.mediaGrabber,
        subtitle: t.toolbar.mediaGrabberHint,
        shortcut: "Ctrl+M",
        keywords: "media video youtube hls stream yt-dlp bat video",
        icon: <Film className="w-4 h-4 text-violet" />,
        run: () => openMediaModal(),
      },
      {
        id: "act-batch",
        group: "actions",
        label: t.toolbar.batchUrl,
        subtitle: t.toolbar.batchUrlHint,
        shortcut: "Ctrl+B",
        keywords: "batch wildcard hang loat url",
        icon: <Layers className="w-4 h-4 text-aurora-cyan" />,
        run: () => openBatchModal(),
      },
      {
        id: "act-queue",
        group: "actions",
        label: t.toolbar.scheduler,
        subtitle: t.toolbar.schedulerHint,
        shortcut: "Ctrl+Q",
        keywords: "queue scheduler hang doi lap lich hen gio",
        icon: <CalendarClock className="w-4 h-4 text-amber" />,
        run: () => openQueueModal(),
      },
      {
        id: "act-resume-all",
        group: "actions",
        label: t.toolbar.resumeAll,
        keywords: "resume all start tiep tuc tat ca",
        icon: <FastForward className="w-4 h-4 text-emerald" />,
        run: async () => {
          await tauriClient.resumeAll();
          await refreshTasksAndQueues();
        },
      },
      {
        id: "act-pause-all",
        group: "actions",
        label: t.toolbar.pauseAll,
        keywords: "pause all stop tam dung tat ca",
        icon: <PauseCircle className="w-4 h-4 text-amber" />,
        run: async () => {
          await tauriClient.pauseAll();
          await refreshTasksAndQueues();
        },
      },
      {
        id: "act-speed",
        group: "actions",
        label: t.commandPalette.toggleSpeedLimit,
        subtitle: settings.speedLimiterEnabled ? "ON" : t.toolbar.unlimited,
        keywords: "speed limit throttle gioi han toc do",
        icon: <Gauge className="w-4 h-4 text-amber" />,
        run: () => toggleGlobalSpeedLimiter(),
      },
      {
        id: "act-theme",
        group: "actions",
        label: t.commandPalette.cycleTheme,
        subtitle: settings.theme.toUpperCase(),
        keywords: "theme dark light obsidian aurora mica pearl mau sac giao dien",
        icon: <Moon className="w-4 h-4 text-cobalt-hover" />,
        run: () => {
          const next =
            settings.theme === "dark"
              ? "light"
              : settings.theme === "light"
                ? "system"
                : "dark";
          return setTheme(next);
        },
      },
      {
        id: "act-lang",
        group: "actions",
        label: t.commandPalette.switchLanguage,
        subtitle: lang === "vi" ? "Tiếng Việt → English" : "English → Tiếng Việt",
        keywords: "language vi en tieng viet english ngon ngu",
        icon: <Globe className="w-4 h-4 text-aurora-cyan" />,
        run: () => setLanguage(lang === "vi" ? "en" : "vi"),
      },
      {
        id: "act-mini",
        group: "actions",
        label: t.commandPalette.toggleMiniWidget,
        keywords: "mini dropzone widget floating cua so noi",
        icon: <PictureInPicture2 className="w-4 h-4 text-cobalt-hover" />,
        run: () => toggleMiniWidget(),
      },
      {
        id: "act-check-updates",
        group: "actions",
        label: t.commandPalette.checkUpdates,
        subtitle: "GitHub Releases · Ed25519",
        keywords: "update upgrade version cap nhat phien ban moi",
        icon: <ArrowUpCircle className="w-4 h-4 text-emerald" />,
        run: async () => {
          const info = await checkForUpdates(true, true);
          if (info && !info.available) {
            pushToast("success", t.updater.upToDateToast);
          }
        },
      },
      {
        id: "act-settings",
        group: "actions",
        label: t.toolbar.settings,
        keywords: "settings extension rpc hub cai dat",
        icon: <Settings className="w-4 h-4 text-fg-secondary" />,
        run: () => openSettingsModal("engine"),
      },
    ];

    const allTaskItems: CommandItem[] = tasks.map((task) => {
      const pct = computeProgressPercent(task.downloadedBytes, task.totalBytes);
      return {
        id: `task-${task.id}`,
        group: "tasks",
        label: task.fileName,
        subtitle: `${pct.toFixed(0)}% • ${formatBytes(task.totalBytes)}${
          task.speedBps > 0 ? ` • ${formatSpeed(task.speedBps)}` : ""
        }`,
        keywords: `${task.fileName} ${task.url} ${task.category} ${task.status}`,
        icon: <FileDown className="w-4 h-4 text-emerald" />,
        run: () => {
          selectTask(task.id);
          setInspectorOpen(true);
        },
      };
    });

    return { actions: actionsList, taskItems: allTaskItems };
  }, [
    t,
    lang,
    tasks,
    settings.speedLimiterEnabled,
    settings.theme,
    openAddModal,
    openMediaModal,
    openBatchModal,
    openQueueModal,
    openSettingsModal,
    checkForUpdates,
    pushToast,
    refreshTasksAndQueues,
    toggleGlobalSpeedLimiter,
    toggleMiniWidget,
    setTheme,
    setLanguage,
    selectTask,
    setInspectorOpen,
  ]);

  const { actionResults, taskResults, filtered } = useMemo(() => {
    const q = query.trim().toLowerCase();
    const matches = (item: CommandItem) =>
      !q ||
      item.label.toLowerCase().includes(q) ||
      (item.subtitle?.toLowerCase().includes(q) ?? false) ||
      item.keywords.toLowerCase().includes(q);
    const matchedActions = actions.filter(matches);
    const matchedTasks = taskItems.filter(matches).slice(0, 12);
    return {
      actionResults: matchedActions,
      taskResults: matchedTasks,
      filtered: [...matchedActions, ...matchedTasks],
    };
  }, [actions, taskItems, query]);

  useEffect(() => {
    setActiveIndex(0);
  }, [query]);

  useEffect(() => {
    itemRefs.current[activeIndex]?.scrollIntoView({ block: "nearest" });
  }, [activeIndex, open]);

  const executeItem = (item: CommandItem | undefined) => {
    if (!item) return;
    closeCommandPalette();
    void Promise.resolve(item.run()).catch((err) => {
      pushToast("error", formatIpcError(err, "Command failed"));
    });
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActiveIndex((prev) =>
        filtered.length === 0 ? 0 : (prev + 1) % filtered.length
      );
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActiveIndex((prev) =>
        filtered.length === 0 ? 0 : (prev - 1 + filtered.length) % filtered.length
      );
    } else if (e.key === "Enter") {
      e.preventDefault();
      executeItem(filtered[activeIndex]);
    }
  };

  const renderGroup = (title: string, groupItems: CommandItem[]) => {
    if (groupItems.length === 0) return null;
    return (
      <div className="px-2 py-1.5">
        <div className="px-2.5 pb-1 text-[10px] font-mono uppercase tracking-[0.1em] text-fg-muted font-semibold">
          {title}
        </div>
        <div className="flex flex-col gap-0.5">
          {groupItems.map((item) => {
            const globalIdx = filtered.indexOf(item);
            const active = globalIdx === activeIndex;
            return (
              <button
                key={item.id}
                ref={(el) => {
                  itemRefs.current[globalIdx] = el;
                }}
                type="button"
                onMouseEnter={() => setActiveIndex(globalIdx)}
                onClick={() => executeItem(item)}
                className="relative w-full text-left px-2.5 py-2 rounded-xl flex items-center justify-between gap-3 transition-colors cursor-pointer"
              >
                {active && (
                  <motion.div
                    layoutId="cmd-palette-active"
                    transition={{ type: "spring", stiffness: 520, damping: 36 }}
                    className="absolute inset-0 rounded-xl bg-cobalt/15 border border-cobalt/35 shadow-[inset_0_1px_0_rgba(255,255,255,0.12)]"
                  />
                )}
                <div className="relative z-10 flex items-center gap-2.5 min-w-0">
                  <div className="w-7 h-7 rounded-lg bg-elevated/90 border border-hairline flex items-center justify-center shrink-0">
                    {item.icon}
                  </div>
                  <div className="min-w-0">
                    <div className="text-xs font-semibold text-fg truncate">
                      {item.label}
                    </div>
                    {item.subtitle && (
                      <div className="text-[10.5px] font-mono text-fg-muted truncate">
                        {item.subtitle}
                      </div>
                    )}
                  </div>
                </div>
                {item.shortcut && (
                  <kbd className="relative z-10 glass-kbd shrink-0">{item.shortcut}</kbd>
                )}
              </button>
            );
          })}
        </div>
      </div>
    );
  };

  return (
    <GlassModal
      open={open}
      onClose={closeCommandPalette}
      maxWidthClass="max-w-xl"
      accent="aurora"
      alignTop
    >
      {/* Search Bar */}
      <div className="px-4 py-3.5 border-b border-hairline flex items-center gap-3">
        <BrandLogo size={28} active />
        <div className="flex-1 flex items-center gap-2 min-w-0">
          <Search className="w-4 h-4 text-fg-muted shrink-0" />
          <input
            ref={inputRef}
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder={t.commandPalette.placeholder}
            className="w-full bg-transparent text-sm text-fg placeholder:text-fg-muted focus:outline-none"
          />
        </div>
        <kbd className="glass-kbd">ESC</kbd>
      </div>

      {/* Results List */}
      <div className="max-h-[360px] overflow-y-auto py-1">
        {filtered.length === 0 ? (
          <div className="py-10 text-center text-xs text-fg-muted">
            {t.commandPalette.empty}
          </div>
        ) : (
          <>
            {renderGroup(t.commandPalette.groupActions, actionResults)}
            {renderGroup(t.commandPalette.groupTasks, taskResults)}
          </>
        )}
      </div>

      {/* Footer Keycap Legend */}
      <div className="px-4 py-2 border-t border-hairline bg-elevated/40 flex items-center justify-between text-[10.5px] font-mono text-fg-muted">
        <div className="flex items-center gap-3">
          <span className="flex items-center gap-1">
            <kbd className="glass-kbd">↑</kbd>
            <kbd className="glass-kbd">↓</kbd>
            <span>{t.commandPalette.navHint}</span>
          </span>
          <span className="flex items-center gap-1">
            <kbd className="glass-kbd">
              <CornerDownLeft className="w-2.5 h-2.5" />
            </kbd>
            <span>{t.commandPalette.selectHint}</span>
          </span>
        </div>
        <span className="inline-flex items-center gap-1.5 text-cobalt-hover font-semibold">
          <BrandLogo size={16} />
          <span>Min Studio Ctrl+K</span>
        </span>
      </div>
    </GlassModal>
  );
};
