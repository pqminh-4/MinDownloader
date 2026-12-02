import React from "react";
import {
  AlertTriangle,
  Archive,
  CheckCircle2,
  ExternalLink,
  File,
  FileText,
  Film,
  FolderOpen,
  Music,
  Pause,
  Play,
  Plus,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Terminal,
  Trash2,
} from "lucide-react";
import type { DownloadCategory, DownloadTaskSnapshot } from "../types/ipc";
import { useI18n } from "../hooks/useI18n";
import { tauriClient } from "../services/tauriClient";
import { useStudioStore } from "../stores/useStudioStore";
import {
  computeProgressPercent,
  extractDomain,
  filterTasks,
  formatBytes,
  formatEta,
  formatIpcError,
  formatSpeed,
} from "../utils/formatters";
import { MiniSegmentBar } from "./SegmentMapBar";

function CategoryBadgeIcon({
  category,
  isMediaStream,
}: {
  category: DownloadCategory;
  isMediaStream: boolean;
}) {
  if (isMediaStream || category === "video") {
    return (
      <div className="w-7 h-7 rounded-lg bg-violet/15 border border-violet/30 text-violet flex items-center justify-center shrink-0">
        <Film className="w-3.5 h-3.5" />
      </div>
    );
  }
  switch (category) {
    case "compressed":
      return (
        <div className="w-7 h-7 rounded-lg bg-amber/14 border border-amber/30 text-amber flex items-center justify-center shrink-0">
          <Archive className="w-3.5 h-3.5" />
        </div>
      );
    case "programs":
      return (
        <div className="w-7 h-7 rounded-lg bg-indigo-500/15 border border-indigo-400/30 text-cobalt-hover flex items-center justify-center shrink-0">
          <Terminal className="w-3.5 h-3.5" />
        </div>
      );
    case "music":
      return (
        <div className="w-7 h-7 rounded-lg bg-cyan-500/14 border border-cyan-400/30 text-aurora-cyan flex items-center justify-center shrink-0">
          <Music className="w-3.5 h-3.5" />
        </div>
      );
    case "documents":
      return (
        <div className="w-7 h-7 rounded-lg bg-elevated border border-hairline text-fg-secondary flex items-center justify-center shrink-0">
          <FileText className="w-3.5 h-3.5" />
        </div>
      );
    default:
      return (
        <div className="w-7 h-7 rounded-lg bg-elevated border border-hairline text-fg-muted flex items-center justify-center shrink-0">
          <File className="w-3.5 h-3.5" />
        </div>
      );
  }
}

export const DownloadTable: React.FC = () => {
  const { t } = useI18n();

  const tasks = useStudioStore((s) => s.tasks);
  const selectedTaskId = useStudioStore((s) => s.selectedTaskId);
  const checkedTaskIds = useStudioStore((s) => s.checkedTaskIds);
  const activeCategory = useStudioStore((s) => s.activeCategory);
  const activeQueueFilter = useStudioStore((s) => s.activeQueueFilter);
  const searchQuery = useStudioStore((s) => s.searchQuery);

  const selectTask = useStudioStore((s) => s.selectTask);
  const toggleCheckTask = useStudioStore((s) => s.toggleCheckTask);
  const setCheckedTasks = useStudioStore((s) => s.setCheckedTasks);
  const openAddModal = useStudioStore((s) => s.openAddModal);
  const openDeleteModal = useStudioStore((s) => s.openDeleteModal);
  const openCommandPalette = useStudioStore((s) => s.openCommandPalette);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const pushToast = useStudioStore((s) => s.pushToast);

  const visibleTasks = filterTasks(tasks, {
    category: activeCategory,
    queueId: activeQueueFilter,
    searchQuery,
  });

  const allVisibleChecked =
    visibleTasks.length > 0 &&
    visibleTasks.every((task) => checkedTaskIds.includes(task.id));

  const handleToggleAllVisible = () => {
    if (allVisibleChecked) {
      const visibleSet = new Set(visibleTasks.map((x) => x.id));
      setCheckedTasks(checkedTaskIds.filter((id) => !visibleSet.has(id)));
    } else {
      const merged = new Set([
        ...checkedTaskIds,
        ...visibleTasks.map((x) => x.id),
      ]);
      setCheckedTasks(Array.from(merged));
    }
  };

  const handleTogglePauseResume = async (
    e: React.MouseEvent,
    task: DownloadTaskSnapshot
  ) => {
    e.stopPropagation();
    if (
      task.status === "merging_media" ||
      task.status === "verifying_checksum"
    ) {
      return;
    }
    try {
      if (task.status === "downloading" || task.status === "probing") {
        await tauriClient.pauseDownload(task.id);
      } else if (task.status !== "completed") {
        await tauriClient.resumeDownload(task.id);
      }
      await refreshTasksAndQueues();
    } catch (err) {
      pushToast(
        "error",
        formatIpcError(err, "Failed to update download state")
      );
    }
  };

  const handleSafeOpenFile = async (taskId: string) => {
    try {
      await tauriClient.openTaskFile(taskId);
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to open file"));
    }
  };

  const handleSafeOpenFolder = async (taskId: string) => {
    try {
      await tauriClient.openTaskFolder(taskId);
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to open folder"));
    }
  };

  const handleSafeOpenTransfer = async (taskId: string) => {
    try {
      await tauriClient.openTransferWindow(taskId);
    } catch (err) {
      pushToast(
        "error",
        formatIpcError(err, "Failed to open transfer popup")
      );
    }
  };

  const renderStatusBadge = (task: DownloadTaskSnapshot) => {
    const hasSplit = task.segments.some(
      (s) => s.wasSplit && s.state === "downloading"
    );

    switch (task.status) {
      case "probing":
        return (
          <span className="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-indigo-500/15 text-cobalt-hover border border-indigo-400/35">
            <span className="w-1.5 h-1.5 rounded-full bg-aurora-cyan animate-ping" />
            {t.table.statusProbing}
          </span>
        );
      case "queued":
        return (
          <span className="inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full text-[10px] font-mono font-medium bg-amber/14 text-amber border border-amber/30">
            {t.table.statusQueued}
          </span>
        );
      case "downloading":
        if (hasSplit) {
          return (
            <span className="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-amber/15 text-amber border border-amber/35 shadow-[0_0_12px_rgba(245,158,11,0.16)]">
              <span className="w-1.5 h-1.5 rounded-full bg-amber animate-pulse shadow-[0_0_6px_#F59E0B]" />
              {t.table.statusSplitting}
            </span>
          );
        }
        return (
          <span className="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-emerald/15 text-emerald border border-emerald/35 shadow-[0_0_12px_rgba(16,185,129,0.18)]">
            <span className="w-1.5 h-1.5 rounded-full bg-emerald animate-ping" />
            {t.table.statusDownloadingTurbo}
          </span>
        );
      case "merging_media":
        return (
          <span className="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-violet/15 text-violet border border-violet/35">
            <span className="w-1.5 h-1.5 rounded-full bg-violet animate-ping" />
            {t.table.statusMerging}
          </span>
        );
      case "verifying_checksum":
        return (
          <span className="inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-indigo-500/15 text-cobalt-hover border border-indigo-400/35">
            {t.table.statusVerifying}
          </span>
        );
      case "paused":
        return (
          <span className="inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full text-[10px] font-mono font-medium bg-amber/10 text-amber/90 border border-amber/25">
            {t.table.statusPaused}
          </span>
        );
      case "failed":
        return (
          <span
            title={task.errorMessage ?? ""}
            className="inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-crimson/15 text-crimson border border-crimson/35"
          >
            <AlertTriangle className="w-3 h-3" />
            {t.table.statusFailed}
          </span>
        );
      case "completed":
        if (task.checksumVerified === true) {
          return (
            <span className="inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-emerald/15 text-emerald border border-emerald/35">
              <ShieldCheck className="w-3 h-3" />
              {t.table.statusVerified}
            </span>
          );
        }
        if (task.checksumVerified === false) {
          return (
            <span className="inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-crimson/15 text-crimson border border-crimson/35">
              <ShieldAlert className="w-3 h-3" />
              {t.table.statusMismatch}
            </span>
          );
        }
        return (
          <span className="inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full text-[10px] font-mono font-medium glass-pill text-fg-secondary">
            <CheckCircle2 className="w-3 h-3 text-emerald" />
            {t.table.statusCompleted}
          </span>
        );
    }
  };

  if (visibleTasks.length === 0) {
    return (
      <div className="flex-1 flex flex-col items-center justify-center p-8 text-center">
        <div className="p-8 rounded-2xl glass-card aurora-border-subtle aurora-top-beam max-w-md flex flex-col items-center">
          <div className="w-14 h-14 rounded-2xl bg-gradient-to-br from-indigo-500/20 via-sky-500/15 to-violet-500/20 border border-indigo-400/30 flex items-center justify-center mb-4 shadow-[0_0_28px_rgba(99,102,241,0.25)]">
            <Sparkles className="w-6 h-6 text-aurora-cyan" />
          </div>
          <h3 className="text-sm font-bold text-fg tracking-tight">
            {t.table.emptyTitle}
          </h3>
          <p className="text-xs text-fg-muted mt-1.5 leading-relaxed">
            {t.table.emptySubtitle}
          </p>
          <div className="mt-5 flex items-center gap-2">
            <button
              type="button"
              onClick={() => openAddModal()}
              className="px-3.5 py-1.5 rounded-lg aurora-cta text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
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
    );
  }

  return (
    <div className="flex-1 min-h-0 overflow-auto">
      <table className="w-full text-left border-collapse">
        <thead className="sticky top-0 z-20 bg-surface/85 backdrop-blur-md border-b border-hairline">
          <tr className="text-[10px] font-mono uppercase tracking-[0.08em] text-fg-muted">
            <th className="py-2.5 px-2.5 w-8 text-center">
              <input
                type="checkbox"
                checked={allVisibleChecked}
                onChange={handleToggleAllVisible}
                className="glass-checkbox cursor-pointer"
              />
            </th>
            <th className="py-2.5 px-2 min-w-[175px]">{t.table.colFile}</th>
            <th className="py-2.5 px-2 whitespace-nowrap">{t.table.colSize}</th>
            <th className="py-2.5 px-2 min-w-[145px]">{t.table.colProgress}</th>
            <th className="py-2.5 px-2 text-right whitespace-nowrap">
              {t.table.colSpeed}
            </th>
            <th className="py-2.5 px-1.5 text-center whitespace-nowrap">
              {t.table.colConnections}
            </th>
            <th className="py-2.5 px-2 text-right whitespace-nowrap">
              {t.table.colEta}
            </th>
            <th className="py-2.5 px-2 text-center whitespace-nowrap">
              {t.table.colStatus}
            </th>
            <th className="py-2.5 px-2.5 text-right whitespace-nowrap">
              {t.table.colActions}
            </th>
          </tr>
        </thead>

        <tbody className="divide-y divide-hairline/60 text-xs">
          {visibleTasks.map((task) => {
            const isSelected = task.id === selectedTaskId;
            const isChecked = checkedTaskIds.includes(task.id);
            const pct = computeProgressPercent(
              task.downloadedBytes,
              task.totalBytes
            );
            const domain = extractDomain(task.url);
            const isRunning =
              task.status === "downloading" || task.status === "probing";
            const isBusyPostProcess =
              task.status === "merging_media" ||
              task.status === "verifying_checksum";

            return (
              <tr
                key={task.id}
                onClick={() => selectTask(task.id)}
                onDoubleClick={() => {
                  if (task.status === "completed") {
                    void handleSafeOpenFile(task.id);
                  } else {
                    void handleSafeOpenTransfer(task.id);
                  }
                }}
                className={`transition-colors duration-150 cursor-pointer group ${
                  isSelected
                    ? "bg-[var(--glass-row-selected)] shadow-[inset_3px_0_0_#6366F1,inset_0_1px_0_rgba(129,140,248,0.22)]"
                    : "hover:bg-[var(--glass-row-hover)]"
                }`}
              >
                {/* Checkbox */}
                <td
                  className="py-2.5 px-2.5 text-center"
                  onClick={(e) => e.stopPropagation()}
                >
                  <input
                    type="checkbox"
                    checked={isChecked}
                    onChange={() => toggleCheckTask(task.id)}
                    className="glass-checkbox cursor-pointer"
                  />
                </td>

                {/* Filename + Domain */}
                <td className="py-2.5 px-2 max-w-[230px] xl:max-w-[290px]">
                  <div className="flex items-center gap-2 min-w-0">
                    <CategoryBadgeIcon
                      category={task.category}
                      isMediaStream={task.isMediaStream}
                    />
                    <div className="flex flex-col min-w-0">
                      <span
                        className={`font-semibold truncate transition-colors ${
                          isSelected
                            ? "text-fg"
                            : "text-fg group-hover:text-cobalt-hover"
                        }`}
                        title={task.fileName}
                      >
                        {task.fileName}
                      </span>
                      <div className="flex items-center gap-1.5 text-[10px] font-mono text-fg-muted truncate">
                        <span>{domain}</span>
                        {task.isMediaStream && (
                          <>
                            <span>•</span>
                            <span className="text-violet font-semibold">yt-dlp</span>
                          </>
                        )}
                        {task.errorMessage && (
                          <>
                            <span>•</span>
                            <span className="text-crimson truncate">
                              {task.errorMessage}
                            </span>
                          </>
                        )}
                      </div>
                    </div>
                  </div>
                </td>

                {/* Size */}
                <td className="py-2.5 px-2 font-mono tabular-nums text-fg-secondary whitespace-nowrap">
                  {formatBytes(task.totalBytes)}
                </td>

                {/* Progress + Optical Mini Segment Map */}
                <td className="py-2.5 px-2">
                  <div className="flex flex-col gap-1 min-w-[138px] max-w-[210px]">
                    <div className="flex items-center justify-between gap-2 text-[10px] font-mono tabular-nums">
                      <span
                        className={`font-bold shrink-0 ${
                          task.status === "completed"
                            ? "text-emerald"
                            : task.status === "failed"
                              ? "text-crimson"
                              : "text-fg"
                        }`}
                      >
                        {pct.toFixed(task.status === "downloading" ? 1 : 0)}%
                      </span>
                      <span className="text-fg-muted truncate">
                        {formatBytes(task.downloadedBytes)}
                        {task.totalBytes ? ` / ${formatBytes(task.totalBytes)}` : ""}
                      </span>
                    </div>
                    <MiniSegmentBar task={task} />
                  </div>
                </td>

                {/* Live Speed */}
                <td className="py-2.5 px-2 text-right font-mono tabular-nums whitespace-nowrap">
                  {isRunning ? (
                    <span className="font-bold text-emerald drop-shadow-[0_0_8px_rgba(16,185,129,0.28)]">
                      {formatSpeed(task.speedBps)}
                    </span>
                  ) : (
                    <span className="text-fg-muted">—</span>
                  )}
                </td>

                {/* Connections */}
                <td className="py-2.5 px-1.5 text-center font-mono tabular-nums whitespace-nowrap">
                  {task.status === "completed" ? (
                    <span className="text-[10px] text-fg-muted">—</span>
                  ) : (
                    <span
                      className={`px-1.5 py-0.5 rounded-md text-[10px] font-semibold border ${
                        task.activeConnections > 0
                          ? "bg-indigo-500/15 border-indigo-400/35 text-aurora-cyan"
                          : "bg-elevated/70 border-hairline text-fg-muted"
                      }`}
                    >
                      {task.activeConnections}/{task.maxConnections}
                    </span>
                  )}
                </td>

                {/* ETA */}
                <td className="py-2.5 px-2 text-right font-mono tabular-nums text-fg-secondary whitespace-nowrap">
                  {task.status === "completed" ? "—" : formatEta(task.etaSeconds)}
                </td>

                {/* Status Badge */}
                <td className="py-2.5 px-2 text-center whitespace-nowrap">
                  {renderStatusBadge(task)}
                </td>

                {/* Row Quick Actions */}
                <td
                  className="py-2.5 px-2.5 text-right whitespace-nowrap"
                  onClick={(e) => e.stopPropagation()}
                >
                  <div className="inline-flex items-center gap-1 opacity-85 group-hover:opacity-100 transition-opacity">
                    {task.status !== "completed" ? (
                      <button
                        type="button"
                        disabled={isBusyPostProcess}
                        onClick={(e) => void handleTogglePauseResume(e, task)}
                        title={
                          isBusyPostProcess
                            ? task.status === "merging_media"
                              ? t.table.statusMerging
                              : t.table.statusVerifying
                            : isRunning
                              ? t.table.actionPause
                              : t.table.actionResume
                        }
                        className="p-1 rounded-lg glass-card-interactive text-fg-secondary hover:text-fg cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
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
                        onClick={() => void handleSafeOpenFile(task.id)}
                        title={t.table.actionOpenFile}
                        className="p-1 rounded-lg glass-card-interactive hover:bg-emerald/15 hover:border-emerald/40 text-emerald cursor-pointer"
                      >
                        <Play className="w-3.5 h-3.5" />
                      </button>
                    )}

                    <button
                      type="button"
                      onClick={() => void handleSafeOpenFolder(task.id)}
                      title={t.table.actionOpenFolder}
                      className="p-1 rounded-lg glass-card-interactive text-fg-secondary hover:text-fg cursor-pointer"
                    >
                      <FolderOpen className="w-3.5 h-3.5" />
                    </button>

                    <button
                      type="button"
                      onClick={() => void handleSafeOpenTransfer(task.id)}
                      title={t.table.actionTransferPopup}
                      className="p-1 rounded-lg glass-card-interactive hover:bg-indigo-500/15 hover:border-indigo-400/40 text-fg-secondary hover:text-aurora-cyan cursor-pointer"
                    >
                      <ExternalLink className="w-3.5 h-3.5" />
                    </button>

                    {task.status !== "completed" && (
                      <button
                        type="button"
                        onClick={() => openAddModal({ refreshTask: task })}
                        title={t.table.actionRefreshUrl}
                        className="p-1 rounded-lg glass-card-interactive hover:bg-amber/15 hover:border-amber/40 text-fg-secondary hover:text-amber cursor-pointer"
                      >
                        <RefreshCw className="w-3.5 h-3.5" />
                      </button>
                    )}

                    <button
                      type="button"
                      onClick={() => openDeleteModal([task.id])}
                      title={t.table.actionDelete}
                      className="p-1 rounded-lg glass-card-interactive hover:bg-crimson/15 hover:border-crimson/40 text-fg-secondary hover:text-crimson cursor-pointer"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
};
