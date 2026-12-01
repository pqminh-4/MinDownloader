import React, { useEffect, useState } from "react";
import {
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  CalendarClock,
  Play,
  Plus,
  Power,
  Save,
  Square,
  Trash2,
  X,
} from "lucide-react";
import type { DownloadQueue, PostQueueAction } from "../../types/ipc";
import { useI18n } from "../../hooks/useI18n";
import { isTauriRuntime, tauriClient } from "../../services/tauriClient";
import { useStudioStore } from "../../stores/useStudioStore";
import { bpsToMbpsString, formatBytes, parseMbpsToBps } from "../../utils/formatters";

export const QueueSchedulerModal: React.FC = () => {
  const { t } = useI18n();

  const queueModal = useStudioStore((s) => s.queueModal);
  const closeQueueModal = useStudioStore((s) => s.closeQueueModal);
  const queues = useStudioStore((s) => s.queues);
  const tasks = useStudioStore((s) => s.tasks);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const pushToast = useStudioStore((s) => s.pushToast);

  const [selectedId, setSelectedId] = useState<string>("");
  const [draft, setDraft] = useState<DownloadQueue | null>(null);
  const [speedLimitInput, setSpeedLimitInput] = useState<string>("");

  useEffect(() => {
    if (!queueModal.open) return;
    const targetId = queueModal.initialQueueId || queues[0]?.id || "";
    setSelectedId(targetId);
    const found = queues.find((q) => q.id === targetId) ?? queues[0] ?? null;
    if (found) {
      setDraft({ ...found, activeDays: [...found.activeDays], taskIds: [...found.taskIds] });
      setSpeedLimitInput(bpsToMbpsString(found.speedLimitBps));
    }
  }, [queueModal.open, queueModal.initialQueueId, queues]);

  const handleSelectQueue = (q: DownloadQueue) => {
    setSelectedId(q.id);
    setDraft({ ...q, activeDays: [...q.activeDays], taskIds: [...q.taskIds] });
    setSpeedLimitInput(bpsToMbpsString(q.speedLimitBps));
  };

  const handleCreateQueue = async () => {
    const newQueue: DownloadQueue = {
      id: `queue-${Date.now().toString(36)}`,
      name: `Queue #${queues.length + 1}`,
      maxConcurrent: 3,
      speedLimitBps: null,
      startTime: "00:00",
      stopTime: "06:00",
      activeDays: [0, 1, 2, 3, 4, 5, 6],
      enabledSchedule: true,
      postAction: "notify",
      isRunning: false,
      taskIds: [],
    };
    await tauriClient.saveQueue(newQueue);
    await refreshTasksAndQueues();
    handleSelectQueue(newQueue);
  };

  const handleDeleteQueue = async (queueId: string) => {
    if (queues.length <= 1) return;
    await tauriClient.deleteQueue(queueId);
    await refreshTasksAndQueues();
  };

  const handleToggleDay = (dayIdx: number) => {
    if (!draft) return;
    const exists = draft.activeDays.includes(dayIdx);
    const nextDays = exists
      ? draft.activeDays.filter((d) => d !== dayIdx)
      : [...draft.activeDays, dayIdx].sort((a, b) => a - b);
    setDraft({ ...draft, activeDays: nextDays });
  };

  const moveTask = (idx: number, dir: -1 | 1) => {
    if (!draft) return;
    const nextIdx = idx + dir;
    if (nextIdx < 0 || nextIdx >= draft.taskIds.length) return;
    const arr = [...draft.taskIds];
    const [item] = arr.splice(idx, 1);
    arr.splice(nextIdx, 0, item);
    setDraft({ ...draft, taskIds: arr });
  };

  const handleSave = async () => {
    if (!draft) return;
    const updated: DownloadQueue = {
      ...draft,
      speedLimitBps: parseMbpsToBps(speedLimitInput),
    };
    await tauriClient.saveQueue(updated);
    await refreshTasksAndQueues();
    pushToast("success", t.queueModal.savedToast);
  };

  const handleToggleStartStop = async (q: DownloadQueue) => {
    if (q.isRunning) {
      await tauriClient.stopQueue(q.id);
    } else {
      await tauriClient.startQueue(q.id);
    }
    await refreshTasksAndQueues();
  };

  if (!queueModal.open) return null;

  return (
    <div
      className="fixed inset-0 z-50 bg-black/65 backdrop-blur-xs flex items-center justify-center p-4"
      onClick={closeQueueModal}
    >
      <div
        className="w-full max-w-4xl rounded-xl bg-surface border border-hairline shadow-2xl overflow-hidden flex flex-col max-h-[90vh]"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="px-4 py-3 bg-elevated border-b border-hairline flex items-center justify-between">
          <div className="flex items-center gap-2.5">
            <div className="w-8 h-8 rounded-lg bg-amber/15 text-amber flex items-center justify-center">
              <CalendarClock className="w-4 h-4" />
            </div>
            <div>
              <h2 className="text-sm font-bold text-fg">{t.queueModal.title}</h2>
              <p className="text-[11px] text-fg-muted">{t.queueModal.subtitle}</p>
            </div>
          </div>

          <button
            type="button"
            onClick={closeQueueModal}
            className="p-1 rounded hover:bg-subtle text-fg-muted hover:text-fg cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Split Content */}
        <div className="grid grid-cols-1 md:grid-cols-12 flex-1 min-h-0 overflow-y-auto">
          {/* Left Queue Explorer (4 cols) */}
          <div className="md:col-span-4 border-b md:border-b-0 md:border-r border-hairline p-3 bg-elevated/30 flex flex-col gap-2">
            <button
              type="button"
              onClick={() => void handleCreateQueue()}
              className="w-full py-1.5 px-3 rounded-lg bg-cobalt hover:bg-cobalt-hover text-white text-xs font-semibold flex items-center justify-center gap-1.5 cursor-pointer"
            >
              <Plus className="w-3.5 h-3.5" />
              <span>{t.queueModal.newQueue.replace(/^\+\s*/, "")}</span>
            </button>

            <div className="flex flex-col gap-1.5 mt-1">
              {queues.map((q) => {
                const active = q.id === selectedId;
                return (
                  <div
                    key={q.id}
                    onClick={() => handleSelectQueue(q)}
                    className={`p-2.5 rounded-lg border cursor-pointer transition-colors flex flex-col gap-1.5 ${
                      active
                        ? "bg-cobalt/12 border-cobalt"
                        : "bg-surface hover:bg-elevated border-hairline"
                    }`}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-xs font-bold text-fg truncate">
                        {q.name}
                      </span>
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          void handleToggleStartStop(q);
                        }}
                        className={`px-2 py-0.5 rounded text-[10px] font-mono font-bold flex items-center gap-1 cursor-pointer ${
                          q.isRunning
                            ? "bg-emerald/15 text-emerald"
                            : "bg-elevated text-fg-secondary hover:text-emerald"
                        }`}
                      >
                        {q.isRunning ? (
                          <>
                            <Square className="w-2.5 h-2.5 fill-current" />
                            <span>STOP</span>
                          </>
                        ) : (
                          <>
                            <Play className="w-2.5 h-2.5 fill-current" />
                            <span>START</span>
                          </>
                        )}
                      </button>
                    </div>
                    <div className="flex items-center justify-between text-[10px] font-mono text-fg-muted">
                      <span>max {q.maxConcurrent} files</span>
                      <span>
                        {q.enabledSchedule
                          ? `${q.startTime ?? "00:00"} - ${q.stopTime ?? "06:00"}`
                          : "Manual"}
                      </span>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>

          {/* Right Queue Editor (8 cols) */}
          {draft && (
            <div className="md:col-span-8 p-4 flex flex-col gap-4">
              {/* Name + Concurrency + Speed Limit */}
              <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
                <div className="flex flex-col gap-1">
                  <label className="text-xs text-fg-secondary">
                    {t.queueModal.queueName}
                  </label>
                  <input
                    type="text"
                    value={draft.name}
                    onChange={(e) => setDraft({ ...draft, name: e.target.value })}
                    className="bg-canvas border border-hairline rounded px-2.5 py-1.5 text-xs text-fg focus:outline-none focus:border-cobalt"
                  />
                </div>

                <div className="flex flex-col gap-1">
                  <label className="text-xs text-fg-secondary">
                    {t.queueModal.maxConcurrent}:{" "}
                    <strong className="font-mono text-cobalt">
                      {draft.maxConcurrent}
                    </strong>
                  </label>
                  <input
                    type="range"
                    min={1}
                    max={10}
                    value={draft.maxConcurrent}
                    onChange={(e) =>
                      setDraft({ ...draft, maxConcurrent: Number(e.target.value) })
                    }
                    className="w-full accent-cobalt mt-2 cursor-pointer"
                  />
                </div>

                <div className="flex flex-col gap-1">
                  <label className="text-xs text-fg-secondary">
                    {t.queueModal.queueSpeedLimit}
                  </label>
                  <input
                    type="number"
                    min={0.5}
                    step={0.5}
                    value={speedLimitInput}
                    onChange={(e) => setSpeedLimitInput(e.target.value)}
                    placeholder={t.addModal.speedLimitPlaceholder}
                    className="bg-canvas border border-hairline rounded px-2.5 py-1.5 font-mono text-xs text-fg focus:outline-none focus:border-cobalt"
                  />
                </div>
              </div>

              {/* Time Window Schedule */}
              <div className="p-3 rounded-lg bg-elevated/50 border border-hairline flex flex-col gap-3">
                <label className="flex items-center justify-between cursor-pointer">
                  <span className="text-xs font-bold text-fg">
                    {t.queueModal.scheduleToggle}
                  </span>
                  <input
                    type="checkbox"
                    checked={draft.enabledSchedule}
                    onChange={(e) =>
                      setDraft({ ...draft, enabledSchedule: e.target.checked })
                    }
                    className="w-4 h-4 accent-cobalt rounded cursor-pointer"
                  />
                </label>

                <div
                  className={`flex flex-col gap-3 ${
                    draft.enabledSchedule ? "" : "opacity-50 pointer-events-none"
                  }`}
                >
                  <div className="grid grid-cols-2 gap-3">
                    <div className="flex flex-col gap-1">
                      <label className="text-[11px] text-fg-muted">
                        {t.queueModal.startTime}
                      </label>
                      <input
                        type="time"
                        value={draft.startTime ?? "00:00"}
                        onChange={(e) =>
                          setDraft({ ...draft, startTime: e.target.value })
                        }
                        className="bg-canvas border border-hairline rounded px-2.5 py-1.5 font-mono text-xs text-fg focus:outline-none"
                      />
                    </div>
                    <div className="flex flex-col gap-1">
                      <label className="text-[11px] text-fg-muted">
                        {t.queueModal.stopTime}
                      </label>
                      <input
                        type="time"
                        value={draft.stopTime ?? "06:00"}
                        onChange={(e) =>
                          setDraft({ ...draft, stopTime: e.target.value })
                        }
                        className="bg-canvas border border-hairline rounded px-2.5 py-1.5 font-mono text-xs text-fg focus:outline-none"
                      />
                    </div>
                  </div>

                  {/* Active Days Matrix */}
                  <div className="flex flex-col gap-1.5">
                    <div className="flex items-center justify-between text-[11px]">
                      <span className="text-fg-muted">{t.queueModal.activeDays}</span>
                      <div className="flex items-center gap-2 font-mono">
                        <button
                          type="button"
                          onClick={() =>
                            setDraft({ ...draft, activeDays: [0, 1, 2, 3, 4, 5, 6] })
                          }
                          className="text-cobalt hover:underline cursor-pointer"
                        >
                          {t.queueModal.allDays}
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            setDraft({ ...draft, activeDays: [1, 2, 3, 4, 5] })
                          }
                          className="text-fg-muted hover:text-fg cursor-pointer"
                        >
                          {t.queueModal.weekdays}
                        </button>
                        <button
                          type="button"
                          onClick={() => setDraft({ ...draft, activeDays: [0, 6] })}
                          className="text-fg-muted hover:text-fg cursor-pointer"
                        >
                          {t.queueModal.weekend}
                        </button>
                      </div>
                    </div>

                    <div className="grid grid-cols-7 gap-1.5">
                      {t.queueModal.days.map((dayName, idx) => {
                        const on = draft.activeDays.includes(idx);
                        return (
                          <button
                            key={dayName}
                            type="button"
                            onClick={() => handleToggleDay(idx)}
                            className={`py-1.5 rounded font-mono text-xs font-semibold transition-colors cursor-pointer ${
                              on
                                ? "bg-cobalt text-white"
                                : "bg-canvas border border-hairline text-fg-muted hover:text-fg"
                            }`}
                          >
                            {dayName}
                          </button>
                        );
                      })}
                    </div>
                  </div>
                </div>
              </div>

              {/* Post-Queue Completion Action */}
              <div className="p-3 rounded-lg bg-elevated/50 border border-hairline flex flex-col gap-2">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <label className="text-xs font-bold text-fg flex items-center gap-1.5">
                    <Power className="w-3.5 h-3.5 text-crimson" />
                    {t.queueModal.postActionLabel}
                  </label>
                  <select
                    value={draft.postAction}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        postAction: e.target.value as PostQueueAction,
                      })
                    }
                    className="bg-canvas border border-hairline rounded px-2.5 py-1 text-xs text-fg focus:outline-none cursor-pointer"
                  >
                    <option value="none">{t.queueModal.postNone}</option>
                    <option value="notify">{t.queueModal.postNotify}</option>
                    <option value="open_folder">{t.queueModal.postOpenFolder}</option>
                    <option value="sleep">{t.queueModal.postSleep}</option>
                    <option value="shutdown">{t.queueModal.postShutdown}</option>
                  </select>
                </div>

                {(draft.postAction === "shutdown" || draft.postAction === "sleep") && (
                  <div className="p-2 rounded bg-crimson/10 border border-crimson/30 flex items-center justify-between gap-2 text-[11px] text-crimson">
                    <div className="flex items-center gap-1.5">
                      <AlertTriangle className="w-4 h-4 shrink-0" />
                      <span>{t.queueModal.safetyNote}</span>
                    </div>
                    {!isTauriRuntime() && (
                      <button
                        type="button"
                        onClick={() =>
                          tauriClient.triggerMockPowerCountdown(draft.postAction, 60)
                        }
                        className="px-2 py-0.5 rounded bg-crimson text-white font-mono text-[10px] shrink-0 cursor-pointer"
                      >
                        {t.queueModal.simulateCountdown}
                      </button>
                    )}
                  </div>
                )}
              </div>

              {/* Tasks Priority List in Queue */}
              <div className="flex flex-col gap-1.5">
                <span className="text-xs font-semibold text-fg">
                  {t.queueModal.tasksInQueue} ({draft.taskIds.length})
                </span>
                <div className="rounded-lg bg-canvas border border-hairline max-h-36 overflow-y-auto divide-y divide-hairline/60">
                  {draft.taskIds.length === 0 ? (
                    <div className="py-4 text-center text-xs text-fg-muted">
                      {t.queueModal.noTasksInQueue}
                    </div>
                  ) : (
                    draft.taskIds.map((tid, idx) => {
                      const task = tasks.find((x) => x.id === tid);
                      return (
                        <div
                          key={tid}
                          className="px-2.5 py-1.5 flex items-center justify-between gap-2 text-xs"
                        >
                          <div className="flex items-center gap-2 min-w-0">
                            <span className="font-mono text-[10px] text-fg-muted">
                              #{idx + 1}
                            </span>
                            <span className="font-mono truncate text-fg">
                              {task?.fileName ?? tid}
                            </span>
                          </div>
                          <div className="flex items-center gap-1 shrink-0">
                            {task && (
                              <span className="font-mono text-[10px] text-fg-muted mr-1">
                                {formatBytes(task.totalBytes)}
                              </span>
                            )}
                            <button
                              type="button"
                              onClick={() => moveTask(idx, -1)}
                              className="p-1 rounded hover:bg-elevated text-fg-secondary cursor-pointer"
                            >
                              <ArrowUp className="w-3 h-3" />
                            </button>
                            <button
                              type="button"
                              onClick={() => moveTask(idx, 1)}
                              className="p-1 rounded hover:bg-elevated text-fg-secondary cursor-pointer"
                            >
                              <ArrowDown className="w-3 h-3" />
                            </button>
                          </div>
                        </div>
                      );
                    })
                  )}
                </div>
              </div>

              {/* Footer */}
              <div className="pt-2 border-t border-hairline flex items-center justify-between">
                {queues.length > 1 && draft.id !== "main-queue" ? (
                  <button
                    type="button"
                    onClick={() => void handleDeleteQueue(draft.id)}
                    className="px-3 py-1.5 rounded-lg bg-crimson/10 hover:bg-crimson/20 text-crimson text-xs font-medium flex items-center gap-1 cursor-pointer"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                    <span>{t.queueModal.deleteQueue}</span>
                  </button>
                ) : (
                  <div />
                )}

                <button
                  type="button"
                  onClick={() => void handleSave()}
                  className="px-4 py-1.5 rounded-lg bg-cobalt hover:bg-cobalt-hover text-white text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
                >
                  <Save className="w-3.5 h-3.5" />
                  <span>{t.queueModal.saveChanges}</span>
                </button>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
