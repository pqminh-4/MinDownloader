import React, { useCallback } from "react";
import { useShallow } from "zustand/react/shallow";
import {
  AlertTriangle,
  Archive,
  ExternalLink,
  FastForward,
  File,
  FileText,
  Film,
  FolderOpen,
  Music,
  PanelRight,
  Pause,
  PauseCircle,
  Play,
  Plus,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Terminal,
  Trash2,
  X,
} from "lucide-react";
import type { DownloadCategory, DownloadTaskSnapshot } from "../types/ipc";
import { useI18n } from "../hooks/useI18n";
import { tauriClient } from "../services/tauriClient";
import { useStudioStore } from "../stores/useStudioStore";
import {
  extractDomain,
  filterTasks,
  formatBytes,
  formatEta,
  formatIpcError,
  formatSpeed,
} from "../utils/formatters";
import { computeProgressVisualState } from "../utils/telemetryDiff";
import { LiquidProgressBar } from "./ui/LiquidProgressBar";

const CategoryIconTile = React.memo(
  ({
    category,
    isMediaStream,
  }: {
    category: DownloadCategory;
    isMediaStream: boolean;
  }) => {
    if (isMediaStream || category === "video") {
      return (
        <div className="w-8 h-8 rounded-lg bg-violet/12 text-violet flex items-center justify-center shrink-0">
          <Film className="w-4 h-4" />
        </div>
      );
    }
    switch (category) {
      case "compressed":
        return (
          <div className="w-8 h-8 rounded-lg bg-amber/12 text-amber flex items-center justify-center shrink-0">
            <Archive className="w-4 h-4" />
          </div>
        );
      case "programs":
        return (
          <div className="w-8 h-8 rounded-lg bg-cobalt/12 text-cobalt-hover flex items-center justify-center shrink-0">
            <Terminal className="w-4 h-4" />
          </div>
        );
      case "music":
        return (
          <div className="w-8 h-8 rounded-lg bg-sky-500/12 text-aurora-cyan flex items-center justify-center shrink-0">
            <Music className="w-4 h-4" />
          </div>
        );
      case "documents":
        return (
          <div className="w-8 h-8 rounded-lg bg-[var(--bg-elevated)] text-fg-secondary flex items-center justify-center shrink-0">
            <FileText className="w-4 h-4" />
          </div>
        );
      default:
        return (
          <div className="w-8 h-8 rounded-lg bg-[var(--bg-elevated)] text-fg-muted flex items-center justify-center shrink-0">
            <File className="w-4 h-4" />
          </div>
        );
    }
  }
);

CategoryIconTile.displayName = "CategoryIconTile";

interface DownloadRowProps {
  taskId: string;
}

/**
 * Surgically memoized Download Row: subscribes ONLY to its own tasksById[taskId].
 * Because reconcileTasksWithSharing preserves object identity for idle/paused/completed tasks,
 * ONLY actively downloading rows re-render on 140ms telemetry ticks.
 */
const DownloadRow: React.FC<DownloadRowProps> = React.memo(({ taskId }) => {
  const { t } = useI18n();

  const task = useStudioStore((s) => s.tasksById[taskId]);
  const isSelected = useStudioStore(
    (s) => s.selectedTaskId === taskId && s.inspectorOpen
  );
  const isChecked = useStudioStore((s) => s.checkedTaskIds.includes(taskId));

  const selectTask = useStudioStore((s) => s.selectTask);
  const toggleCheckTask = useStudioStore((s) => s.toggleCheckTask);
  const openAddModal = useStudioStore((s) => s.openAddModal);
  const openDeleteModal = useStudioStore((s) => s.openDeleteModal);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const pushToast = useStudioStore((s) => s.pushToast);

  if (!task) return null;

  const { ratio, percent, indeterminate } = computeProgressVisualState(
    task.downloadedBytes,
    task.totalBytes,
    task.status
  );

  const domain = extractDomain(task.url);
  const isRunning = task.status === "downloading" || task.status === "probing";
  const isBusyPostProcess =
    task.status === "merging_media" || task.status === "verifying_checksum";
  const hasSplit = task.segments.some(
    (s) => s.wasSplit && s.state === "downloading"
  );

  const handleTogglePauseResume = async (e: React.MouseEvent) => {
    e.stopPropagation();
    if (isBusyPostProcess) return;
    try {
      if (isRunning) {
        await tauriClient.pauseDownload(task.id);
      } else if (task.status !== "completed") {
        await tauriClient.resumeDownload(task.id);
      }
      await refreshTasksAndQueues();
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to update download state"));
    }
  };

  const handleOpenFile = async () => {
    try {
      await tauriClient.openTaskFile(task.id);
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to open file"));
    }
  };

  const handleOpenFolder = async () => {
    try {
      await tauriClient.openTaskFolder(task.id);
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to open folder"));
    }
  };

  const handleOpenTransfer = async () => {
    try {
      await tauriClient.openTransferWindow(task.id);
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to open transfer popup"));
    }
  };

  const statusPill = (() => {
    if (task.status === "failed") {
      return (
        <span
          title={task.errorMessage ?? ""}
          className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded text-[10px] font-medium bg-crimson/12 text-crimson whitespace-nowrap shrink-0"
        >
          <AlertTriangle className="w-2.5 h-2.5 shrink-0" />
          {t.table.statusFailed}
        </span>
      );
    }
    if (task.status === "completed") {
      if (task.checksumVerified === true) {
        return (
          <span className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded text-[10px] font-medium bg-emerald/12 text-emerald whitespace-nowrap shrink-0">
            <ShieldCheck className="w-2.5 h-2.5 shrink-0" />
            {t.table.statusVerified}
          </span>
        );
      }
      if (task.checksumVerified === false) {
        return (
          <span className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded text-[10px] font-medium bg-crimson/12 text-crimson whitespace-nowrap shrink-0">
            <ShieldAlert className="w-2.5 h-2.5 shrink-0" />
            {t.table.statusMismatch}
          </span>
        );
      }
      return null;
    }
    if (task.status === "merging_media") {
      return (
        <span className="px-1.5 py-0.5 rounded text-[10px] font-mono font-medium bg-violet/12 text-violet whitespace-nowrap shrink-0">
          {t.table.statusMerging}
        </span>
      );
    }
    if (task.status === "verifying_checksum") {
      return (
        <span className="px-1.5 py-0.5 rounded text-[10px] font-mono font-medium bg-cobalt/12 text-cobalt-hover whitespace-nowrap shrink-0">
          {t.table.statusVerifying}
        </span>
      );
    }
    if (task.status === "paused") {
      return (
        <span className="px-1.5 py-0.5 rounded text-[10px] font-medium bg-amber/12 text-amber whitespace-nowrap shrink-0">
          {t.table.statusPaused}
        </span>
      );
    }
    if (task.status === "queued") {
      return (
        <span className="px-1.5 py-0.5 rounded text-[10px] font-medium bg-[var(--bg-elevated)] text-fg-muted whitespace-nowrap shrink-0">
          {t.table.statusQueued}
        </span>
      );
    }
    if (hasSplit) {
      return (
        <span className="px-1.5 py-0.5 rounded text-[10px] font-mono font-medium bg-amber/12 text-amber whitespace-nowrap shrink-0">
          Split
        </span>
      );
    }
    return null;
  })();

  return (
    <div
      role="row"
      onClick={() => selectTask(task.id, true)}
      onDoubleClick={() => {
        if (task.status === "completed") {
          void handleOpenFile();
        } else {
          void handleOpenTransfer();
        }
      }}
      className={`download-row-contain group relative flex flex-col @3xl:flex-row @3xl:items-center gap-2 @3xl:gap-4 px-4 py-3 border-b border-hairline/75 transition-colors cursor-pointer ${
        isSelected
          ? "bg-[var(--glass-row-selected)]"
          : "hover:bg-[var(--glass-row-hover)]"
      }`}
    >
      {/* Crisp left accent bar when row is inspected */}
      {isSelected && (
        <span className="absolute left-0 top-1.5 bottom-1.5 w-[2.5px] rounded-r-full bg-cobalt" />
      )}

      {/* Primary File Identity Block (always gets generous full width in compact mode) */}
      <div className="flex items-center gap-3 min-w-0 flex-1 pr-9 @3xl:pr-0">
        {/* Checkbox (subtle at rest, revealed on hover/checked) */}
        <div
          onClick={(e) => e.stopPropagation()}
          className={`shrink-0 flex items-center transition-opacity ${
            isChecked
              ? "opacity-100"
              : "opacity-0 group-hover:opacity-100 focus-within:opacity-100"
          }`}
        >
          <input
            type="checkbox"
            checked={isChecked}
            onChange={() => toggleCheckTask(task.id)}
            aria-label={`Select ${task.fileName}`}
            className="glass-checkbox cursor-pointer"
          />
        </div>

        {/* File Category Icon */}
        <CategoryIconTile
          category={task.category}
          isMediaStream={task.isMediaStream}
        />

        {/* Filename + Calm Meta Line */}
        <div className="flex-1 min-w-0 flex flex-col gap-0.5">
          <div className="flex items-center gap-1.5 min-w-0">
            <span
              className="text-[13px] font-medium text-fg truncate"
              title={task.fileName}
            >
              {task.fileName}
            </span>
            {task.isMediaStream && (
              <span className="shrink-0 whitespace-nowrap px-1.5 py-0.5 rounded text-[9.5px] font-mono font-medium bg-violet/12 text-violet">
                yt-dlp
              </span>
            )}
            {statusPill}
          </div>

          <div className="flex items-center gap-1.5 text-[11px] text-fg-muted min-w-0">
            <span className="truncate max-w-[170px]">{domain}</span>
            <span className="shrink-0">·</span>
            <span className="font-mono tabular-nums shrink-0">
              {formatBytes(task.totalBytes)}
            </span>
            {task.status !== "completed" && task.activeConnections > 0 && (
              <>
                <span className="shrink-0">·</span>
                <span className="font-mono tabular-nums text-fg-secondary shrink-0">
                  {task.activeConnections}/{task.maxConnections}{" "}
                  {t.app.threads.toLowerCase()}
                </span>
              </>
            )}
            {task.errorMessage && (
              <>
                <span className="shrink-0">·</span>
                <span className="text-crimson truncate">{task.errorMessage}</span>
              </>
            )}
          </div>
        </div>
      </div>

      {/* Wide Smooth Liquid Progress Bar + Precision Telemetry */}
      <div className="pl-[68px] @3xl:pl-0 @3xl:w-[260px] @4xl:w-[320px] shrink-0 flex flex-col gap-1.5">
        <div className="flex items-center justify-between gap-2 text-[11px] font-mono tabular-nums leading-none">
          <div className="flex items-center gap-1.5 min-w-0">
            <span
              className={`font-semibold shrink-0 ${
                task.status === "completed"
                  ? "text-emerald"
                  : task.status === "failed"
                    ? "text-crimson"
                    : "text-fg"
              }`}
            >
              {indeterminate
                ? "…"
                : `${percent.toFixed(task.status === "downloading" ? 1 : 0)}%`}
            </span>
            <span className="text-fg-muted truncate text-[10.5px]">
              {task.status === "completed"
                ? t.table.statusCompleted
                : `${formatBytes(task.downloadedBytes)}${
                    task.totalBytes ? ` / ${formatBytes(task.totalBytes)}` : ""
                  }`}
            </span>
          </div>

          <div className="flex items-center gap-2 shrink-0">
            {isRunning && task.speedBps > 0 && (
              <span className="font-semibold text-emerald">
                {formatSpeed(task.speedBps)}
              </span>
            )}
            {task.status !== "completed" && task.etaSeconds !== null && (
              <span className="text-fg-muted text-[10.5px]">
                {formatEta(task.etaSeconds)}
              </span>
            )}
          </div>
        </div>

        <LiquidProgressBar
          ratio={ratio}
          status={task.status}
          indeterminate={indeterminate}
          isMediaStream={task.isMediaStream}
          hasDynamicSplit={hasSplit}
          size="sm"
        />
      </div>

      {/* Hover-Reveal Actions: floating clean pill in compact mode, inline on wide viewports */}
      <div
        onClick={(e) => e.stopPropagation()}
        className="absolute right-3 top-2.5 @3xl:static @3xl:w-[132px] shrink-0 flex items-center justify-end gap-0.5"
      >
        <div
          className={`flex items-center gap-0.5 rounded-lg @3xl:rounded-none px-1 py-0.5 @3xl:p-0 bg-[var(--bg-surface)]/95 @3xl:bg-transparent border border-hairline @3xl:border-none shadow-sm @3xl:shadow-none transition-opacity duration-120 ${
            isSelected
              ? "opacity-100 pointer-events-auto"
              : "opacity-0 pointer-events-none group-hover:opacity-100 group-hover:pointer-events-auto focus-within:opacity-100 focus-within:pointer-events-auto"
          }`}
        >
          <button
            type="button"
            onClick={() => void handleOpenFolder()}
            title={t.table.actionOpenFolder}
            className="w-7 h-7 icon-btn-ghost cursor-pointer"
          >
            <FolderOpen className="w-3.5 h-3.5" />
          </button>

          <button
            type="button"
            onClick={() => void handleOpenTransfer()}
            title={t.table.actionTransferPopup}
            className="w-7 h-7 icon-btn-ghost cursor-pointer"
          >
            <ExternalLink className="w-3.5 h-3.5" />
          </button>

          {task.status !== "completed" && (
            <button
              type="button"
              onClick={() => openAddModal({ refreshTask: task })}
              title={t.table.actionRefreshUrl}
              className="w-7 h-7 icon-btn-ghost cursor-pointer"
            >
              <RefreshCw className="w-3.5 h-3.5" />
            </button>
          )}

          <button
            type="button"
            onClick={() => openDeleteModal([task.id])}
            title={t.table.actionDelete}
            className="w-7 h-7 rounded-[7px] flex items-center justify-center text-fg-muted hover:text-crimson hover:bg-crimson/12 transition-colors cursor-pointer"
          >
            <Trash2 className="w-3.5 h-3.5" />
          </button>
        </div>

        {/* Always-accessible Primary Action (Pause/Resume or hover Open File) */}
        {task.status !== "completed" ? (
          <button
            type="button"
            disabled={isBusyPostProcess}
            onClick={(e) => void handleTogglePauseResume(e)}
            title={isRunning ? t.table.actionPause : t.table.actionResume}
            className="w-7 h-7 rounded-[7px] flex items-center justify-center text-fg-secondary hover:bg-[var(--bg-elevated)] transition-colors cursor-pointer disabled:opacity-35"
          >
            {isRunning ? (
              <Pause className="w-3.5 h-3.5 text-amber" />
            ) : (
              <Play className="w-3.5 h-3.5 text-emerald" />
            )}
          </button>
        ) : (
          <button
            type="button"
            onClick={() => void handleOpenFile()}
            title={t.table.actionOpenFile}
            className="w-7 h-7 rounded-[7px] flex items-center justify-center text-fg-muted opacity-0 group-hover:opacity-100 hover:text-emerald hover:bg-emerald/12 transition-all cursor-pointer"
          >
            <Play className="w-3.5 h-3.5" />
          </button>
        )}
      </div>
    </div>
  );
});

DownloadRow.displayName = "DownloadRow";

export const DownloadTable: React.FC = () => {
  const { t } = useI18n();

  const activeCategory = useStudioStore((s) => s.activeCategory);
  const activeQueueFilter = useStudioStore((s) => s.activeQueueFilter);
  const searchQuery = useStudioStore((s) => s.searchQuery);
  const queues = useStudioStore((s) => s.queues);
  const checkedTaskIds = useStudioStore((s) => s.checkedTaskIds);
  const activeTaskCount = useStudioStore((s) => s.activeTaskCount);
  const inspectorOpen = useStudioStore((s) => s.inspectorOpen);
  const setInspectorOpen = useStudioStore((s) => s.setInspectorOpen);

  const setCheckedTasks = useStudioStore((s) => s.setCheckedTasks);
  const openAddModal = useStudioStore((s) => s.openAddModal);
  const openDeleteModal = useStudioStore((s) => s.openDeleteModal);
  const openCommandPalette = useStudioStore((s) => s.openCommandPalette);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const pushToast = useStudioStore((s) => s.pushToast);

  // Shallow selector returns stable string[] of visible IDs -> 0 re-renders on byte ticks!
  const visibleTaskIds = useStudioStore(
    useShallow((s) =>
      filterTasks(s.tasks, {
        category: s.activeCategory,
        queueId: s.activeQueueFilter,
        searchQuery: s.searchQuery,
      }).map((task: DownloadTaskSnapshot) => task.id)
    )
  );

  const visibleIdSet = new Set(visibleTaskIds);
  const visibleCheckedIds = checkedTaskIds.filter((id) => visibleIdSet.has(id));
  const allVisibleChecked =
    visibleTaskIds.length > 0 && visibleCheckedIds.length === visibleTaskIds.length;

  const headingLabel = (() => {
    if (activeQueueFilter) {
      return (
        queues.find((q) => q.id === activeQueueFilter)?.name ??
        t.sidebar.queuesHeader
      );
    }
    switch (activeCategory) {
      case "all":
        return t.sidebar.catAll;
      case "active":
        return t.sidebar.catActive;
      case "completed":
        return t.sidebar.catCompleted;
      case "compressed":
        return t.sidebar.catCompressed;
      case "programs":
        return t.sidebar.catPrograms;
      case "video":
        return t.sidebar.catVideo;
      case "music":
        return t.sidebar.catMusic;
      case "documents":
        return t.sidebar.catDocuments;
      default:
        return t.sidebar.catOther;
    }
  })();

  const handleToggleAllVisible = useCallback(() => {
    if (allVisibleChecked) {
      setCheckedTasks(checkedTaskIds.filter((id) => !visibleIdSet.has(id)));
    } else {
      const merged = new Set([...checkedTaskIds, ...visibleTaskIds]);
      setCheckedTasks(Array.from(merged));
    }
  }, [allVisibleChecked, checkedTaskIds, setCheckedTasks, visibleTaskIds, visibleIdSet]);

  const handleBulkResume = async () => {
    if (visibleCheckedIds.length === 0) return;
    const results = await Promise.allSettled(
      visibleCheckedIds.map((id) => tauriClient.resumeDownload(id))
    );
    const rejected = results.find(
      (r): r is PromiseRejectedResult => r.status === "rejected"
    );
    if (rejected) {
      pushToast("error", formatIpcError(rejected.reason, "Failed to resume"));
    }
    await refreshTasksAndQueues();
  };

  const handleBulkPause = async () => {
    if (visibleCheckedIds.length === 0) return;
    const results = await Promise.allSettled(
      visibleCheckedIds.map((id) => tauriClient.pauseDownload(id))
    );
    const rejected = results.find(
      (r): r is PromiseRejectedResult => r.status === "rejected"
    );
    if (rejected) {
      pushToast("error", formatIpcError(rejected.reason, "Failed to pause"));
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

  return (
    <div className="@container flex-1 flex flex-col min-w-0 min-h-0">
      {/* Slim Contextual List Header / Bulk Action Bar */}
      <div
        className={`h-10 px-4 border-b border-hairline shrink-0 flex items-center justify-between gap-3 transition-colors ${
          visibleCheckedIds.length > 0 ? "bg-[var(--accent-soft)]" : ""
        }`}
      >
        <div className="flex items-center gap-3 min-w-0">
          {visibleTaskIds.length > 0 && (
            <input
              type="checkbox"
              checked={allVisibleChecked}
              onChange={handleToggleAllVisible}
              aria-label="Select all visible downloads"
              className="glass-checkbox cursor-pointer shrink-0"
            />
          )}

          {visibleCheckedIds.length > 0 ? (
            <div className="flex items-center gap-2 text-xs">
              <span className="font-semibold text-cobalt-hover font-mono tabular-nums">
                {visibleCheckedIds.length} {t.table.selectedCount}
              </span>
              <span className="h-3.5 w-px bg-hairline" />
              <button
                type="button"
                onClick={() => void handleBulkResume()}
                className="px-2 py-1 rounded-md hover:bg-emerald/15 text-fg-secondary hover:text-emerald font-medium flex items-center gap-1 transition-colors cursor-pointer"
              >
                <Play className="w-3 h-3" />
                <span>{t.toolbar.resume}</span>
              </button>
              <button
                type="button"
                onClick={() => void handleBulkPause()}
                className="px-2 py-1 rounded-md hover:bg-amber/15 text-fg-secondary hover:text-amber font-medium flex items-center gap-1 transition-colors cursor-pointer"
              >
                <Pause className="w-3 h-3" />
                <span>{t.toolbar.pause}</span>
              </button>
              <button
                type="button"
                onClick={() => openDeleteModal(visibleCheckedIds)}
                className="px-2 py-1 rounded-md hover:bg-crimson/15 text-fg-secondary hover:text-crimson font-medium flex items-center gap-1 transition-colors cursor-pointer"
              >
                <Trash2 className="w-3 h-3" />
                <span>{t.toolbar.delete}</span>
              </button>
              <button
                type="button"
                onClick={() => setCheckedTasks([])}
                title={t.app.dismiss}
                className="p-1 rounded-md text-fg-muted hover:text-fg hover:bg-[var(--bg-elevated)] transition-colors cursor-pointer"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </div>
          ) : (
            <div className="flex items-center gap-2 min-w-0">
              <h1 className="text-xs font-semibold text-fg truncate">
                {headingLabel}
              </h1>
              <span className="px-1.5 py-0.2 rounded-md bg-[var(--bg-elevated)] font-mono text-[10.5px] text-fg-muted tabular-nums">
                {visibleTaskIds.length}
              </span>
            </div>
          )}
        </div>

        {/* Right List Controls: Resume/Pause All + Inspector Drawer Toggle */}
        <div className="flex items-center gap-1 shrink-0">
          {visibleTaskIds.length > 0 && visibleCheckedIds.length === 0 && (
            <>
              <button
                type="button"
                onClick={() => void handleResumeAll()}
                title={t.toolbar.resumeAll}
                className="h-7 px-2 rounded-md icon-btn-ghost text-[11px] font-medium gap-1 cursor-pointer"
              >
                <FastForward className="w-3.5 h-3.5 text-emerald" />
                <span className="hidden lg:inline">{t.toolbar.resumeAll}</span>
              </button>
              <button
                type="button"
                onClick={() => void handlePauseAll()}
                disabled={activeTaskCount === 0}
                title={t.toolbar.pauseAll}
                className="h-7 px-2 rounded-md icon-btn-ghost text-[11px] font-medium gap-1 cursor-pointer"
              >
                <PauseCircle className="w-3.5 h-3.5 text-amber" />
                <span className="hidden lg:inline">{t.toolbar.pauseAll}</span>
              </button>
              <span className="h-3.5 w-px bg-hairline mx-0.5" />
            </>
          )}

          <button
            type="button"
            onClick={() => setInspectorOpen(!inspectorOpen)}
            title={inspectorOpen ? t.inspector.collapse : t.inspector.expand}
            className={`h-7 px-2 rounded-md flex items-center gap-1 text-[11px] font-medium transition-colors cursor-pointer ${
              inspectorOpen
                ? "bg-[var(--accent-soft)] text-cobalt-hover"
                : "icon-btn-ghost"
            }`}
          >
            <PanelRight className="w-3.5 h-3.5" />
            <span className="hidden sm:inline">{t.table.inspectBtn}</span>
          </button>
        </div>
      </div>

      {/* Scrollable Rich-Row List or Clean Empty State */}
      {visibleTaskIds.length === 0 ? (
        <div className="flex-1 flex flex-col items-center justify-center p-8 text-center">
          <div className="p-7 rounded-2xl glass-card max-w-sm flex flex-col items-center">
            <div className="w-11 h-11 rounded-xl bg-[var(--accent-soft)] text-cobalt-hover flex items-center justify-center mb-3.5">
              <Sparkles className="w-5 h-5" />
            </div>
            <h3 className="text-sm font-semibold text-fg tracking-tight">
              {t.table.emptyTitle}
            </h3>
            <p className="text-xs text-fg-muted mt-1.5 leading-relaxed">
              {t.table.emptySubtitle}
            </p>
            <div className="mt-5 flex items-center gap-2">
              <button
                type="button"
                onClick={() => openAddModal()}
                className="px-3.5 py-1.5 rounded-lg aurora-cta text-xs font-medium flex items-center gap-1.5 cursor-pointer"
              >
                <Plus className="w-3.5 h-3.5" />
                <span>{t.toolbar.addUrl.replace(/^\+\s*/, "")}</span>
              </button>
              <button
                type="button"
                onClick={openCommandPalette}
                className="px-3 py-1.5 rounded-lg glass-card-interactive text-xs text-fg-secondary hover:text-fg flex items-center gap-1.5 cursor-pointer"
              >
                <span>{t.toolbar.commandHint}</span>
                <kbd className="glass-kbd">Ctrl K</kbd>
              </button>
            </div>
          </div>
        </div>
      ) : (
        <div role="table" className="flex-1 min-h-0 overflow-y-auto">
          {visibleTaskIds.map((id) => (
            <DownloadRow key={id} taskId={id} />
          ))}
        </div>
      )}
    </div>
  );
};
