import { create } from "zustand";
import type {
  AppSettings,
  ConnectionLogEntry,
  DownloadCategory,
  DownloadQueue,
  DownloadTaskSnapshot,
  ExtensionInterceptPayload,
  ExtensionPairRequestPayload,
  RpcBridgeStatus,
  TelemetryFrame,
  UpdateInfo,
  UpdateProgressEvent,
} from "../types/ipc";
import { createDefaultSettings } from "../services/mockData";
import {
  isTauriRuntime,
  tauriClient,
  type NormalizedPowerCountdown,
} from "../services/tauriClient";
import { formatIpcError } from "../utils/formatters";
import { reconcileTasksWithSharing } from "../utils/telemetryDiff";
import {
  getSystemPrefersDark,
  resolveEffectiveTheme,
  type ResolvedTheme,
} from "../utils/theme";

export type CategoryFilter = "all" | "active" | "completed" | DownloadCategory;
export type InspectorTab = "segments" | "logs" | "checksum";
export type SettingsTab =
  | "engine"
  | "network"
  | "categories"
  | "extension"
  | "system";

export interface ToastMessage {
  id: string;
  tone: "info" | "success" | "warn" | "error";
  message: string;
}

const HISTORY_SAMPLES = 60;

function indexTasks(tasks: DownloadTaskSnapshot[]): {
  tasksById: Record<string, DownloadTaskSnapshot>;
  taskIds: string[];
} {
  const tasksById: Record<string, DownloadTaskSnapshot> = {};
  const taskIds: string[] = new Array(tasks.length);
  for (let i = 0; i < tasks.length; i++) {
    tasksById[tasks[i].id] = tasks[i];
    taskIds[i] = tasks[i].id;
  }
  return { tasksById, taskIds };
}

interface StudioState {
  initialized: boolean;
  tasks: DownloadTaskSnapshot[];
  tasksById: Record<string, DownloadTaskSnapshot>;
  taskIds: string[];
  selectedTaskId: string | null;
  checkedTaskIds: string[];
  activeCategory: CategoryFilter;
  activeQueueFilter: string | null;
  searchQuery: string;

  totalDownloadSpeedBps: number;
  activeTaskCount: number;
  activeConnectionsCount: number;
  peakSpeedBps: number;
  speedHistory: number[];
  taskSpeedHistory: Record<string, number[]>;
  lastSampleShiftMs: number;

  taskLogs: Record<string, ConnectionLogEntry[]>;
  queues: DownloadQueue[];
  settings: AppSettings;
  resolvedTheme: ResolvedTheme;
  rpcStatus: RpcBridgeStatus | null;

  inspectorOpen: boolean;
  inspectorTab: InspectorTab;

  addModal: {
    open: boolean;
    initialUrl: string;
    interceptPayload: ExtensionInterceptPayload | null;
    refreshTask: DownloadTaskSnapshot | null;
  };
  mediaModal: {
    open: boolean;
    initialUrl: string;
    interceptPayload: ExtensionInterceptPayload | null;
  };
  batchModal: {
    open: boolean;
    initialPattern: string;
  };
  queueModal: {
    open: boolean;
    initialQueueId: string | null;
  };
  settingsModal: {
    open: boolean;
    initialTab: SettingsTab;
  };
  deleteModal: {
    open: boolean;
    taskIds: string[];
  };
  propertiesModal: {
    open: boolean;
    taskId: string | null;
  };
  commandPaletteOpen: boolean;

  clipboardUrlBanner: string | null;
  extensionPairRequest: ExtensionPairRequestPayload | null;
  powerCountdown: NormalizedPowerCountdown | null;
  toasts: ToastMessage[];

  updateInfo: UpdateInfo | null;
  updateProgress: UpdateProgressEvent | null;
  updateBannerDismissed: boolean;
  updateModalOpen: boolean;
  checkingUpdate: boolean;

  bootstrap: () => Promise<void>;
  bootstrapLite: (includeQueues?: boolean) => Promise<void>;
  applyTelemetryFrame: (
    frame: TelemetryFrame,
    opts?: { trackedTaskId?: string | null; lite?: boolean }
  ) => void;
  applySettingsUpdate: (settings: AppSettings) => void;
  refreshRpcStatus: () => Promise<void>;
  refreshTasksAndQueues: () => Promise<void>;
  loadTaskLogs: (taskId: string) => Promise<void>;

  selectTask: (taskId: string | null, openInspector?: boolean) => void;
  closeInspector: () => void;
  toggleCheckTask: (taskId: string) => void;
  setCheckedTasks: (taskIds: string[]) => void;
  setActiveCategory: (cat: CategoryFilter) => void;
  setActiveQueueFilter: (queueId: string | null) => void;
  setSearchQuery: (q: string) => void;
  setInspectorOpen: (open: boolean) => void;
  setInspectorTab: (tab: InspectorTab) => void;

  setLanguage: (lang: "vi" | "en") => Promise<void>;
  setTheme: (theme: "dark" | "light" | "system") => Promise<void>;
  setResolvedTheme: (resolved: ResolvedTheme) => void;
  saveSettings: (next: AppSettings) => Promise<void>;
  toggleGlobalSpeedLimiter: () => Promise<void>;
  updateGlobalSpeedLimitBps: (bps: number | null) => Promise<void>;
  toggleMiniWidget: (visible?: boolean | null) => Promise<void>;

  openAddModal: (opts?: {
    url?: string;
    interceptPayload?: ExtensionInterceptPayload | null;
    refreshTask?: DownloadTaskSnapshot | null;
  }) => void;
  closeAddModal: () => void;
  openMediaModal: (
    urlOrOpts?:
      | string
      | { url?: string; interceptPayload?: ExtensionInterceptPayload | null }
  ) => void;
  closeMediaModal: () => void;
  openBatchModal: (pattern?: string) => void;
  closeBatchModal: () => void;
  openQueueModal: (queueId?: string | null) => void;
  closeQueueModal: () => void;
  openSettingsModal: (tab?: SettingsTab) => void;
  closeSettingsModal: () => void;
  openDeleteModal: (taskIds: string[]) => void;
  closeDeleteModal: () => void;
  openPropertiesModal: (taskId: string) => void;
  closePropertiesModal: () => void;
  openCommandPalette: () => void;
  closeCommandPalette: () => void;
  toggleCommandPalette: () => void;

  setClipboardUrlBanner: (url: string | null) => void;
  setExtensionPairRequest: (req: ExtensionPairRequestPayload | null) => void;
  setPowerCountdown: (state: NormalizedPowerCountdown | null) => void;
  tickPowerCountdown: () => void;

  applyUpdateAvailable: (info: UpdateInfo) => void;
  applyUpdateProgress: (ev: UpdateProgressEvent) => void;
  dismissUpdateBanner: () => void;
  openUpdateModal: () => void;
  closeUpdateModal: () => void;
  checkForUpdates: (
    manual?: boolean,
    openModalOnAvailable?: boolean
  ) => Promise<UpdateInfo | null>;
  installAvailableUpdate: () => Promise<void>;
  skipAvailableUpdate: (version: string) => Promise<void>;

  pushToast: (tone: ToastMessage["tone"], message: string) => void;
  dismissToast: (id: string) => void;
}

const previewSeedHistory = Array.from({ length: HISTORY_SAMPLES }, (_, idx) => {
  if (idx < 35) return 0;
  const progress = (idx - 35) / 25;
  return Math.round((78 + progress * 68 + Math.sin(idx) * 9) * 1024 * 1024);
});

const runningInTauri = isTauriRuntime();

const closedModalsState = {
  addModal: {
    open: false,
    initialUrl: "",
    interceptPayload: null as ExtensionInterceptPayload | null,
    refreshTask: null as DownloadTaskSnapshot | null,
  },
  mediaModal: {
    open: false,
    initialUrl: "",
    interceptPayload: null as ExtensionInterceptPayload | null,
  },
  queueModal: {
    open: false,
    initialQueueId: null as string | null,
  },
  deleteModal: {
    open: false,
    taskIds: [] as string[],
  },
  propertiesModal: {
    open: false,
    taskId: null as string | null,
  },
  commandPaletteOpen: false,
  updateModalOpen: false,
};

export const useStudioStore = create<StudioState>((set, get) => ({
  initialized: false,
  tasks: [],
  tasksById: {},
  taskIds: [],
  selectedTaskId: null,
  checkedTaskIds: [],
  activeCategory: "all",
  activeQueueFilter: null,
  searchQuery: "",

  totalDownloadSpeedBps: 0,
  activeTaskCount: 0,
  activeConnectionsCount: 0,
  peakSpeedBps: runningInTauri ? 0 : 185 * 1024 * 1024,
  speedHistory: runningInTauri
    ? Array.from({ length: HISTORY_SAMPLES }, () => 0)
    : previewSeedHistory,
  taskSpeedHistory: {},
  lastSampleShiftMs: 0,

  taskLogs: {},
  queues: [],
  settings: createDefaultSettings(),
  resolvedTheme: resolveEffectiveTheme(
    createDefaultSettings().theme,
    getSystemPrefersDark()
  ),
  rpcStatus: null,

  // Collapsed by default so downloads occupy full window width; opens on row click
  inspectorOpen: false,
  inspectorTab: "segments",

  addModal: {
    open: false,
    initialUrl: "",
    interceptPayload: null,
    refreshTask: null,
  },
  mediaModal: {
    open: false,
    initialUrl: "",
    interceptPayload: null,
  },
  batchModal: {
    open: false,
    initialPattern: "https://cdn.archive.org/dataset/part_[01-20].zip",
  },
  queueModal: {
    open: false,
    initialQueueId: null,
  },
  settingsModal: {
    open: false,
    initialTab: "engine",
  },
  deleteModal: {
    open: false,
    taskIds: [],
  },
  propertiesModal: {
    open: false,
    taskId: null,
  },
  commandPaletteOpen: false,

  clipboardUrlBanner: null,
  extensionPairRequest: null,
  powerCountdown: null,
  toasts: [],

  updateInfo: null,
  updateProgress: null,
  updateBannerDismissed: false,
  updateModalOpen: false,
  checkingUpdate: false,

  bootstrap: async () => {
    const [settingsRes, tasksRes, queuesRes, rpcRes] = await Promise.allSettled([
      tauriClient.getSettings(),
      tauriClient.listDownloads(),
      tauriClient.listQueues(),
      tauriClient.getRpcBridgeStatus(),
    ]);

    set((state) => {
      const settings =
        settingsRes.status === "fulfilled" ? settingsRes.value : state.settings;
      const tasks =
        tasksRes.status === "fulfilled" ? tasksRes.value : state.tasks;
      const queues =
        queuesRes.status === "fulfilled" ? queuesRes.value : state.queues;
      const rpcStatus =
        rpcRes.status === "fulfilled" ? rpcRes.value : state.rpcStatus;

      const { tasksById, taskIds } = indexTasks(tasks);
      const totalDownloadSpeedBps = tasks.reduce((sum, t) => sum + t.speedBps, 0);
      const activeConnectionsCount = tasks.reduce(
        (sum, t) => sum + t.activeConnections,
        0
      );
      const activeTaskCount = tasks.filter(
        (t) =>
          t.status === "downloading" ||
          t.status === "probing" ||
          t.status === "merging_media" ||
          t.status === "verifying_checksum"
      ).length;
      const selectedExists =
        state.selectedTaskId !== null && Boolean(tasksById[state.selectedTaskId]);

      return {
        initialized: true,
        settings,
        resolvedTheme: resolveEffectiveTheme(
          settings.theme,
          getSystemPrefersDark()
        ),
        tasks,
        tasksById,
        taskIds,
        queues,
        rpcStatus,
        selectedTaskId: selectedExists ? state.selectedTaskId : null,
        totalDownloadSpeedBps,
        activeTaskCount,
        activeConnectionsCount,
        peakSpeedBps: Math.max(state.peakSpeedBps, totalDownloadSpeedBps),
      };
    });

    const selected = get().selectedTaskId;
    if (selected) {
      void get().loadTaskLogs(selected);
    }
  },

  // Lightweight bootstrap for secondary windows (CaptureDialogWindow / MiniDropzoneWindow)
  // that do not need the full download history, RPC status, or task logs in RAM.
  bootstrapLite: async (includeQueues = false) => {
    const [settingsRes, queuesRes] = await Promise.allSettled([
      tauriClient.getSettings(),
      includeQueues ? tauriClient.listQueues() : Promise.resolve(null),
    ]);

    set((state) => {
      const settings =
        settingsRes.status === "fulfilled" ? settingsRes.value : state.settings;
      const queues =
        queuesRes.status === "fulfilled" && queuesRes.value !== null
          ? queuesRes.value
          : state.queues;

      return {
        initialized: true,
        settings,
        queues,
        resolvedTheme: resolveEffectiveTheme(
          settings.theme,
          getSystemPrefersDark()
        ),
      };
    });
  },

  refreshRpcStatus: async () => {
    try {
      const rpcStatus = await tauriClient.getRpcBridgeStatus();
      set({ rpcStatus });
    } catch {
      // ignore
    }
  },

  applySettingsUpdate: (settings: AppSettings) => {
    set({
      settings,
      resolvedTheme: resolveEffectiveTheme(
        settings.theme,
        getSystemPrefersDark()
      ),
    });
  },

  applyTelemetryFrame: (frame: TelemetryFrame, opts) => {
    const trackedTaskId = opts?.trackedTaskId ?? null;
    const lite = Boolean(opts?.lite);

    set((state) => {
      const reconciled = reconcileTasksWithSharing(
        state.tasks,
        state.tasksById,
        state.taskIds,
        frame.tasks
      );

      const now = frame.timestampMs || Date.now();
      const shouldShift = now - state.lastSampleShiftMs >= 900;

      let activeConnectionsCount = 0;
      for (let i = 0; i < reconciled.tasks.length; i++) {
        activeConnectionsCount += reconciled.tasks[i].activeConnections;
      }

      // Check whether any new log entries arrived (skipped in lite windows like MiniDropzone)
      const recentEntries =
        !lite && frame.recentLogs ? Object.entries(frame.recentLogs) : [];
      let logsChanged = false;
      if (!lite) {
        for (const taskId of Object.keys(state.taskLogs)) {
          if (!reconciled.tasksById[taskId]) {
            logsChanged = true;
            break;
          }
        }
        if (!logsChanged && recentEntries.length > 0) {
          for (const [taskId, entries] of recentEntries) {
            if (!reconciled.tasksById[taskId] || !entries || entries.length === 0) {
              continue;
            }
            const existing = state.taskLogs[taskId];
            if (!existing || existing.length === 0) {
              logsChanged = true;
              break;
            }
            const existingKeys = new Set(
              existing.map((e) => `${e.timestampMs}:${e.segmentIndex}:${e.message}`)
            );
            if (
              entries.some(
                (e) =>
                  !existingKeys.has(`${e.timestampMs}:${e.segmentIndex}:${e.message}`)
              )
            ) {
              logsChanged = true;
              break;
            }
          }
        }
      }

      const lastSpeedSample =
        state.speedHistory[state.speedHistory.length - 1] ?? 0;
      const historyAllZero =
        frame.totalDownloadSpeedBps === 0 &&
        lastSpeedSample === 0 &&
        state.speedHistory.every((v) => v === 0);

      // IDLE BAILOUT: zero React renders when nothing changed and system is completely idle!
      if (
        !reconciled.anyTaskChanged &&
        !reconciled.orderChanged &&
        !logsChanged &&
        frame.activeTaskCount === 0 &&
        state.activeTaskCount === 0 &&
        frame.totalDownloadSpeedBps === state.totalDownloadSpeedBps &&
        activeConnectionsCount === state.activeConnectionsCount &&
        historyAllZero
      ) {
        return state;
      }

      const speedChanged =
        shouldShift || frame.totalDownloadSpeedBps !== lastSpeedSample;
      const nextSpeedHistory = speedChanged
        ? shouldShift
          ? [...state.speedHistory.slice(1), frame.totalDownloadSpeedBps]
          : [...state.speedHistory.slice(0, -1), frame.totalDownloadSpeedBps]
        : state.speedHistory;

      // Update per-task speed history (window-scoped for PopupTransferWindow, active/selected for Main; skipped in lite)
      let nextTaskSpeedHistory = state.taskSpeedHistory;
      let taskHistoryMutated = false;

      if (!lite) {
        const ensureTaskHistoryClone = () => {
          if (!taskHistoryMutated) {
            nextTaskSpeedHistory = { ...state.taskSpeedHistory };
            taskHistoryMutated = true;
          }
        };

        // Prune deleted task histories
        for (const existingId of Object.keys(state.taskSpeedHistory)) {
          if (!reconciled.tasksById[existingId]) {
            ensureTaskHistoryClone();
            delete nextTaskSpeedHistory[existingId];
          }
        }

        for (let i = 0; i < reconciled.tasks.length; i++) {
          const task = reconciled.tasks[i];
          if (trackedTaskId && task.id !== trackedTaskId) continue;
          const isTrackedOrActive =
            task.id === trackedTaskId ||
            task.id === state.selectedTaskId ||
            task.speedBps > 0 ||
            task.status === "downloading";

          if (!isTrackedOrActive) continue;

          const prevArr = state.taskSpeedHistory[task.id];
          if (!prevArr) {
            ensureTaskHistoryClone();
            nextTaskSpeedHistory[task.id] = [
              ...Array.from({ length: HISTORY_SAMPLES - 1 }, () => 0),
              task.speedBps,
            ];
          } else if (
            shouldShift ||
            prevArr[prevArr.length - 1] !== task.speedBps
          ) {
            ensureTaskHistoryClone();
            nextTaskSpeedHistory[task.id] = shouldShift
              ? [...prevArr.slice(1), task.speedBps]
              : [...prevArr.slice(0, -1), task.speedBps];
          }
        }
      }

      let nextLogs = state.taskLogs;
      if (logsChanged) {
        nextLogs = {};
        for (const [taskId, entries] of Object.entries(state.taskLogs)) {
          if (reconciled.tasksById[taskId]) {
            nextLogs[taskId] = entries;
          }
        }
        for (const [taskId, entries] of recentEntries) {
          if (!reconciled.tasksById[taskId] || !entries || entries.length === 0) {
            continue;
          }
          const existing = nextLogs[taskId] ?? [];
          const existingKeys = new Set(
            existing.map((e) => `${e.timestampMs}:${e.segmentIndex}:${e.message}`)
          );
          const deduped = entries.filter(
            (e) =>
              !existingKeys.has(`${e.timestampMs}:${e.segmentIndex}:${e.message}`)
          );
          if (deduped.length > 0) {
            nextLogs[taskId] = [...existing, ...deduped].slice(-120);
          }
        }
      }

      const selectedExists =
        state.selectedTaskId !== null &&
        Boolean(reconciled.tasksById[state.selectedTaskId]);
      const selectedTaskId = selectedExists ? state.selectedTaskId : null;
      const inspectorOpen = selectedExists ? state.inspectorOpen : false;

      const checkedChanged = state.checkedTaskIds.some(
        (id) => !reconciled.tasksById[id]
      );
      const checkedTaskIds = checkedChanged
        ? state.checkedTaskIds.filter((id) => Boolean(reconciled.tasksById[id]))
        : state.checkedTaskIds;

      return {
        tasks: reconciled.tasks,
        tasksById: reconciled.tasksById,
        taskIds: reconciled.taskIds,
        selectedTaskId,
        inspectorOpen,
        checkedTaskIds,
        totalDownloadSpeedBps: frame.totalDownloadSpeedBps,
        activeTaskCount: frame.activeTaskCount,
        activeConnectionsCount,
        peakSpeedBps: Math.max(state.peakSpeedBps, frame.totalDownloadSpeedBps),
        speedHistory: nextSpeedHistory,
        taskSpeedHistory: nextTaskSpeedHistory,
        lastSampleShiftMs: shouldShift ? now : state.lastSampleShiftMs,
        taskLogs: nextLogs,
      };
    });
  },

  refreshTasksAndQueues: async () => {
    const [tasksRes, queuesRes] = await Promise.allSettled([
      tauriClient.listDownloads(),
      tauriClient.listQueues(),
    ]);
    set((state) => {
      const incomingTasks =
        tasksRes.status === "fulfilled" ? tasksRes.value : state.tasks;
      const queues =
        queuesRes.status === "fulfilled" ? queuesRes.value : state.queues;

      const reconciled = reconcileTasksWithSharing(
        state.tasks,
        state.tasksById,
        state.taskIds,
        incomingTasks
      );

      let activeConnectionsCount = 0;
      let totalDownloadSpeedBps = 0;
      let activeTaskCount = 0;
      for (const task of reconciled.tasks) {
        activeConnectionsCount += task.activeConnections;
        totalDownloadSpeedBps += task.speedBps;
        if (
          task.status === "downloading" ||
          task.status === "probing" ||
          task.status === "merging_media" ||
          task.status === "verifying_checksum"
        ) {
          activeTaskCount += 1;
        }
      }

      const selectedExists =
        state.selectedTaskId !== null &&
        Boolean(reconciled.tasksById[state.selectedTaskId]);
      const activeQueueExists =
        state.activeQueueFilter === null ||
        queues.some((q) => q.id === state.activeQueueFilter);

      return {
        tasks: reconciled.tasks,
        tasksById: reconciled.tasksById,
        taskIds: reconciled.taskIds,
        queues,
        totalDownloadSpeedBps,
        activeTaskCount,
        activeConnectionsCount,
        checkedTaskIds: state.checkedTaskIds.filter((id) =>
          Boolean(reconciled.tasksById[id])
        ),
        activeQueueFilter: activeQueueExists ? state.activeQueueFilter : null,
        selectedTaskId: selectedExists ? state.selectedTaskId : null,
        inspectorOpen: selectedExists ? state.inspectorOpen : false,
      };
    });
  },

  loadTaskLogs: async (taskId: string) => {
    try {
      const entries = await tauriClient.getTaskLogs(taskId);
      set((state) => ({
        taskLogs: {
          ...state.taskLogs,
          [taskId]: entries,
        },
      }));
    } catch {
      // ignore if logs unavailable
    }
  },

  selectTask: (taskId: string | null, openInspector = true) => {
    set((state) => ({
      selectedTaskId: taskId,
      inspectorOpen: taskId ? openInspector : false,
      inspectorTab: state.inspectorTab,
    }));
    if (taskId) {
      void get().loadTaskLogs(taskId);
    }
  },

  closeInspector: () => set({ inspectorOpen: false }),

  toggleCheckTask: (taskId: string) => {
    set((state) => ({
      checkedTaskIds: state.checkedTaskIds.includes(taskId)
        ? state.checkedTaskIds.filter((id) => id !== taskId)
        : [...state.checkedTaskIds, taskId],
    }));
  },

  setCheckedTasks: (taskIds: string[]) => set({ checkedTaskIds: taskIds }),
  setActiveCategory: (cat: CategoryFilter) =>
    set({ activeCategory: cat, activeQueueFilter: null }),
  setActiveQueueFilter: (queueId: string | null) =>
    set((state) => ({
      activeQueueFilter: queueId,
      activeCategory: queueId !== null ? "all" : state.activeCategory,
    })),
  setSearchQuery: (q: string) => set({ searchQuery: q }),
  setInspectorOpen: (open: boolean) =>
    set((state) => ({
      inspectorOpen: open,
      selectedTaskId:
        open && !state.selectedTaskId ? state.taskIds[0] ?? null : state.selectedTaskId,
    })),
  setInspectorTab: (tab: InspectorTab) =>
    set({ inspectorTab: tab, inspectorOpen: true }),

  setLanguage: async (language: "vi" | "en") => {
    const prev = get().settings;
    const next = { ...prev, language };
    set({ settings: next });
    try {
      const persisted = await tauriClient.updateSettings(next);
      set({ settings: persisted });
    } catch (err) {
      set({ settings: prev });
      get().pushToast("error", formatIpcError(err, "Failed to update language"));
    }
  },

  setResolvedTheme: (resolvedTheme: ResolvedTheme) => set({ resolvedTheme }),

  setTheme: async (theme: "dark" | "light" | "system") => {
    const prev = get().settings;
    const prevResolved = get().resolvedTheme;
    const next = { ...prev, theme };
    set({
      settings: next,
      resolvedTheme: resolveEffectiveTheme(theme, getSystemPrefersDark()),
    });
    try {
      const persisted = await tauriClient.updateSettings(next);
      set({
        settings: persisted,
        resolvedTheme: resolveEffectiveTheme(
          persisted.theme,
          getSystemPrefersDark()
        ),
      });
    } catch (err) {
      set({ settings: prev, resolvedTheme: prevResolved });
      get().pushToast("error", formatIpcError(err, "Failed to update theme"));
    }
  },

  saveSettings: async (next: AppSettings) => {
    const prev = get().settings;
    const prevResolved = get().resolvedTheme;
    set({
      settings: next,
      resolvedTheme: resolveEffectiveTheme(next.theme, getSystemPrefersDark()),
    });
    try {
      const persisted = await tauriClient.updateSettings(next);
      set({
        settings: persisted,
        resolvedTheme: resolveEffectiveTheme(
          persisted.theme,
          getSystemPrefersDark()
        ),
      });
      void get().refreshRpcStatus();
    } catch (err) {
      set({ settings: prev, resolvedTheme: prevResolved });
      throw err;
    }
  },

  toggleGlobalSpeedLimiter: async () => {
    const prev = get().settings;
    const next: AppSettings = {
      ...prev,
      speedLimiterEnabled: !prev.speedLimiterEnabled,
      globalSpeedLimitBps: prev.globalSpeedLimitBps ?? 25 * 1024 * 1024,
    };
    set({ settings: next });
    try {
      const persisted = await tauriClient.updateSettings(next);
      set({ settings: persisted });
    } catch (err) {
      set({ settings: prev });
      get().pushToast(
        "error",
        formatIpcError(err, "Failed to toggle speed limiter")
      );
    }
  },

  updateGlobalSpeedLimitBps: async (bps: number | null) => {
    const prev = get().settings;
    const next: AppSettings = {
      ...prev,
      globalSpeedLimitBps: bps,
    };
    set({ settings: next });
    try {
      const persisted = await tauriClient.updateSettings(next);
      set({ settings: persisted });
    } catch (err) {
      set({ settings: prev });
      get().pushToast(
        "error",
        formatIpcError(err, "Failed to update speed limit")
      );
    }
  },

  toggleMiniWidget: async (visible?: boolean | null) => {
    try {
      const nextVis = await tauriClient.toggleMiniWidget(visible);
      set((state) => ({
        settings: { ...state.settings, showMiniWidget: nextVis },
      }));
    } catch (err) {
      get().pushToast(
        "error",
        formatIpcError(err, "Failed to toggle Mini Dropzone")
      );
    }
  },

  openAddModal: (opts) =>
    set((state) => ({
      ...closedModalsState,
      batchModal: { ...state.batchModal, open: false },
      settingsModal: { ...state.settingsModal, open: false },
      addModal: {
        open: true,
        initialUrl:
          opts?.url ??
          opts?.interceptPayload?.url ??
          opts?.refreshTask?.url ??
          "",
        interceptPayload: opts?.interceptPayload ?? null,
        refreshTask: opts?.refreshTask ?? null,
      },
    })),
  closeAddModal: () =>
    set({
      addModal: {
        open: false,
        initialUrl: "",
        interceptPayload: null,
        refreshTask: null,
      },
    }),

  openMediaModal: (urlOrOpts = "") =>
    set((state) => {
      const isObj = typeof urlOrOpts === "object" && urlOrOpts !== null;
      const initialUrl = isObj
        ? urlOrOpts.url ?? urlOrOpts.interceptPayload?.url ?? ""
        : urlOrOpts;
      const interceptPayload = isObj
        ? urlOrOpts.interceptPayload ?? null
        : null;
      return {
        ...closedModalsState,
        batchModal: { ...state.batchModal, open: false },
        settingsModal: { ...state.settingsModal, open: false },
        mediaModal: { open: true, initialUrl, interceptPayload },
      };
    }),
  closeMediaModal: () =>
    set({
      mediaModal: { open: false, initialUrl: "", interceptPayload: null },
    }),

  openBatchModal: (pattern) =>
    set((state) => ({
      ...closedModalsState,
      settingsModal: { ...state.settingsModal, open: false },
      batchModal: {
        open: true,
        initialPattern: pattern ?? state.batchModal.initialPattern,
      },
    })),
  closeBatchModal: () =>
    set((state) => ({ batchModal: { ...state.batchModal, open: false } })),

  openQueueModal: (queueId = null) =>
    set((state) => ({
      ...closedModalsState,
      batchModal: { ...state.batchModal, open: false },
      settingsModal: { ...state.settingsModal, open: false },
      queueModal: { open: true, initialQueueId: queueId },
    })),
  closeQueueModal: () =>
    set({ queueModal: { open: false, initialQueueId: null } }),

  openSettingsModal: (tab = "engine") =>
    set((state) => ({
      ...closedModalsState,
      batchModal: { ...state.batchModal, open: false },
      settingsModal: { open: true, initialTab: tab },
    })),
  closeSettingsModal: () =>
    set((state) => ({
      settingsModal: { ...state.settingsModal, open: false },
    })),

  openDeleteModal: (taskIds) => {
    if (taskIds.length === 0) return;
    set((state) => ({
      ...closedModalsState,
      batchModal: { ...state.batchModal, open: false },
      settingsModal: { ...state.settingsModal, open: false },
      deleteModal: { open: true, taskIds },
    }));
  },
  closeDeleteModal: () => set({ deleteModal: { open: false, taskIds: [] } }),

  openPropertiesModal: (taskId) => {
    if (!taskId) return;
    set((state) => ({
      ...closedModalsState,
      batchModal: { ...state.batchModal, open: false },
      settingsModal: { ...state.settingsModal, open: false },
      propertiesModal: { open: true, taskId },
    }));
  },
  closePropertiesModal: () =>
    set({ propertiesModal: { open: false, taskId: null } }),

  openCommandPalette: () =>
    set((state) => ({
      ...closedModalsState,
      batchModal: { ...state.batchModal, open: false },
      settingsModal: { ...state.settingsModal, open: false },
      commandPaletteOpen: true,
    })),
  closeCommandPalette: () => set({ commandPaletteOpen: false }),
  toggleCommandPalette: () =>
    set((state) =>
      state.commandPaletteOpen
        ? { commandPaletteOpen: false }
        : {
            ...closedModalsState,
            batchModal: { ...state.batchModal, open: false },
            settingsModal: { ...state.settingsModal, open: false },
            commandPaletteOpen: true,
          }
    ),

  setClipboardUrlBanner: (url) => set({ clipboardUrlBanner: url }),
  setExtensionPairRequest: (req) => set({ extensionPairRequest: req }),
  setPowerCountdown: (state) => set({ powerCountdown: state }),
  tickPowerCountdown: () =>
    set((state) => {
      if (!state.powerCountdown || !state.powerCountdown.active) return state;
      const nextSecs = state.powerCountdown.seconds - 1;
      if (nextSecs <= 0) {
        return { powerCountdown: null };
      }
      return {
        powerCountdown: {
          ...state.powerCountdown,
          seconds: nextSecs,
        },
      };
    }),

  pushToast: (tone, message) => {
    const id = `toast-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
    set((state) => ({
      toasts: [...state.toasts.slice(-3), { id, tone, message }],
    }));
    setTimeout(() => {
      get().dismissToast(id);
    }, 4000);
  },

  dismissToast: (id) =>
    set((state) => ({
      toasts: state.toasts.filter((t) => t.id !== id),
    })),

  applyUpdateAvailable: (info) =>
    set((state) => ({
      updateInfo: info,
      updateBannerDismissed:
        info.latestVersion &&
        info.latestVersion !== state.updateInfo?.latestVersion
          ? false
          : state.updateBannerDismissed,
    })),

  applyUpdateProgress: (ev) => set({ updateProgress: ev }),

  dismissUpdateBanner: () => set({ updateBannerDismissed: true }),

  openUpdateModal: () =>
    set((state) => ({
      ...closedModalsState,
      batchModal: { ...state.batchModal, open: false },
      settingsModal: { ...state.settingsModal, open: false },
      updateModalOpen: true,
    })),

  closeUpdateModal: () =>
    set((state) => {
      const stage = state.updateProgress?.stage;
      const busy =
        state.checkingUpdate ||
        stage === "checking" ||
        stage === "downloading" ||
        stage === "verifying" ||
        stage === "pausing_tasks" ||
        stage === "installing";
      if (busy) return state;
      return {
        updateModalOpen: false,
        updateProgress: stage === "error" ? null : state.updateProgress,
      };
    }),

  checkForUpdates: async (manual = true, openModalOnAvailable = false) => {
    if (get().checkingUpdate) return get().updateInfo;
    set({ checkingUpdate: true });
    try {
      const info = await tauriClient.checkForUpdate(manual);
      set({
        updateInfo: info,
        checkingUpdate: false,
        updateBannerDismissed: info.available
          ? false
          : get().updateBannerDismissed,
      });
      if (info.available && openModalOnAvailable) {
        get().openUpdateModal();
      }
      return info;
    } catch (err) {
      set({ checkingUpdate: false });
      if (manual) {
        get().pushToast(
          "error",
          formatIpcError(err, "Failed to check for updates")
        );
      }
      return null;
    }
  },

  installAvailableUpdate: async () => {
    set({
      updateProgress: {
        stage: "downloading",
        downloadedBytes: 0,
        totalBytes: null,
        percent: 0,
        speedBps: 0,
        message: null,
      },
    });
    try {
      await tauriClient.installAvailableUpdate();
      if (!isTauriRuntime()) {
        set({ updateProgress: null, updateModalOpen: false });
        get().pushToast(
          "success",
          get().settings.language === "vi"
            ? "Mô phỏng cập nhật hoàn tất!"
            : "Preview update simulation complete!"
        );
      }
    } catch (err) {
      const msg = formatIpcError(err, "Update installation failed");
      set({
        updateProgress: {
          stage: "error",
          downloadedBytes: 0,
          totalBytes: null,
          percent: 0,
          speedBps: 0,
          message: msg,
        },
      });
    }
  },

  skipAvailableUpdate: async (version) => {
    try {
      const persisted = await tauriClient.skipUpdateVersion(version);
      set((state) => ({
        settings: persisted,
        updateBannerDismissed: true,
        updateModalOpen: false,
        updateInfo: state.updateInfo
          ? { ...state.updateInfo, available: false }
          : null,
      }));
    } catch (err) {
      get().pushToast(
        "error",
        formatIpcError(err, "Failed to save skipped version")
      );
    }
  },
}));
