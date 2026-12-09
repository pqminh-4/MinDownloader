import React, { useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Activity,
  ArrowUpCircle,
  CalendarClock,
  Film,
  Gauge,
  Layers,
  Moon,
  PictureInPicture2,
  Plus,
  Search,
  Settings,
  Sun,
  X,
} from "lucide-react";
import { useI18n } from "../hooks/useI18n";
import { isTauriRuntime } from "../services/tauriClient";
import { useStudioStore } from "../stores/useStudioStore";
import {
  bpsToMbpsString,
  formatSpeed,
  parseMbpsToBps,
} from "../utils/formatters";
import { BrandLogo } from "./ui/BrandLogo";
import { GlassSwitch } from "./ui/GlassSwitch";
import { WindowControls } from "./ui/WindowControls";

const SPEED_PRESETS_MBPS = [5, 15, 25, 50];

/**
 * Isolated telemetry pill so 140ms speed/connection updates never re-render TopCommandBar.
 */
const LiveSpeedPill: React.FC = React.memo(() => {
  const { t } = useI18n();
  const totalDownloadSpeedBps = useStudioStore((s) => s.totalDownloadSpeedBps);
  const activeConnectionsCount = useStudioStore((s) => s.activeConnectionsCount);
  const isDownloading = totalDownloadSpeedBps > 0;

  return (
    <div className="hidden lg:flex items-center gap-2 px-2.5 h-7 rounded-lg bg-[var(--bg-elevated)] border border-hairline font-mono text-[11px] tabular-nums shrink-0">
      <Activity
        className={`w-3.5 h-3.5 shrink-0 ${
          isDownloading ? "text-emerald" : "text-fg-muted"
        }`}
      />
      <span
        className={`font-semibold ${
          isDownloading ? "text-emerald" : "text-fg-secondary"
        }`}
      >
        {formatSpeed(totalDownloadSpeedBps)}
      </span>
      {activeConnectionsCount > 0 && (
        <>
          <span className="h-3 w-px bg-hairline" />
          <span className="text-fg-muted">
            {activeConnectionsCount} {t.app.threads.toLowerCase()}
          </span>
        </>
      )}
    </div>
  );
});

LiveSpeedPill.displayName = "LiveSpeedPill";

const TopBrandBadge: React.FC = React.memo(() => {
  const activeTaskCount = useStudioStore((s) => s.activeTaskCount);
  return <BrandLogo size={24} active={activeTaskCount > 0} dragRegion />;
});

TopBrandBadge.displayName = "TopBrandBadge";

export const TopCommandBar: React.FC = () => {
  const { t, lang, setLanguage } = useI18n();

  const searchQuery = useStudioStore((s) => s.searchQuery);
  const setSearchQuery = useStudioStore((s) => s.setSearchQuery);
  const theme = useStudioStore((s) => s.settings.theme);
  const resolvedTheme = useStudioStore((s) => s.resolvedTheme);
  const speedLimiterEnabled = useStudioStore((s) => s.settings.speedLimiterEnabled);
  const globalSpeedLimitBps = useStudioStore((s) => s.settings.globalSpeedLimitBps);
  const showMiniWidget = useStudioStore((s) => s.settings.showMiniWidget);

  const setTheme = useStudioStore((s) => s.setTheme);
  const toggleGlobalSpeedLimiter = useStudioStore((s) => s.toggleGlobalSpeedLimiter);
  const updateGlobalSpeedLimitBps = useStudioStore((s) => s.updateGlobalSpeedLimitBps);
  const toggleMiniWidget = useStudioStore((s) => s.toggleMiniWidget);

  const openAddModal = useStudioStore((s) => s.openAddModal);
  const openMediaModal = useStudioStore((s) => s.openMediaModal);
  const openBatchModal = useStudioStore((s) => s.openBatchModal);
  const openQueueModal = useStudioStore((s) => s.openQueueModal);
  const openSettingsModal = useStudioStore((s) => s.openSettingsModal);
  const openCommandPalette = useStudioStore((s) => s.openCommandPalette);
  const openUpdateModal = useStudioStore((s) => s.openUpdateModal);
  const updateInfo = useStudioStore((s) => s.updateInfo);

  const [limitPopoverOpen, setLimitPopoverOpen] = useState(false);
  const [limitInput, setLimitInput] = useState<string>(
    () => bpsToMbpsString(globalSpeedLimitBps) || "25"
  );
  const popoverRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const formatted = bpsToMbpsString(globalSpeedLimitBps);
    if (formatted) {
      setLimitInput(formatted);
    }
  }, [globalSpeedLimitBps]);

  useEffect(() => {
    if (!limitPopoverOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (popoverRef.current && !popoverRef.current.contains(e.target as Node)) {
        setLimitPopoverOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setLimitPopoverOpen(false);
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [limitPopoverOpen]);

  const handleToggleTheme = () => {
    // 1-click instant flip relative to the actual visible theme (aware of OS dark/light)
    const next = resolvedTheme === "dark" ? "light" : "dark";
    void setTheme(next);
  };

  const handleResetSystemTheme = (e: React.MouseEvent) => {
    e.preventDefault();
    void setTheme("system");
  };

  const commitSpeedLimit = (raw = limitInput) => {
    const bps = parseMbpsToBps(raw);
    if (bps) {
      void updateGlobalSpeedLimitBps(bps);
    } else {
      setLimitInput(bpsToMbpsString(globalSpeedLimitBps) || "25");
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

  const ThemeIcon = resolvedTheme === "dark" ? Moon : Sun;
  const themeTitle =
    theme === "system"
      ? `${t.toolbar.themeSystem} (${
          resolvedTheme === "dark" ? t.settingsModal.themeDarkShort : t.settingsModal.themeLightShort
        })`
      : resolvedTheme === "dark"
        ? t.toolbar.themeDark
        : t.toolbar.themeLight;

  return (
    <header
      data-tauri-drag-region
      onDoubleClick={handleTitleDoubleClick}
      className="relative z-30 h-12 shrink-0 glass-topbar px-3 flex items-center justify-between gap-2.5"
    >
      {/* Left: Brand Identity */}
      <div data-tauri-drag-region className="flex items-center gap-2 min-w-0 shrink-0">
        <TopBrandBadge />
        <span
          data-tauri-drag-region
          className="font-semibold text-[13px] tracking-[-0.015em] text-fg truncate"
        >
          {t.app.name}
        </span>

        {updateInfo?.available && updateInfo.latestVersion && (
          <button
            type="button"
            onClick={openUpdateModal}
            title={t.updater.topbarBadgeTooltip}
            className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-cobalt/14 hover:bg-cobalt/22 text-cobalt-hover border border-cobalt/30 transition-colors cursor-pointer"
          >
            <ArrowUpCircle className="w-3 h-3 shrink-0" />
            <span>v{updateInfo.latestVersion}</span>
          </button>
        )}

        {!isTauriRuntime() && (
          <span className="hidden 2xl:inline-flex px-1.5 py-0.5 rounded-md text-[9.5px] font-mono bg-amber/12 text-amber border border-amber/25">
            DEMO
          </span>
        )}
      </div>

      {/* Center: Unified Search + Ctrl+K Trigger & Live Speed Pill */}
      <div className="flex items-center gap-2 flex-1 justify-center max-w-xl min-w-0">
        <div className="relative flex items-center w-full max-w-[340px]">
          <Search className="w-3.5 h-3.5 text-fg-muted absolute left-2.5 pointer-events-none" />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder={t.toolbar.searchPlaceholder}
            className="w-full h-7.5 glass-input rounded-lg pl-8 pr-14 text-xs text-fg placeholder:text-fg-muted focus:outline-none"
          />
          {searchQuery ? (
            <button
              type="button"
              onClick={() => setSearchQuery("")}
              className="absolute right-2 p-0.5 text-fg-muted hover:text-fg cursor-pointer"
              aria-label="Clear search"
            >
              <X className="w-3 h-3" />
            </button>
          ) : (
            <button
              type="button"
              onClick={openCommandPalette}
              title="Command Palette (Ctrl+K)"
              className="absolute right-1.5 px-1.5 py-0.5 rounded text-[10px] font-mono text-fg-muted hover:text-fg bg-[var(--bg-elevated)] border border-hairline transition-colors cursor-pointer"
            >
              Ctrl K
            </button>
          )}
        </div>

        <LiveSpeedPill />
      </div>

      {/* Right: Primary Add CTA + Minimal Tool Icons + Window Controls */}
      <div className="flex items-center gap-1 shrink-0">
        <button
          type="button"
          onClick={() => openAddModal()}
          title={t.toolbar.addUrlHint}
          className="h-7.5 px-3 rounded-lg aurora-cta text-xs font-medium flex items-center gap-1.5 cursor-pointer mr-1"
        >
          <Plus className="w-3.5 h-3.5 stroke-[2.4]" />
          <span>{t.toolbar.addUrl.replace(/^\+\s*/, "")}</span>
        </button>

        <button
          type="button"
          onClick={() => openMediaModal()}
          title={t.toolbar.mediaGrabberHint}
          className="h-7.5 px-2 rounded-lg icon-btn-ghost gap-1.5 text-xs font-medium cursor-pointer"
        >
          <Film className="w-3.5 h-3.5 text-violet" />
          <span className="hidden xl:inline text-fg-secondary">
            {t.toolbar.mediaGrabber}
          </span>
        </button>

        <button
          type="button"
          onClick={() => openBatchModal()}
          title={t.toolbar.batchUrlHint}
          className="w-7.5 h-7.5 icon-btn-ghost cursor-pointer"
        >
          <Layers className="w-3.5 h-3.5" />
        </button>

        <button
          type="button"
          onClick={() => openQueueModal()}
          title={t.toolbar.schedulerHint}
          className="w-7.5 h-7.5 icon-btn-ghost cursor-pointer"
        >
          <CalendarClock className="w-3.5 h-3.5" />
        </button>

        {/* Speed Limiter Popover Trigger */}
        <div ref={popoverRef} className="relative">
          <button
            type="button"
            onClick={() => setLimitPopoverOpen((v) => !v)}
            title={
              speedLimiterEnabled
                ? `${t.toolbar.speedLimit} ${limitInput} MB/s`
                : `${t.toolbar.speedLimit} ${t.toolbar.unlimited}`
            }
            className={`h-7.5 px-2 rounded-lg flex items-center gap-1 text-[11px] font-mono transition-colors cursor-pointer ${
              speedLimiterEnabled
                ? "bg-amber/12 text-amber border border-amber/30 font-semibold"
                : "icon-btn-ghost"
            }`}
          >
            <Gauge className="w-3.5 h-3.5" />
            {speedLimiterEnabled && (
              <span className="hidden sm:inline tabular-nums">{limitInput}M</span>
            )}
          </button>

          {limitPopoverOpen && (
            <div className="absolute right-0 top-9 z-50 w-60 rounded-xl surface-popover p-3 space-y-3">
              <div className="flex items-center justify-between gap-2">
                <span className="text-xs font-semibold text-fg flex items-center gap-1.5">
                  <Gauge className="w-3.5 h-3.5 text-amber" />
                  {t.toolbar.speedLimit.replace(/:$/, "")}
                </span>
                <GlassSwitch
                  size="sm"
                  tone="amber"
                  checked={speedLimiterEnabled}
                  onChange={() => void toggleGlobalSpeedLimiter()}
                  ariaLabel="Toggle speed limiter"
                />
              </div>

              <div className="flex items-center gap-1.5">
                <input
                  type="number"
                  min={0.5}
                  step={1}
                  disabled={!speedLimiterEnabled}
                  value={limitInput}
                  onChange={(e) => setLimitInput(e.target.value)}
                  onBlur={() => commitSpeedLimit()}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      commitSpeedLimit();
                      setLimitPopoverOpen(false);
                    }
                  }}
                  className="flex-1 glass-input rounded-lg px-2.5 py-1.5 font-mono text-xs text-fg text-right disabled:opacity-50 focus:outline-none"
                />
                <span className="font-mono text-[11px] text-fg-muted">MB/s</span>
              </div>

              <div className="grid grid-cols-4 gap-1">
                {SPEED_PRESETS_MBPS.map((preset) => (
                  <button
                    key={preset}
                    type="button"
                    disabled={!speedLimiterEnabled}
                    onClick={() => {
                      const val = String(preset);
                      setLimitInput(val);
                      commitSpeedLimit(val);
                    }}
                    className="py-1 rounded-md text-[10.5px] font-mono bg-[var(--bg-elevated)] hover:bg-[var(--bg-subtle)] text-fg-secondary hover:text-fg disabled:opacity-40 transition-colors cursor-pointer"
                  >
                    {preset}M
                  </button>
                ))}
              </div>
            </div>
          )}
        </div>

        <span className="h-4 w-px bg-hairline mx-0.5" />

        <button
          type="button"
          onClick={() => void toggleMiniWidget()}
          title={t.toolbar.miniWidget}
          className={`w-7.5 h-7.5 rounded-lg flex items-center justify-center transition-colors cursor-pointer ${
            showMiniWidget
              ? "bg-cobalt/14 text-cobalt-hover border border-cobalt/30"
              : "icon-btn-ghost"
          }`}
        >
          <PictureInPicture2 className="w-3.5 h-3.5" />
        </button>

        <button
          type="button"
          onClick={() => void setLanguage(lang === "vi" ? "en" : "vi")}
          title={lang === "vi" ? "Switch to English" : "Chuyển sang Tiếng Việt"}
          className="h-7.5 px-1.5 rounded-lg icon-btn-ghost font-mono text-[10.5px] font-semibold cursor-pointer"
        >
          {lang.toUpperCase()}
        </button>

        <button
          type="button"
          onClick={handleToggleTheme}
          onContextMenu={handleResetSystemTheme}
          title={themeTitle}
          aria-label={themeTitle}
          className="relative w-7.5 h-7.5 icon-btn-ghost cursor-pointer"
        >
          <ThemeIcon className="w-3.5 h-3.5" />
          {theme === "system" && (
            <span
              className="absolute top-1.5 right-1.5 w-1.5 h-1.5 rounded-full bg-cobalt"
              aria-hidden="true"
            />
          )}
        </button>

        <button
          type="button"
          onClick={() => openSettingsModal("engine")}
          title={t.toolbar.settings}
          className="w-7.5 h-7.5 icon-btn-ghost cursor-pointer"
        >
          <Settings className="w-3.5 h-3.5" />
        </button>

        <WindowControls />
      </div>
    </header>
  );
};
