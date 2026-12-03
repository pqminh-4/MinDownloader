import React, { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { motion } from "motion/react";
import {
  Activity,
  ArrowUpCircle,
  CalendarClock,
  Command,
  Cpu,
  FastForward,
  Film,
  Gauge,
  Layers,
  Monitor,
  Moon,
  Pause,
  PauseCircle,
  PictureInPicture2,
  Play,
  Plus,
  Search,
  Settings,
  Sun,
  Trash2,
  X,
} from "lucide-react";
import { useI18n } from "../hooks/useI18n";
import { isTauriRuntime, tauriClient } from "../services/tauriClient";
import { useStudioStore } from "../stores/useStudioStore";
import {
  bpsToMbpsString,
  filterTasks,
  formatIpcError,
  formatSpeed,
  parseMbpsToBps,
} from "../utils/formatters";
import { BrandLogo } from "./ui/BrandLogo";
import { GlassSwitch } from "./ui/GlassSwitch";
import { WindowControls } from "./ui/WindowControls";

export const TopCommandBar: React.FC = () => {
  const { t, lang, setLanguage } = useI18n();

  const tasks = useStudioStore((s) => s.tasks);
  const selectedTaskId = useStudioStore((s) => s.selectedTaskId);
  const checkedTaskIds = useStudioStore((s) => s.checkedTaskIds);
  const activeCategory = useStudioStore((s) => s.activeCategory);
  const activeQueueFilter = useStudioStore((s) => s.activeQueueFilter);
  const totalDownloadSpeedBps = useStudioStore((s) => s.totalDownloadSpeedBps);
  const searchQuery = useStudioStore((s) => s.searchQuery);
  const setSearchQuery = useStudioStore((s) => s.setSearchQuery);
  const settings = useStudioStore((s) => s.settings);
  const setTheme = useStudioStore((s) => s.setTheme);
  const toggleGlobalSpeedLimiter = useStudioStore((s) => s.toggleGlobalSpeedLimiter);
  const updateGlobalSpeedLimitBps = useStudioStore((s) => s.updateGlobalSpeedLimitBps);
  const toggleMiniWidget = useStudioStore((s) => s.toggleMiniWidget);
  const pushToast = useStudioStore((s) => s.pushToast);

  const openAddModal = useStudioStore((s) => s.openAddModal);
  const openMediaModal = useStudioStore((s) => s.openMediaModal);
  const openBatchModal = useStudioStore((s) => s.openBatchModal);
  const openQueueModal = useStudioStore((s) => s.openQueueModal);
  const openSettingsModal = useStudioStore((s) => s.openSettingsModal);
  const openDeleteModal = useStudioStore((s) => s.openDeleteModal);
  const openCommandPalette = useStudioStore((s) => s.openCommandPalette);
  const openUpdateModal = useStudioStore((s) => s.openUpdateModal);
  const updateInfo = useStudioStore((s) => s.updateInfo);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);

  const [limitInput, setLimitInput] = useState<string>(() =>
    bpsToMbpsString(settings.globalSpeedLimitBps) || "25"
  );

  useEffect(() => {
    const formatted = bpsToMbpsString(settings.globalSpeedLimitBps);
    if (formatted) {
      setLimitInput(formatted);
    }
  }, [settings.globalSpeedLimitBps]);

  const activeThreads = tasks.reduce((sum, task) => sum + task.activeConnections, 0);
  const isDownloading = totalDownloadSpeedBps > 0;
  const visibleTaskIds = new Set(
    filterTasks(tasks, {
      category: activeCategory,
      queueId: activeQueueFilter,
      searchQuery,
    }).map((t) => t.id)
  );
  const visibleCheckedIds = checkedTaskIds.filter((id) => visibleTaskIds.has(id));
  const targetTaskIds =
    visibleCheckedIds.length > 0
      ? visibleCheckedIds
      : selectedTaskId && visibleTaskIds.has(selectedTaskId)
        ? [selectedTaskId]
        : [];

  const handleResumeSelected = async () => {
    if (targetTaskIds.length === 0) return;
    const results = await Promise.allSettled(
      targetTaskIds.map((id) => tauriClient.resumeDownload(id))
    );
    const rejected = results.find(
      (r): r is PromiseRejectedResult => r.status === "rejected"
    );
    if (rejected) {
      pushToast(
        "error",
        formatIpcError(rejected.reason, "Failed to resume download")
      );
    }
    await refreshTasksAndQueues();
  };

  const handlePauseSelected = async () => {
    if (targetTaskIds.length === 0) return;
    const results = await Promise.allSettled(
      targetTaskIds.map((id) => tauriClient.pauseDownload(id))
    );
    const rejected = results.find(
      (r): r is PromiseRejectedResult => r.status === "rejected"
    );
    if (rejected) {
      pushToast(
        "error",
        formatIpcError(rejected.reason, "Failed to pause download")
      );
    }
    await refreshTasksAndQueues();
  };

  const handleResumeAll = async () => {
    try {
      await tauriClient.resumeAll();
      await refreshTasksAndQueues();
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to resume all downloads"));
    }
  };

  const handlePauseAll = async () => {
    try {
      await tauriClient.pauseAll();
      await refreshTasksAndQueues();
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to pause all downloads"));
    }
  };

  const handleCycleTheme = () => {
    const next =
      settings.theme === "dark"
        ? "light"
        : settings.theme === "light"
          ? "system"
          : "dark";
    void setTheme(next);
  };

  const commitSpeedLimit = () => {
    const bps = parseMbpsToBps(limitInput);
    if (bps) {
      void updateGlobalSpeedLimitBps(bps);
    } else {
      setLimitInput(bpsToMbpsString(settings.globalSpeedLimitBps) || "25");
    }
  };

  const handleTitleDoubleClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if ((e.target as HTMLElement).closest("button, input, a, select")) {
      return;
    }
    if (isTauriRuntime()) {
      void getCurrentWindow().toggleMaximize();
    }
  };

  const ThemeIcon =
    settings.theme === "dark" ? Moon : settings.theme === "light" ? Sun : Monitor;
  const themeTitle =
    settings.theme === "dark"
      ? t.toolbar.themeDark
      : settings.theme === "light"
        ? t.toolbar.themeLight
        : t.toolbar.themeSystem;

  return (
    <header className="relative z-30 shrink-0 glass-topbar aurora-top-beam flex flex-col">
      {/* Row 1: Integrated Frameless Titlebar + Live Telemetry Capsule */}
      <div
        data-tauri-drag-region
        onDoubleClick={handleTitleDoubleClick}
        className="h-12 px-3.5 border-b border-hairline/70 flex items-center justify-between gap-3"
      >
        {/* Left: Luminous Brand Emblem */}
        <div data-tauri-drag-region className="flex items-center gap-2.5 min-w-0">
          <BrandLogo size={30} active={isDownloading} dragRegion />
          <div data-tauri-drag-region className="flex items-center gap-2 min-w-0">
            <span
              data-tauri-drag-region
              className="font-bold text-sm tracking-[-0.015em] text-fg truncate"
            >
              {t.app.name}
            </span>
            <span className="hidden sm:inline-flex items-center gap-1.5 px-2 py-0.5 rounded-full text-[9.5px] font-mono font-semibold bg-emerald/12 text-emerald border border-emerald/30 shadow-[0_0_12px_rgba(16,185,129,0.16)]">
              <span className="w-1.5 h-1.5 rounded-full bg-emerald animate-pulse shadow-[0_0_6px_#10B981]" />
              {t.app.engineReady}
            </span>
            {updateInfo?.available && updateInfo.latestVersion && (
              <button
                type="button"
                onClick={openUpdateModal}
                title={t.updater.topbarBadgeTooltip}
                className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono font-bold bg-indigo-500/20 hover:bg-indigo-500/30 text-aurora-cyan border border-sky-400/45 shadow-[0_0_14px_rgba(56,189,248,0.28)] transition-all cursor-pointer"
              >
                <ArrowUpCircle className="w-3 h-3 shrink-0" />
                <span>v{updateInfo.latestVersion}</span>
              </button>
            )}
            {!isTauriRuntime() && (
              <span className="hidden xl:inline-flex px-2 py-0.5 rounded-full text-[9.5px] font-mono bg-amber/12 text-amber border border-amber/30">
                {t.app.previewMode}
              </span>
            )}
          </div>
        </div>

        {/* Center: Floating Telemetry Capsule + Raycast Command Palette Trigger */}
        <div className="flex items-center gap-2 font-mono text-xs tabular-nums">
          <div className="flex items-center gap-2 px-2.5 py-1 rounded-full glass-pill">
            <div className="flex items-center gap-1.5">
              <Activity
                className={`w-3.5 h-3.5 ${
                  isDownloading
                    ? "text-emerald drop-shadow-[0_0_6px_rgba(16,185,129,0.75)]"
                    : "text-fg-muted"
                }`}
              />
              <span
                className={`font-bold ${
                  isDownloading ? "text-emerald" : "text-fg-secondary"
                }`}
              >
                {formatSpeed(totalDownloadSpeedBps)}
              </span>
            </div>

            <span className="hidden sm:inline-block h-3 w-px bg-hairline" />

            <div className="hidden sm:flex items-center gap-1.5 text-fg-secondary">
              <Cpu className="w-3.5 h-3.5 text-aurora-cyan" />
              <span>
                {activeThreads} {t.app.threads}
              </span>
            </div>
          </div>

          {/* Raycast Ctrl+K Trigger Pill */}
          <button
            type="button"
            onClick={openCommandPalette}
            className="hidden md:flex items-center gap-2 px-2.5 py-1 rounded-full glass-pill hover:border-cobalt/50 hover:bg-cobalt/8 text-fg-muted hover:text-fg transition-all cursor-pointer group"
            title="Command Palette (Ctrl+K)"
          >
            <Command className="w-3 h-3 text-cobalt-hover group-hover:scale-110 transition-transform" />
            <span className="font-sans text-[11px]">{t.toolbar.commandHint}</span>
            <kbd className="glass-kbd text-[9.5px]">Ctrl K</kbd>
          </button>
        </div>

        {/* Right: Utility Switches + Frameless Window Controls */}
        <div className="flex items-center gap-1.5 shrink-0">
          {/* Animated VI | EN Segmented Glass Pill */}
          <div className="relative flex items-center glass-pill rounded-lg p-0.5 font-mono text-[10px]">
            {(["vi", "en"] as const).map((code) => {
              const active = lang === code;
              return (
                <button
                  key={code}
                  type="button"
                  onClick={() => void setLanguage(code)}
                  className={`relative px-2 py-0.5 rounded-md transition-colors cursor-pointer ${
                    active ? "text-white font-bold" : "text-fg-muted hover:text-fg"
                  }`}
                >
                  {active && (
                    <motion.span
                      layoutId="topbar-lang-pill"
                      transition={{ type: "spring", stiffness: 520, damping: 34 }}
                      className="absolute inset-0 rounded-md bg-gradient-to-r from-indigo-500 to-sky-500 shadow-[0_0_12px_rgba(99,102,241,0.45)]"
                    />
                  )}
                  <span className="relative z-10">{code.toUpperCase()}</span>
                </button>
              );
            })}
          </div>

          <button
            type="button"
            onClick={handleCycleTheme}
            title={themeTitle}
            className="p-1.5 rounded-lg glass-card-interactive text-fg-secondary hover:text-amber cursor-pointer"
          >
            <ThemeIcon className="w-3.5 h-3.5" />
          </button>

          <button
            type="button"
            onClick={() => void toggleMiniWidget()}
            title={t.toolbar.miniWidget}
            className={`px-2 py-1 rounded-lg border text-[11px] font-medium flex items-center gap-1.5 transition-all cursor-pointer ${
              settings.showMiniWidget
                ? "bg-cobalt/15 text-cobalt-hover border-cobalt/45 shadow-[0_0_14px_rgba(99,102,241,0.22)]"
                : "glass-card-interactive text-fg-secondary hover:text-fg"
            }`}
          >
            <PictureInPicture2 className="w-3.5 h-3.5" />
            <span className="hidden xl:inline">{t.toolbar.miniWidget}</span>
          </button>

          <button
            type="button"
            onClick={() => openSettingsModal("engine")}
            title={t.toolbar.settings}
            className="p-1.5 rounded-lg glass-card-interactive text-fg-secondary hover:text-fg cursor-pointer"
          >
            <Settings className="w-3.5 h-3.5" />
          </button>

          <WindowControls />
        </div>
      </div>

      {/* Row 2: Floating Glass Command Dock */}
      <div className="px-3.5 py-2 flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center flex-wrap gap-1.5">
          {/* + Add URL (Signature Aurora CTA) */}
          <button
            type="button"
            onClick={() => openAddModal()}
            title={t.toolbar.addUrlHint}
            className="px-3.5 py-1.5 rounded-lg aurora-cta text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
          >
            <Plus className="w-3.5 h-3.5 stroke-[2.5]" />
            <span>{t.toolbar.addUrl.replace(/^\+\s*/, "")}</span>
          </button>

          {/* Media Grabber (Quantum Violet Glass CTA) */}
          <button
            type="button"
            onClick={() => openMediaModal()}
            title={t.toolbar.mediaGrabberHint}
            className="px-2.5 py-1.5 rounded-lg bg-violet/14 hover:bg-violet/22 border border-violet/35 hover:border-violet/55 text-violet active:scale-[0.975] text-xs font-semibold flex items-center gap-1.5 shadow-[inset_0_1px_0_rgba(255,255,255,0.12)] transition-all cursor-pointer"
          >
            <Film className="w-3.5 h-3.5" />
            <span>{t.toolbar.mediaGrabber}</span>
          </button>

          {/* Batch URL */}
          <button
            type="button"
            onClick={() => openBatchModal()}
            title={t.toolbar.batchUrlHint}
            className="px-2.5 py-1.5 rounded-lg glass-card-interactive text-fg text-xs font-medium flex items-center gap-1.5 cursor-pointer"
          >
            <Layers className="w-3.5 h-3.5 text-aurora-cyan" />
            <span>{t.toolbar.batchUrl}</span>
          </button>

          <div className="h-4 w-px bg-hairline mx-0.5" />

          {/* Grouped Playback Glass Cluster */}
          <div className="flex items-center gap-1 p-0.5 rounded-xl glass-pill">
            <button
              type="button"
              onClick={() => void handleResumeSelected()}
              disabled={targetTaskIds.length === 0}
              title={t.toolbar.resume}
              className="px-2 py-1 rounded-lg hover:bg-emerald/15 hover:text-emerald text-fg-secondary disabled:opacity-35 text-xs font-medium flex items-center gap-1 transition-colors cursor-pointer disabled:cursor-not-allowed"
            >
              <Play className="w-3.5 h-3.5" />
              <span className="hidden lg:inline">{t.toolbar.resume}</span>
            </button>

            <button
              type="button"
              onClick={() => void handlePauseSelected()}
              disabled={targetTaskIds.length === 0}
              title={t.toolbar.pause}
              className="px-2 py-1 rounded-lg hover:bg-amber/15 hover:text-amber text-fg-secondary disabled:opacity-35 text-xs font-medium flex items-center gap-1 transition-colors cursor-pointer disabled:cursor-not-allowed"
            >
              <Pause className="w-3.5 h-3.5" />
              <span className="hidden lg:inline">{t.toolbar.pause}</span>
            </button>

            <span className="h-3.5 w-px bg-hairline" />

            <button
              type="button"
              onClick={() => void handleResumeAll()}
              title={t.toolbar.resumeAll}
              className="px-2 py-1 rounded-lg hover:bg-emerald/15 hover:text-emerald text-fg-secondary text-xs font-medium flex items-center gap-1 transition-colors cursor-pointer"
            >
              <FastForward className="w-3.5 h-3.5" />
              <span className="hidden 2xl:inline">{t.toolbar.resumeAll}</span>
            </button>

            <button
              type="button"
              onClick={() => void handlePauseAll()}
              title={t.toolbar.pauseAll}
              className="px-2 py-1 rounded-lg hover:bg-amber/15 hover:text-amber text-fg-secondary text-xs font-medium flex items-center gap-1 transition-colors cursor-pointer"
            >
              <PauseCircle className="w-3.5 h-3.5" />
              <span className="hidden 2xl:inline">{t.toolbar.pauseAll}</span>
            </button>

            <span className="h-3.5 w-px bg-hairline" />

            <button
              type="button"
              onClick={() => openDeleteModal(targetTaskIds)}
              disabled={targetTaskIds.length === 0}
              title={t.toolbar.delete}
              className="p-1.5 rounded-lg hover:bg-crimson/15 hover:text-crimson text-fg-secondary disabled:opacity-35 transition-colors cursor-pointer disabled:cursor-not-allowed"
            >
              <Trash2 className="w-3.5 h-3.5" />
            </button>
          </div>

          {/* Queue & Scheduler */}
          <button
            type="button"
            onClick={() => openQueueModal()}
            title={t.toolbar.schedulerHint}
            className="px-2.5 py-1.5 rounded-lg glass-card-interactive text-fg text-xs font-medium flex items-center gap-1.5 cursor-pointer"
          >
            <CalendarClock className="w-3.5 h-3.5 text-amber" />
            <span>{t.toolbar.scheduler}</span>
          </button>
        </div>

        {/* Right: Speed Limiter Glass Capsule + Search Input */}
        <div className="flex items-center flex-wrap gap-2">
          <div className="flex items-center gap-2 px-2.5 py-1 rounded-lg glass-pill text-[11px] font-mono tabular-nums">
            <Gauge
              className={`w-3.5 h-3.5 ${
                settings.speedLimiterEnabled
                  ? "text-amber drop-shadow-[0_0_6px_rgba(245,158,11,0.7)]"
                  : "text-fg-muted"
              }`}
            />
            <span className="text-fg-muted hidden sm:inline">
              {t.toolbar.speedLimit}
            </span>
            {settings.speedLimiterEnabled ? (
              <div className="flex items-center gap-1">
                <input
                  type="number"
                  min={0.5}
                  step={1}
                  value={limitInput}
                  onChange={(e) => setLimitInput(e.target.value)}
                  onBlur={commitSpeedLimit}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") commitSpeedLimit();
                  }}
                  className="w-12 glass-input rounded-md px-1.5 py-0.5 text-right text-amber font-bold focus:outline-none"
                />
                <span className="text-fg-muted text-[10px]">MB/s</span>
              </div>
            ) : (
              <span className="text-aurora-cyan font-semibold">{t.toolbar.unlimited}</span>
            )}
            <GlassSwitch
              size="sm"
              tone="amber"
              checked={settings.speedLimiterEnabled}
              onChange={() => void toggleGlobalSpeedLimiter()}
              ariaLabel="Toggle speed limiter"
            />
          </div>

          {/* Search Filter Input */}
          <div className="relative flex items-center">
            <Search className="w-3.5 h-3.5 text-fg-muted absolute left-2.5 pointer-events-none" />
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder={t.toolbar.searchPlaceholder}
              className="w-48 lg:w-56 glass-input rounded-lg pl-8 pr-7 py-1.5 text-xs text-fg placeholder:text-fg-muted focus:outline-none"
            />
            {searchQuery && (
              <button
                type="button"
                onClick={() => setSearchQuery("")}
                className="absolute right-2 text-fg-muted hover:text-fg cursor-pointer"
              >
                <X className="w-3 h-3" />
              </button>
            )}
          </div>
        </div>
      </div>
    </header>
  );
};
