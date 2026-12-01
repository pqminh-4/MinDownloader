import React, { useEffect, useState } from "react";
import {
  Activity,
  CalendarClock,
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
  Zap,
} from "lucide-react";
import { useI18n } from "../hooks/useI18n";
import { isTauriRuntime, tauriClient } from "../services/tauriClient";
import { useStudioStore } from "../stores/useStudioStore";
import { bpsToMbpsString, formatSpeed, parseMbpsToBps } from "../utils/formatters";

export const TopCommandBar: React.FC = () => {
  const { t, lang, setLanguage } = useI18n();

  const tasks = useStudioStore((s) => s.tasks);
  const selectedTaskId = useStudioStore((s) => s.selectedTaskId);
  const checkedTaskIds = useStudioStore((s) => s.checkedTaskIds);
  const totalDownloadSpeedBps = useStudioStore((s) => s.totalDownloadSpeedBps);
  const searchQuery = useStudioStore((s) => s.searchQuery);
  const setSearchQuery = useStudioStore((s) => s.setSearchQuery);
  const settings = useStudioStore((s) => s.settings);
  const setTheme = useStudioStore((s) => s.setTheme);
  const toggleGlobalSpeedLimiter = useStudioStore((s) => s.toggleGlobalSpeedLimiter);
  const updateGlobalSpeedLimitBps = useStudioStore((s) => s.updateGlobalSpeedLimitBps);

  const openAddModal = useStudioStore((s) => s.openAddModal);
  const openMediaModal = useStudioStore((s) => s.openMediaModal);
  const openBatchModal = useStudioStore((s) => s.openBatchModal);
  const openQueueModal = useStudioStore((s) => s.openQueueModal);
  const openSettingsModal = useStudioStore((s) => s.openSettingsModal);
  const openDeleteModal = useStudioStore((s) => s.openDeleteModal);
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
  const targetTaskIds =
    checkedTaskIds.length > 0
      ? checkedTaskIds
      : selectedTaskId
        ? [selectedTaskId]
        : [];

  const handleResumeSelected = async () => {
    if (targetTaskIds.length === 0) return;
    await Promise.all(targetTaskIds.map((id) => tauriClient.resumeDownload(id)));
    await refreshTasksAndQueues();
  };

  const handlePauseSelected = async () => {
    if (targetTaskIds.length === 0) return;
    await Promise.all(targetTaskIds.map((id) => tauriClient.pauseDownload(id)));
    await refreshTasksAndQueues();
  };

  const handleResumeAll = async () => {
    await tauriClient.resumeAll();
    await refreshTasksAndQueues();
  };

  const handlePauseAll = async () => {
    await tauriClient.pauseAll();
    await refreshTasksAndQueues();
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
    <header className="shrink-0 bg-surface border-b border-hairline flex flex-col z-30">
      {/* Upper Telemetry Title Strip */}
      <div className="h-11 px-3.5 border-b border-hairline/70 flex items-center justify-between gap-3">
        <div className="flex items-center gap-2.5 min-w-0">
          <div className="w-7 h-7 rounded-md bg-cobalt text-white flex items-center justify-center shadow-sm shrink-0">
            <Zap className="w-4 h-4 fill-current" />
          </div>
          <div className="flex items-center gap-2 min-w-0">
            <span className="font-bold text-sm tracking-tight text-fg truncate">
              {t.app.name}
            </span>
            <span className="hidden sm:inline-flex items-center gap-1.5 px-2 py-0.5 rounded text-[10px] font-mono font-semibold bg-emerald/15 text-emerald border border-emerald/25">
              <span className="w-1.5 h-1.5 rounded-full bg-emerald animate-pulse" />
              {t.app.engineReady}
            </span>
            {!isTauriRuntime() && (
              <span className="hidden lg:inline-flex px-1.5 py-0.5 rounded text-[10px] font-mono bg-amber/15 text-amber border border-amber/25">
                {t.app.previewMode}
              </span>
            )}
          </div>
        </div>

        {/* Center Live Telemetry Pills */}
        <div className="flex items-center gap-2 font-mono text-xs tabular-nums">
          <div className="flex items-center gap-1.5 px-2.5 py-1 rounded bg-elevated border border-hairline">
            <Activity className="w-3.5 h-3.5 text-emerald" />
            <span className="font-bold text-emerald">
              {formatSpeed(totalDownloadSpeedBps)}
            </span>
          </div>
          <div className="hidden sm:flex items-center gap-1.5 px-2.5 py-1 rounded bg-elevated border border-hairline text-fg-secondary">
            <Cpu className="w-3.5 h-3.5 text-cobalt" />
            <span>
              {activeThreads} {t.app.threads}
            </span>
          </div>
        </div>

        {/* Right Utility Switches: Language, Theme, Mini Dropzone, Settings */}
        <div className="flex items-center gap-1.5">
          {/* VI | EN Pill */}
          <div className="flex items-center bg-elevated border border-hairline rounded p-0.5 font-mono text-[10px]">
            <button
              type="button"
              onClick={() => void setLanguage("vi")}
              className={`px-2 py-0.5 rounded transition-colors cursor-pointer ${
                lang === "vi"
                  ? "bg-cobalt text-white font-bold"
                  : "text-fg-muted hover:text-fg"
              }`}
            >
              VI
            </button>
            <button
              type="button"
              onClick={() => void setLanguage("en")}
              className={`px-2 py-0.5 rounded transition-colors cursor-pointer ${
                lang === "en"
                  ? "bg-cobalt text-white font-bold"
                  : "text-fg-muted hover:text-fg"
              }`}
            >
              EN
            </button>
          </div>

          <button
            type="button"
            onClick={handleCycleTheme}
            title={themeTitle}
            className="p-1.5 rounded bg-elevated border border-hairline text-fg-secondary hover:text-amber hover:border-strong transition-colors cursor-pointer"
          >
            <ThemeIcon className="w-3.5 h-3.5" />
          </button>

          <button
            type="button"
            onClick={() => void tauriClient.toggleMiniWidget()}
            title={t.toolbar.miniWidget}
            className={`px-2 py-1 rounded border text-[11px] font-medium flex items-center gap-1.5 transition-colors cursor-pointer ${
              settings.showMiniWidget
                ? "bg-cobalt/15 text-cobalt border-cobalt/40"
                : "bg-elevated border-hairline text-fg-secondary hover:text-fg"
            }`}
          >
            <PictureInPicture2 className="w-3.5 h-3.5" />
            <span className="hidden xl:inline">{t.toolbar.miniWidget}</span>
          </button>

          <button
            type="button"
            onClick={() => openSettingsModal("engine")}
            title={t.toolbar.settings}
            className="p-1.5 rounded bg-elevated border border-hairline text-fg-secondary hover:text-fg hover:border-strong transition-colors cursor-pointer"
          >
            <Settings className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      {/* Dense Action Command Bar */}
      <div className="px-3.5 py-2 flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center flex-wrap gap-1.5">
          {/* + Add URL */}
          <button
            type="button"
            onClick={() => openAddModal()}
            title={t.toolbar.addUrlHint}
            className="px-3 py-1.5 rounded bg-cobalt hover:bg-cobalt-hover active:scale-[0.98] text-white text-xs font-semibold shadow-sm flex items-center gap-1.5 transition-all cursor-pointer"
          >
            <Plus className="w-3.5 h-3.5 stroke-[2.5]" />
            <span>{t.toolbar.addUrl.replace(/^\+\s*/, "")}</span>
          </button>

          {/* Media Grabber (Violet CTA) */}
          <button
            type="button"
            onClick={() => openMediaModal()}
            title={t.toolbar.mediaGrabberHint}
            className="px-2.5 py-1.5 rounded bg-violet/15 hover:bg-violet/25 border border-violet/30 text-violet active:scale-[0.98] text-xs font-semibold flex items-center gap-1.5 transition-all cursor-pointer"
          >
            <Film className="w-3.5 h-3.5" />
            <span>{t.toolbar.mediaGrabber}</span>
          </button>

          {/* Batch URL */}
          <button
            type="button"
            onClick={() => openBatchModal()}
            title={t.toolbar.batchUrlHint}
            className="px-2.5 py-1.5 rounded bg-elevated hover:bg-subtle border border-hairline text-fg text-xs font-medium flex items-center gap-1.5 transition-colors cursor-pointer"
          >
            <Layers className="w-3.5 h-3.5 text-cobalt" />
            <span>{t.toolbar.batchUrl}</span>
          </button>

          <div className="h-4 w-px bg-hairline mx-0.5" />

          {/* Resume / Pause Selected */}
          <button
            type="button"
            onClick={() => void handleResumeSelected()}
            disabled={targetTaskIds.length === 0}
            title={t.toolbar.resume}
            className="px-2 py-1.5 rounded bg-elevated hover:bg-emerald/15 hover:text-emerald border border-hairline text-fg-secondary disabled:opacity-40 text-xs font-medium flex items-center gap-1 transition-colors cursor-pointer disabled:cursor-not-allowed"
          >
            <Play className="w-3.5 h-3.5" />
            <span className="hidden lg:inline">{t.toolbar.resume}</span>
          </button>

          <button
            type="button"
            onClick={() => void handlePauseSelected()}
            disabled={targetTaskIds.length === 0}
            title={t.toolbar.pause}
            className="px-2 py-1.5 rounded bg-elevated hover:bg-amber/15 hover:text-amber border border-hairline text-fg-secondary disabled:opacity-40 text-xs font-medium flex items-center gap-1 transition-colors cursor-pointer disabled:cursor-not-allowed"
          >
            <Pause className="w-3.5 h-3.5" />
            <span className="hidden lg:inline">{t.toolbar.pause}</span>
          </button>

          {/* Resume All / Pause All */}
          <button
            type="button"
            onClick={() => void handleResumeAll()}
            title={t.toolbar.resumeAll}
            className="px-2 py-1.5 rounded bg-elevated hover:bg-emerald/15 hover:text-emerald border border-hairline text-fg-secondary text-xs font-medium flex items-center gap-1 transition-colors cursor-pointer"
          >
            <FastForward className="w-3.5 h-3.5" />
            <span className="hidden 2xl:inline">{t.toolbar.resumeAll}</span>
          </button>

          <button
            type="button"
            onClick={() => void handlePauseAll()}
            title={t.toolbar.pauseAll}
            className="px-2 py-1.5 rounded bg-elevated hover:bg-amber/15 hover:text-amber border border-hairline text-fg-secondary text-xs font-medium flex items-center gap-1 transition-colors cursor-pointer"
          >
            <PauseCircle className="w-3.5 h-3.5" />
            <span className="hidden 2xl:inline">{t.toolbar.pauseAll}</span>
          </button>

          {/* Delete */}
          <button
            type="button"
            onClick={() => openDeleteModal(targetTaskIds)}
            disabled={targetTaskIds.length === 0}
            title={t.toolbar.delete}
            className="p-1.5 rounded bg-elevated hover:bg-crimson/15 hover:text-crimson border border-hairline text-fg-secondary disabled:opacity-40 transition-colors cursor-pointer disabled:cursor-not-allowed"
          >
            <Trash2 className="w-3.5 h-3.5" />
          </button>

          {/* Queue & Scheduler */}
          <button
            type="button"
            onClick={() => openQueueModal()}
            title={t.toolbar.schedulerHint}
            className="px-2.5 py-1.5 rounded bg-elevated hover:bg-subtle border border-hairline text-fg text-xs font-medium flex items-center gap-1.5 transition-colors cursor-pointer"
          >
            <CalendarClock className="w-3.5 h-3.5 text-amber" />
            <span>{t.toolbar.scheduler}</span>
          </button>
        </div>

        {/* Right Speed Limiter + Search Filter */}
        <div className="flex items-center flex-wrap gap-2">
          {/* Speed Limiter Quick Control */}
          <div className="flex items-center gap-1.5 px-2 py-1 rounded bg-elevated border border-hairline text-[11px] font-mono tabular-nums">
            <Gauge
              className={`w-3.5 h-3.5 ${
                settings.speedLimiterEnabled ? "text-amber" : "text-fg-muted"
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
                  className="w-12 bg-canvas border border-hairline rounded px-1 py-0.5 text-right text-amber font-bold focus:outline-none focus:border-cobalt"
                />
                <span className="text-fg-muted text-[10px]">MB/s</span>
              </div>
            ) : (
              <span className="text-cobalt font-semibold">{t.toolbar.unlimited}</span>
            )}
            <button
              type="button"
              onClick={() => void toggleGlobalSpeedLimiter()}
              className={`w-7 h-4 rounded-full p-0.5 transition-colors flex items-center cursor-pointer ${
                settings.speedLimiterEnabled ? "bg-amber" : "bg-subtle"
              }`}
              aria-label="Toggle speed limiter"
            >
              <span
                className={`w-3 h-3 rounded-full bg-white shadow transition-transform ${
                  settings.speedLimiterEnabled ? "translate-x-3" : "translate-x-0"
                }`}
              />
            </button>
          </div>

          {/* Search Input */}
          <div className="relative flex items-center">
            <Search className="w-3.5 h-3.5 text-fg-muted absolute left-2.5 pointer-events-none" />
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder={t.toolbar.searchPlaceholder}
              className="w-48 lg:w-56 bg-canvas border border-hairline rounded pl-7 pr-6 py-1 text-xs text-fg placeholder:text-fg-muted focus:outline-none focus:border-cobalt transition-colors"
            />
            {searchQuery && (
              <button
                type="button"
                onClick={() => setSearchQuery("")}
                className="absolute right-1.5 text-fg-muted hover:text-fg cursor-pointer"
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
