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
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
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
  formatSpeed,
} from "../utils/formatters";
import { MiniSegmentBar } from "./SegmentMapBar";

function CategoryIcon({
  category,
  isMediaStream,
}: {
  category: DownloadCategory;
  isMediaStream: boolean;
}) {
  if (isMediaStream || category === "video") {
    return <Film className="w-4 h-4 text-violet shrink-0" />;
  }
  switch (category) {
    case "compressed":
      return <Archive className="w-4 h-4 text-amber shrink-0" />;
    case "programs":
      return <Terminal className="w-4 h-4 text-cobalt shrink-0" />;
    case "music":
      return <Music className="w-4 h-4 text-cyan-500 shrink-0" />;
    case "documents":
      return <FileText className="w-4 h-4 text-fg-secondary shrink-0" />;
    default:
      return <File className="w-4 h-4 text-fg-muted shrink-0" />;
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
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);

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
    if (task.status === "downloading" || task.status === "probing") {
      await tauriClient.pauseDownload(task.id);
    } else if (task.status !== "completed") {
      await tauriClient.resumeDownload(task.id);
    }
    await refreshTasksAndQueues();
  };

  const renderStatusBadge = (task: DownloadTaskSnapshot) => {
    const hasSplit = task.segments.some((s) => s.wasSplit && s.state === "downloading");

    switch (task.status) {
      case "probing":
        return (
          <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-cobalt/15 text-cobalt border border-cobalt/30">
            <span className="w-1.5 h-1.5 rounded-full bg-cobalt animate-ping" />
            {t.table.statusProbing}
          </span>
        );
      case "queued":
        return (
          <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono font-medium bg-amber/15 text-amber border border-amber/30">
            {t.table.statusQueued}
          </span>
        );
      case "downloading":
        if (hasSplit) {
          return (
            <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-amber/15 text-amber border border-amber/30">
              <span className="w-1.5 h-1.5 rounded-full bg-amber animate-pulse" />
              {t.table.statusSplitting}
            </span>
          );
        }
        return (
          <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-emerald/15 text-emerald border border-emerald/30">
            <span className="w-1.5 h-1.5 rounded-full bg-emerald animate-ping" />
            {t.table.statusDownloadingTurbo}
          </span>
        );
      case "merging_media":
        return (
          <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-violet/15 text-violet border border-violet/30">
            <span className="w-1.5 h-1.5 rounded-full bg-violet animate-ping" />
            {t.table.statusMerging}
          </span>
        );
      case "verifying_checksum":
        return (
          <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-cobalt/15 text-cobalt border border-cobalt/30">
            {t.table.statusVerifying}
          </span>
        );
      case "paused":
        return (
          <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono font-medium bg-amber/10 text-amber border border-amber/25">
            {t.table.statusPaused}
          </span>
        );
      case "failed":
        return (
          <span
            title={task.errorMessage ?? ""}
            className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-crimson/15 text-crimson border border-crimson/30"
          >
            <AlertTriangle className="w-3 h-3" />
            {t.table.statusFailed}
          </span>
        );
      case "completed":
        if (task.checksumVerified === true) {
          return (
            <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-emerald/15 text-emerald border border-emerald/30">
              <ShieldCheck className="w-3 h-3" />
              {t.table.statusVerified}
            </span>
          );
        }
        if (task.checksumVerified === false) {
          return (
            <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-crimson/15 text-crimson border border-crimson/30">
              <ShieldAlert className="w-3 h-3" />
              {t.table.statusMismatch}
            </span>
          );
        }
        return (
          <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono font-medium bg-elevated text-fg-secondary border border-hairline">
            <CheckCircle2 className="w-3 h-3 text-emerald" />
            {t.table.statusCompleted}
          </span>
        );
    }
  };

  if (visibleTasks.length === 0) {
    return (
      <div className="flex-1 flex flex-col items-center justify-center p-8 text-center">
        <div className="w-12 h-12 rounded-xl bg-elevated border border-hairline flex items-center justify-center mb-3">
          <Archive className="w-6 h-6 text-fg-muted" />
        </div>
        <h3 className="text-sm font-semibold text-fg">{t.table.emptyTitle}</h3>
        <p className="text-xs text-fg-muted max-w-md mt-1">{t.table.emptySubtitle}</p>
      </div>
    );
  }

  return (
    <div className="flex-1 min-h-0 overflow-auto">
      <table className="w-full text-left border-collapse">
        <thead className="sticky top-0 z-20 bg-elevated border-b border-hairline">
          <tr className="text-[10.5px] font-mono uppercase tracking-wider text-fg-muted">
            <th className="py-2 px-3 w-8 text-center">
              <input
                type="checkbox"
                checked={allVisibleChecked}
                onChange={handleToggleAllVisible}
                className="rounded accent-cobalt cursor-pointer"
              />
            </th>
            <th className="py-2 px-2.5 min-w-[220px]">{t.table.colFile}</th>
            <th className="py-2 px-2.5 whitespace-nowrap">{t.table.colSize}</th>
            <th className="py-2 px-2.5 min-w-[190px]">{t.table.colProgress}</th>
            <th className="py-2 px-2.5 text-right whitespace-nowrap">
              {t.table.colSpeed}
            </th>
            <th className="py-2 px-2 text-center whitespace-nowrap">
              {t.table.colConnections}
            </th>
            <th className="py-2 px-2.5 text-right whitespace-nowrap">
              {t.table.colEta}
            </th>
            <th className="py-2 px-2.5 text-center whitespace-nowrap">
              {t.table.colStatus}
            </th>
            <th className="py-2 px-3 text-right whitespace-nowrap">
              {t.table.colActions}
            </th>
          </tr>
        </thead>

        <tbody className="divide-y divide-hairline/70 text-xs">
          {visibleTasks.map((task) => {
            const isSelected = task.id === selectedTaskId;
            const isChecked = checkedTaskIds.includes(task.id);
            const pct = computeProgressPercent(task.downloadedBytes, task.totalBytes);
            const domain = extractDomain(task.url);
            const isRunning =
              task.status === "downloading" || task.status === "probing";

            return (
              <tr
                key={task.id}
                onClick={() => selectTask(task.id)}
                onDoubleClick={() => {
                  if (task.status === "completed") {
                    void tauriClient.openTaskFile(task.id);
                  } else {
                    void tauriClient.openTransferWindow(task.id);
                  }
                }}
                className={`transition-colors cursor-pointer group ${
                  isSelected
                    ? "bg-cobalt/12 hover:bg-cobalt/16"
                    : "bg-surface hover:bg-elevated/80"
                }`}
              >
                {/* Checkbox */}
                <td
                  className="py-2.5 px-3 text-center"
                  onClick={(e) => e.stopPropagation()}
                >
                  <input
                    type="checkbox"
                    checked={isChecked}
                    onChange={() => toggleCheckTask(task.id)}
                    className="rounded accent-cobalt cursor-pointer"
                  />
                </td>

                {/* Filename + Domain */}
                <td className="py-2.5 px-2.5 max-w-[300px]">
                  <div className="flex items-center gap-2.5 min-w-0">
                    <CategoryIcon
                      category={task.category}
                      isMediaStream={task.isMediaStream}
                    />
                    <div className="flex flex-col min-w-0">
                      <span
                        className="font-semibold text-fg truncate group-hover:text-cobalt transition-colors"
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
                <td className="py-2.5 px-2.5 font-mono tabular-nums text-fg-secondary whitespace-nowrap">
                  {formatBytes(task.totalBytes)}
                </td>

                {/* Progress + Mini Segment Map */}
                <td className="py-2.5 px-2.5">
                  <div className="flex flex-col gap-1 min-w-[165px] max-w-[260px]">
                    <div className="flex items-center justify-between text-[10px] font-mono tabular-nums">
                      <span
                        className={`font-bold ${
                          task.status === "completed"
                            ? "text-emerald"
                            : task.status === "failed"
                              ? "text-crimson"
                              : "text-fg"
                        }`}
                      >
                        {pct.toFixed(task.status === "downloading" ? 1 : 0)}%
                      </span>
                      <span className="text-fg-muted">
                        {formatBytes(task.downloadedBytes)}
                        {task.totalBytes ? ` / ${formatBytes(task.totalBytes)}` : ""}
                      </span>
                    </div>
                    <MiniSegmentBar task={task} />
                  </div>
                </td>

                {/* Live Speed */}
                <td className="py-2.5 px-2.5 text-right font-mono tabular-nums whitespace-nowrap">
                  {isRunning ? (
                    <span className="font-bold text-emerald">
                      {formatSpeed(task.speedBps)}
                    </span>
                  ) : (
                    <span className="text-fg-muted">—</span>
                  )}
                </td>

                {/* Connections */}
                <td className="py-2.5 px-2 text-center font-mono tabular-nums whitespace-nowrap">
                  {task.status === "completed" ? (
                    <span className="text-[10px] text-fg-muted">—</span>
                  ) : (
                    <span
                      className={`px-1.5 py-0.5 rounded text-[10px] font-semibold ${
                        task.activeConnections > 0
                          ? "bg-cobalt/15 text-cobalt"
                          : "bg-elevated text-fg-muted"
                      }`}
                    >
                      {task.activeConnections}/{task.maxConnections}
                    </span>
                  )}
                </td>

                {/* ETA */}
                <td className="py-2.5 px-2.5 text-right font-mono tabular-nums text-fg-secondary whitespace-nowrap">
                  {task.status === "completed"
                    ? "—"
                    : formatEta(task.etaSeconds)}
                </td>

                {/* Status Badge */}
                <td className="py-2.5 px-2.5 text-center whitespace-nowrap">
                  {renderStatusBadge(task)}
                </td>

                {/* Row Quick Actions */}
                <td
                  className="py-2.5 px-3 text-right whitespace-nowrap"
                  onClick={(e) => e.stopPropagation()}
                >
                  <div className="inline-flex items-center gap-1">
                    {task.status !== "completed" ? (
                      <button
                        type="button"
                        onClick={(e) => void handleTogglePauseResume(e, task)}
                        title={
                          isRunning ? t.table.actionPause : t.table.actionResume
                        }
                        className="p-1 rounded bg-elevated hover:bg-subtle border border-hairline text-fg-secondary hover:text-fg transition-colors cursor-pointer"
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
                        onClick={() => void tauriClient.openTaskFile(task.id)}
                        title={t.table.actionOpenFile}
                        className="p-1 rounded bg-elevated hover:bg-emerald/15 border border-hairline text-emerald transition-colors cursor-pointer"
                      >
                        <Play className="w-3.5 h-3.5" />
                      </button>
                    )}

                    <button
                      type="button"
                      onClick={() => void tauriClient.openTaskFolder(task.id)}
                      title={t.table.actionOpenFolder}
                      className="p-1 rounded bg-elevated hover:bg-subtle border border-hairline text-fg-secondary hover:text-fg transition-colors cursor-pointer"
                    >
                      <FolderOpen className="w-3.5 h-3.5" />
                    </button>

                    <button
                      type="button"
                      onClick={() => void tauriClient.openTransferWindow(task.id)}
                      title={t.table.actionTransferPopup}
                      className="p-1 rounded bg-elevated hover:bg-cobalt/15 border border-hairline text-fg-secondary hover:text-cobalt transition-colors cursor-pointer"
                    >
                      <ExternalLink className="w-3.5 h-3.5" />
                    </button>

                    {task.status !== "completed" && (
                      <button
                        type="button"
                        onClick={() => openAddModal({ refreshTask: task })}
                        title={t.table.actionRefreshUrl}
                        className="p-1 rounded bg-elevated hover:bg-amber/15 border border-hairline text-fg-secondary hover:text-amber transition-colors cursor-pointer"
                      >
                        <RefreshCw className="w-3.5 h-3.5" />
                      </button>
                    )}

                    <button
                      type="button"
                      onClick={() => openDeleteModal([task.id])}
                      title={t.table.actionDelete}
                      className="p-1 rounded bg-elevated hover:bg-crimson/15 border border-hairline text-fg-secondary hover:text-crimson transition-colors cursor-pointer"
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
