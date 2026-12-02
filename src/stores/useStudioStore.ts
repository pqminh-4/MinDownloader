import { create } from "zustand";
import type {
  AppSettings,
  ConnectionLogEntry,
  DownloadCategory,
  DownloadQueue,
  DownloadTaskSnapshot,
  ExtensionInterceptPayload,
  TelemetryFrame,
} from "../types/ipc";
import { createDefaultSettings } from "../services/mockData";
import { tauriClient, type NormalizedPowerCountdown } from "../services/tauriClient";

export type CategoryFilter = "all" | "active" | "completed" | DownloadCategory;
export type InspectorTab = "segments" | "logs" | "checksum";
export type SettingsTab = "engine" | "categories" | "extension" | "system";

export interface ToastMessage {
  id: string;
  tone: "info" | "success" | "warn" | "error";
  message: string;
}

const HISTORY_SAMPLES = 60;

interface StudioState {
  initialized: boolean;
  tasks: DownloadTaskSnapshot[];
  selectedTaskId: string | null;
  checkedTaskIds: string[];
  activeCategory: CategoryFilter;
  activeQueueFilter: string | null;
  searchQuery: string;

  totalDownloadSpeedBps: number;
  activeTaskCount: number;
  peakSpeedBps: number;
  speedHistory: number[];
  taskSpeedHistory: Record<string, number[]>;
  lastSampleShiftMs: number;

  taskLogs: Record<string, ConnectionLogEntry[]>;
  queues: DownloadQueue[];
  settings: AppSettings;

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
  commandPaletteOpen: boolean;

  clipboardUrlBanner: string | null;
  powerCountdown: NormalizedPowerCountdown | null;
  toasts: ToastMessage[];

  bootstrap: () => Promise<void>;
  applyTelemetryFrame: (frame: TelemetryFrame) => void;
  refreshTasksAndQueues: () => Promise<void>;
  loadTaskLogs: (taskId: string) => Promise<void>;

  selectTask: (taskId: string | null) => void;
  toggleCheckTask: (taskId: string) => void;
  setCheckedTasks: (taskIds: string[]) => void;
  setActiveCategory: (cat: CategoryFilter) => void;
  setActiveQueueFilter: (queueId: string | null) => void;
  setSearchQuery: (q: string) => void;
  setInspectorOpen: (open: boolean) => void;
  setInspectorTab: (tab: InspectorTab) => void;

  setLanguage: (lang: "vi" | "en") => Promise<void>;
  setTheme: (theme: "dark" | "light" | "system") => Promise<void>;
  saveSettings: (next: AppSettings) => Promise<void>;
  toggleGlobalSpeedLimiter: () => Promise<void>;
  updateGlobalSpeedLimitBps: (bps: number | null) => Promise<void>;

  openAddModal: (opts?: {
    url?: string;
    interceptPayload?: ExtensionInterceptPayload | null;
    refreshTask?: DownloadTaskSnapshot | null;
  }) => void;
  closeAddModal: () => void;
  openMediaModal: (url?: string) => void;
  closeMediaModal: () => void;
  openBatchModal: (pattern?: string) => void;
  closeBatchModal: () => void;
  openQueueModal: (queueId?: string | null) => void;
  closeQueueModal: () => void;
  openSettingsModal: (tab?: SettingsTab) => void;
  closeSettingsModal: () => void;
  openDeleteModal: (taskIds: string[]) => void;
  closeDeleteModal: () => void;
  openCommandPalette: () => void;
  closeCommandPalette: () => void;
  toggleCommandPalette: () => void;

  setClipboardUrlBanner: (url: string | null) => void;
  setPowerCountdown: (state: NormalizedPowerCountdown | null) => void;
  tickPowerCountdown: () => void;

  pushToast: (tone: ToastMessage["tone"], message: string) => void;
  dismissToast: (id: string) => void;
}

const initialSeedHistory = Array.from({ length: HISTORY_SAMPLES }, (_, idx) => {
  if (idx < 35) return 0;
  const progress = (idx - 35) / 25;
  return Math.round((78 + progress * 68 + Math.sin(idx) * 9) * 1024 * 1024);
});

export const useStudioStore = create<StudioState>((set, get) => ({
  initialized: false,
  tasks: [],
  selectedTaskId: null,
  checkedTaskIds: [],
  activeCategory: "all",
  activeQueueFilter: null,
  searchQuery: "",

  totalDownloadSpeedBps: 0,
  activeTaskCount: 0,
  peakSpeedBps: 185 * 1024 * 1024,
  speedHistory: initialSeedHistory,
  taskSpeedHistory: {},
  lastSampleShiftMs: 0,

  taskLogs: {},
  queues: [],
  settings: createDefaultSettings(),

  inspectorOpen: true,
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
  commandPaletteOpen: false,

  clipboardUrlBanner: null,
  powerCountdown: null,
  toasts: [],

  bootstrap: async () => {
    const [settingsRes, tasksRes, queuesRes] = await Promise.allSettled([
      tauriClient.getSettings(),
      tauriClient.listDownloads(),
      tauriClient.listQueues(),
    ]);

    const settings =
      settingsRes.status === "fulfilled" ? settingsRes.value : get().settings;
    const tasks = tasksRes.status === "fulfilled" ? tasksRes.value : [];
    const queues = queuesRes.status === "fulfilled" ? queuesRes.value : [];

    const totalDownloadSpeedBps = tasks.reduce((sum, t) => sum + t.speedBps, 0);
    const activeTaskCount = tasks.filter((t) => t.status === "downloading").length;
    const selectedTaskId = get().selectedTaskId ?? tasks[0]?.id ?? null;

    set((state) => ({
      initialized: true,
      settings,
      tasks,
      queues,
      selectedTaskId,
      totalDownloadSpeedBps,
      activeTaskCount,
      peakSpeedBps: Math.max(state.peakSpeedBps, totalDownloadSpeedBps),
    }));

    if (selectedTaskId) {
      void get().loadTaskLogs(selectedTaskId);
    }
  },

  applyTelemetryFrame: (frame: TelemetryFrame) => {
    set((state) => {
      const now = frame.timestampMs || Date.now();
      const shouldShift = now - state.lastSampleShiftMs >= 900;

      const nextSpeedHistory = shouldShift
        ? [...state.speedHistory.slice(1), frame.totalDownloadSpeedBps]
        : [
            ...state.speedHistory.slice(0, -1),
            frame.totalDownloadSpeedBps,
          ];

      const nextTaskSpeedHistory = { ...state.taskSpeedHistory };
      for (const task of frame.tasks) {
        const prevArr =
          nextTaskSpeedHistory[task.id] ??
          Array.from({ length: HISTORY_SAMPLES }, () => task.speedBps);
        nextTaskSpeedHistory[task.id] = shouldShift
          ? [...prevArr.slice(1), task.speedBps]
          : [...prevArr.slice(0, -1), task.speedBps];
      }

      const nextLogs = { ...state.taskLogs };
      for (const [taskId, entries] of Object.entries(frame.recentLogs ?? {})) {
        if (!entries || entries.length === 0) continue;
        const existing = nextLogs[taskId] ?? [];
        const existingTimestamps = new Set(
          existing.map((e) => `${e.timestampMs}:${e.segmentIndex}:${e.message}`)
        );
        const deduped = entries.filter(
          (e) => !existingTimestamps.has(`${e.timestampMs}:${e.segmentIndex}:${e.message}`)
        );
        if (deduped.length > 0) {
          nextLogs[taskId] = [...existing, ...deduped].slice(-120);
        }
      }

      const selectedExists = frame.tasks.some((t) => t.id === state.selectedTaskId);
      const selectedTaskId = selectedExists
        ? state.selectedTaskId
        : frame.tasks[0]?.id ?? null;

      return {
        tasks: frame.tasks,
        selectedTaskId,
        totalDownloadSpeedBps: frame.totalDownloadSpeedBps,
        activeTaskCount: frame.activeTaskCount,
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
      const tasks = tasksRes.status === "fulfilled" ? tasksRes.value : state.tasks;
      const queues = queuesRes.status === "fulfilled" ? queuesRes.value : state.queues;
      const selectedExists = tasks.some((t) => t.id === state.selectedTaskId);
      return {
        tasks,
        queues,
        selectedTaskId: selectedExists ? state.selectedTaskId : tasks[0]?.id ?? null,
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

  selectTask: (taskId: string | null) => {
    set({ selectedTaskId: taskId });
    if (taskId) {
      void get().loadTaskLogs(taskId);
    }
  },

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
  setActiveQueueFilter: (queueId: string | null) => set({ activeQueueFilter: queueId }),
  setSearchQuery: (q: string) => set({ searchQuery: q }),
  setInspectorOpen: (open: boolean) => set({ inspectorOpen: open }),
  setInspectorTab: (tab: InspectorTab) => set({ inspectorTab: tab, inspectorOpen: true }),

  setLanguage: async (language: "vi" | "en") => {
    const next = { ...get().settings, language };
    set({ settings: next });
    await tauriClient.updateSettings(next);
  },

  setTheme: async (theme: "dark" | "light" | "system") => {
    const next = { ...get().settings, theme };
    set({ settings: next });
    await tauriClient.updateSettings(next);
  },

  saveSettings: async (next: AppSettings) => {
    set({ settings: next });
    const persisted = await tauriClient.updateSettings(next);
    set({ settings: persisted });
  },

  toggleGlobalSpeedLimiter: async () => {
    const cur = get().settings;
    const next: AppSettings = {
      ...cur,
      speedLimiterEnabled: !cur.speedLimiterEnabled,
      globalSpeedLimitBps: cur.globalSpeedLimitBps ?? 25 * 1024 * 1024,
    };
    set({ settings: next });
    await tauriClient.updateSettings(next);
  },

  updateGlobalSpeedLimitBps: async (bps: number | null) => {
    const cur = get().settings;
    const next: AppSettings = {
      ...cur,
      globalSpeedLimitBps: bps,
    };
    set({ settings: next });
    await tauriClient.updateSettings(next);
  },

  openAddModal: (opts) =>
    set({
      addModal: {
        open: true,
        initialUrl: opts?.url ?? opts?.interceptPayload?.url ?? opts?.refreshTask?.url ?? "",
        interceptPayload: opts?.interceptPayload ?? null,
        refreshTask: opts?.refreshTask ?? null,
      },
    }),
  closeAddModal: () =>
    set({
      addModal: {
        open: false,
        initialUrl: "",
        interceptPayload: null,
        refreshTask: null,
      },
    }),

  openMediaModal: (url = "") =>
    set({ mediaModal: { open: true, initialUrl: url } }),
  closeMediaModal: () => set({ mediaModal: { open: false, initialUrl: "" } }),

  openBatchModal: (pattern) =>
    set((state) => ({
      batchModal: {
        open: true,
        initialPattern: pattern ?? state.batchModal.initialPattern,
      },
    })),
  closeBatchModal: () =>
    set((state) => ({ batchModal: { ...state.batchModal, open: false } })),

  openQueueModal: (queueId = null) =>
    set({ queueModal: { open: true, initialQueueId: queueId } }),
  closeQueueModal: () => set({ queueModal: { open: false, initialQueueId: null } }),

  openSettingsModal: (tab = "engine") =>
    set({ settingsModal: { open: true, initialTab: tab } }),
  closeSettingsModal: () =>
    set((state) => ({ settingsModal: { ...state.settingsModal, open: false } })),

  openDeleteModal: (taskIds) => {
    if (taskIds.length === 0) return;
    set({ deleteModal: { open: true, taskIds } });
  },
  closeDeleteModal: () => set({ deleteModal: { open: false, taskIds: [] } }),
  openCommandPalette: () => set({ commandPaletteOpen: true }),
  closeCommandPalette: () => set({ commandPaletteOpen: false }),
  toggleCommandPalette: () =>
    set((state) => ({ commandPaletteOpen: !state.commandPaletteOpen })),

  setClipboardUrlBanner: (url) => set({ clipboardUrlBanner: url }),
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
}));
