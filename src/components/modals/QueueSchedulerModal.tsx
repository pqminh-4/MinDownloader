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
import {
  bpsToMbpsString,
  formatBytes,
  formatIpcError,
  parseMbpsToBps,
} from "../../utils/formatters";
import { GlassModal } from "../ui/GlassModal";
import { GlassSwitch } from "../ui/GlassSwitch";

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

  // Initialize selection ONLY when the modal opens or initialQueueId changes —
  // never overwrite dirty edits on live queue telemetry updates.
  useEffect(() => {
    if (!queueModal.open) return;
    const currentQueues = useStudioStore.getState().queues;
    const targetId = queueModal.initialQueueId || currentQueues[0]?.id || "";
    setSelectedId(targetId);
    const found =
      currentQueues.find((q) => q.id === targetId) ?? currentQueues[0] ?? null;
    if (found) {
      setDraft({
        ...found,
        activeDays: [...found.activeDays],
        taskIds: [...found.taskIds],
      });
      setSpeedLimitInput(bpsToMbpsString(found.speedLimitBps));
    } else {
      setDraft(null);
      setSpeedLimitInput("");
    }
  }, [queueModal.open, queueModal.initialQueueId]);

  // Keep live isRunning & taskIds in sync if selected queue changes externally,
  // or fall back cleanly if the selected queue was deleted.
  useEffect(() => {
    if (!queueModal.open || !selectedId) return;
    const live = queues.find((q) => q.id === selectedId);
    if (!live) {
      const fallback = queues[0] ?? null;
      setSelectedId(fallback?.id ?? "");
      setDraft(
        fallback
          ? {
              ...fallback,
              activeDays: [...fallback.activeDays],
              taskIds: [...fallback.taskIds],
            }
          : null
      );
      setSpeedLimitInput(fallback ? bpsToMbpsString(fallback.speedLimitBps) : "");
      return;
    }
    setDraft((prev) =>
      prev && prev.id === live.id
        ? {
            ...prev,
            isRunning: live.isRunning,
          }
        : prev
    );
  }, [queueModal.open, queues, selectedId]);

  const handleSelectQueue = (q: DownloadQueue) => {
    setSelectedId(q.id);
    setDraft({
      ...q,
      activeDays: [...q.activeDays],
      taskIds: [...q.taskIds],
    });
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
    try {
      await tauriClient.saveQueue(newQueue);
      await refreshTasksAndQueues();
      handleSelectQueue(newQueue);
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to create queue"));
    }
  };

  const handleDeleteQueue = async (queueId: string) => {
    if (queues.length <= 1) return;
    try {
      await tauriClient.deleteQueue(queueId);
      await refreshTasksAndQueues();
      const remaining = useStudioStore.getState().queues;
      if (remaining[0]) {
        handleSelectQueue(remaining[0]);
      }
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to delete queue"));
    }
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
    const trimmedName = draft.name.trim();
    if (!trimmedName) {
      pushToast("error", "Queue name cannot be empty");
      return;
    }
    if (draft.enabledSchedule && draft.activeDays.length === 0) {
      pushToast("error", "Select at least one active day for a scheduled queue");
      return;
    }
    const updated: DownloadQueue = {
      ...draft,
      name: trimmedName,
      speedLimitBps: parseMbpsToBps(speedLimitInput),
    };
    try {
      await tauriClient.saveQueue(updated);
      await refreshTasksAndQueues();
      setDraft(updated);
      pushToast("success", t.queueModal.savedToast);
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to save queue"));
    }
  };

  const handleToggleStartStop = async (q: DownloadQueue) => {
    try {
      if (q.isRunning) {
        await tauriClient.stopQueue(q.id);
      } else {
        await tauriClient.startQueue(q.id);
      }
      await refreshTasksAndQueues();
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to toggle queue state"));
    }
  };

  return (
    <GlassModal
      open={queueModal.open}
      onClose={closeQueueModal}
      maxWidthClass="max-w-4xl"
      accent="amber"
    >
      {/* Header */}
      <div className="px-5 py-3.5 bg-elevated/45 border-b border-hairline flex items-center justify-between">
        <div className="flex items-center gap-2.5">
          <div className="w-8 h-8 rounded-lg bg-amber/15 border border-amber/35 text-amber flex items-center justify-center">
            <CalendarClock className="w-4 h-4" />
          </div>
          <div>
            <h2 className="text-sm font-bold tracking-tight text-fg">
              {t.queueModal.title}
            </h2>
            <p className="text-[11px] text-fg-muted">{t.queueModal.subtitle}</p>
          </div>
        </div>

        <button
          type="button"
          onClick={closeQueueModal}
          className="p-1.5 rounded-lg hover:bg-subtle/70 text-fg-muted hover:text-fg transition-colors cursor-pointer"
        >
          <X className="w-4 h-4" />
        </button>
      </div>

      {/* Split Content */}
      <div className="grid grid-cols-1 md:grid-cols-12 flex-1 min-h-0 overflow-y-auto">
        {/* Left Queue Explorer (4 cols) */}
        <div className="md:col-span-4 border-b md:border-b-0 md:border-r border-hairline p-3.5 bg-elevated/25 flex flex-col gap-2.5">
          <button
            type="button"
            onClick={() => void handleCreateQueue()}
            className="w-full py-2 px-3 rounded-xl aurora-cta text-xs font-semibold flex items-center justify-center gap-1.5 cursor-pointer"
          >
            <Plus className="w-3.5 h-3.5" />
            <span>{t.queueModal.newQueue.replace(/^\+\s*/, "")}</span>
          </button>

          <div className="flex flex-col gap-1.5 mt-0.5">
            {queues.map((q) => {
              const active = q.id === selectedId;
              return (
                <div
                  key={q.id}
                  role="button"
                  tabIndex={0}
                  onClick={() => handleSelectQueue(q)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      handleSelectQueue(q);
                    }
                  }}
                  className={`p-3 rounded-xl border cursor-pointer flex flex-col gap-1.5 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-cobalt/60 ${
                    active
                      ? "bg-[var(--accent-soft)] border-[var(--accent-border)]"
                      : "glass-card-interactive"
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
                      className={`px-2 py-0.5 rounded-md border text-[10px] font-mono font-bold flex items-center gap-1 cursor-pointer ${
                        q.isRunning
                          ? "bg-emerald/15 border-emerald/35 text-emerald"
                          : "bg-elevated/80 border-hairline text-fg-secondary hover:text-emerald"
                      }`}
                    >
                      {q.isRunning ? (
                        <>
                          <Square className="w-2.5 h-2.5 fill-current" />
                          <span>{t.queueModal.stopNowBtn}</span>
                        </>
                      ) : (
                        <>
                          <Play className="w-2.5 h-2.5 fill-current" />
                          <span>{t.queueModal.startNowBtn}</span>
                        </>
                      )}
                    </button>
                  </div>
                  <div className="flex items-center justify-between text-[10px] font-mono text-fg-muted">
                    <span>
                      {t.toolbar.maxThreadsShort} {q.maxConcurrent} {t.sidebar.tasksCount}
                    </span>
                    <span>
                      {q.enabledSchedule
                        ? `${q.startTime ?? "00:00"} - ${q.stopTime ?? "06:00"}`
                        : t.queueModal.manualMode}
                    </span>
                  </div>
                </div>
              );
            })}
          </div>
        </div>

        {/* Right Queue Editor (8 cols) */}
        {draft && (
          <div className="md:col-span-8 p-5 flex flex-col gap-4">
            {/* Name + Concurrency + Speed Limit */}
            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
              <div className="flex flex-col gap-1.5">
                <label className="text-xs text-fg-secondary">
                  {t.queueModal.queueName}
                </label>
                <input
                  type="text"
                  value={draft.name}
                  onChange={(e) => setDraft({ ...draft, name: e.target.value })}
                  className="glass-input rounded-lg px-2.5 py-1.5 text-xs text-fg focus:outline-none"
                />
              </div>

              <div className="flex flex-col gap-1.5">
                <label className="text-xs text-fg-secondary">
                  {t.queueModal.maxConcurrent}:{" "}
                  <strong className="font-mono text-aurora-cyan">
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
                  className="w-full glass-range mt-2 cursor-pointer"
                />
              </div>

              <div className="flex flex-col gap-1.5">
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
                  className="glass-input rounded-lg px-2.5 py-1.5 font-mono text-xs text-fg focus:outline-none"
                />
              </div>
            </div>

            {/* Time Window Schedule */}
            <div className="p-3.5 rounded-xl glass-card flex flex-col gap-3">
              <div className="flex items-center justify-between gap-2">
                <span className="text-xs font-bold text-fg">
                  {t.queueModal.scheduleToggle}
                </span>
                <GlassSwitch
                  size="sm"
                  tone="cobalt"
                  checked={draft.enabledSchedule}
                  onChange={(val) =>
                    setDraft({ ...draft, enabledSchedule: val })
                  }
                />
              </div>

              <div
                className={`flex flex-col gap-3 transition-opacity ${
                  draft.enabledSchedule ? "" : "opacity-45 pointer-events-none"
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
                      className="glass-input rounded-lg px-2.5 py-1.5 font-mono text-xs text-fg focus:outline-none"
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
                      className="glass-input rounded-lg px-2.5 py-1.5 font-mono text-xs text-fg focus:outline-none"
                    />
                  </div>
                </div>

                {/* Active Days Matrix */}
                <div className="flex flex-col gap-1.5">
                  <div className="flex items-center justify-between text-[11px]">
                    <span className="text-fg-muted">
                      {t.queueModal.activeDays}
                    </span>
                    <div className="flex items-center gap-2 font-mono">
                      <button
                        type="button"
                        onClick={() =>
                          setDraft({ ...draft, activeDays: [0, 1, 2, 3, 4, 5, 6] })
                        }
                        className="text-aurora-cyan hover:underline cursor-pointer"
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
                          className={`py-1.5 rounded-lg font-mono text-xs font-semibold transition-all cursor-pointer ${
                            on
                              ? "aurora-cta"
                              : "glass-card-interactive text-fg-muted hover:text-fg"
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
            <div className="p-3.5 rounded-xl glass-card flex flex-col gap-2.5">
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
                  className="glass-input rounded-lg px-2.5 py-1.5 text-xs text-fg focus:outline-none cursor-pointer"
                >
                  <option value="none">{t.queueModal.postNone}</option>
                  <option value="notify">{t.queueModal.postNotify}</option>
                  <option value="open_folder">{t.queueModal.postOpenFolder}</option>
                  <option value="sleep">{t.queueModal.postSleep}</option>
                  <option value="shutdown">{t.queueModal.postShutdown}</option>
                </select>
              </div>

              {(draft.postAction === "shutdown" || draft.postAction === "sleep") && (
                <div className="p-2.5 rounded-xl bg-crimson/12 border border-crimson/35 flex items-center justify-between gap-2 text-[11px] text-crimson">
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
                      className="px-2.5 py-1 rounded-lg bg-[var(--btn-crimson-bg)] text-white font-mono text-[10px] shrink-0 cursor-pointer"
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
              <div className="rounded-xl bg-[var(--bg-input)] border border-hairline max-h-36 overflow-y-auto divide-y divide-hairline/55">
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
                        className="px-3 py-2 flex items-center justify-between gap-2 text-xs"
                      >
                        <div className="flex items-center gap-2 min-w-0">
                          <span className="font-mono text-[10px] text-aurora-cyan">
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
                            className="p-1 rounded-md hover:bg-elevated text-fg-secondary cursor-pointer"
                          >
                            <ArrowUp className="w-3 h-3" />
                          </button>
                          <button
                            type="button"
                            onClick={() => moveTask(idx, 1)}
                            className="p-1 rounded-md hover:bg-elevated text-fg-secondary cursor-pointer"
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
            <div className="pt-3 border-t border-hairline flex items-center justify-between">
              {queues.length > 1 && draft.id !== "main-queue" ? (
                <button
                  type="button"
                  onClick={() => void handleDeleteQueue(draft.id)}
                  className="px-3 py-1.5 rounded-lg bg-crimson/12 hover:bg-crimson/22 border border-crimson/35 text-crimson text-xs font-medium flex items-center gap-1 cursor-pointer transition-colors"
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
                className="px-4 py-1.5 rounded-lg aurora-cta text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
              >
                <Save className="w-3.5 h-3.5" />
                <span>{t.queueModal.saveChanges}</span>
              </button>
            </div>
          </div>
        )}
      </div>
    </GlassModal>
  );
};
