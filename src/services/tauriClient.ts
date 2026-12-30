import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import {
  IPC_COMMANDS,
  IPC_EVENTS,
  type AddDownloadRequest,
  type AppSettings,
  type BatchExpandRequest,
  type BatchPreviewItem,
  type BinaryToolStatus,
  type CaptureSessionSnapshot,
  type CaptureSource,
  type ChecksumAlgorithm,
  type ChecksumVerifyResult,
  type ConnectionLogEntry,
  type DownloadQueue,
  type DownloadTaskSnapshot,
  type ExtensionInterceptPayload,
  type ExtensionPairRequestPayload,
  type MediaProbeResult,
  type NativeMessagingStatus,
  type PendingMainEventsPayload,
  type PostQueueAction,
  type ProbeUrlRequest,
  type ProbeUrlResult,
  type QueueCompletedPayload,
  type RpcBridgeStatus,
  type SegmentSnapshot,
  type TelemetryFrame,
  type UpdateInfo,
  type UpdateProgressEvent,
  type UpdateTaskPropertiesRequest,
} from "../types/ipc";
import {
  expandWildcardPatternClient,
  inferCategoryFromFileName,
  inferFileNameFromUrl,
} from "../utils/formatters";
import {
  createDefaultSettings,
  createInitialMockLogs,
  createInitialMockQueues,
  createInitialMockTasks,
  createMockBinaryStatus,
  createMockMediaProbe,
} from "./mockData";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export interface NormalizedPowerCountdown {
  active: boolean;
  seconds: number;
  action: PostQueueAction;
}

// ============================================================================
// Standalone Browser-Preview Mock Engine (when !isTauriRuntime())
// ============================================================================

const SETTINGS_STORAGE_KEY = "min_downloader_preview_settings_v1";

function loadMockSettings(): AppSettings {
  const defaults = createDefaultSettings();
  if (typeof window === "undefined") return defaults;
  try {
    const raw = window.localStorage.getItem(SETTINGS_STORAGE_KEY);
    if (!raw) return defaults;
    return { ...defaults, ...(JSON.parse(raw) as Partial<AppSettings>) };
  } catch {
    return defaults;
  }
}

function persistMockSettings(settings: AppSettings): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(SETTINGS_STORAGE_KEY, JSON.stringify(settings));
  } catch {
    // ignore storage quota errors
  }
}

class MockEngine {
  tasks: DownloadTaskSnapshot[] = createInitialMockTasks();
  logs: Record<string, ConnectionLogEntry[]> = createInitialMockLogs();
  queues: DownloadQueue[] = createInitialMockQueues();
  settings: AppSettings = loadMockSettings();
  ytdlpInstalled = true;

  private telemetrySubs = new Set<(frame: TelemetryFrame) => void>();
  private completedSubs = new Set<(info: { taskId: string; fileName?: string }) => void>();
  private powerSubs = new Set<(state: NormalizedPowerCountdown) => void>();
  private updateProgressSubs = new Set<(ev: UpdateProgressEvent) => void>();
  private timerId: ReturnType<typeof setInterval> | null = null;

  emitMockUpdateProgress(ev: UpdateProgressEvent) {
    this.updateProgressSubs.forEach((cb) => cb(ev));
  }

  onUpdateProgress(cb: (ev: UpdateProgressEvent) => void): () => void {
    this.updateProgressSubs.add(cb);
    return () => {
      this.updateProgressSubs.delete(cb);
    };
  }

  ensureTicker() {
    if (this.timerId !== null || typeof window === "undefined") return;
    this.timerId = setInterval(() => this.tick(150), 150);
  }

  stopTickerIfIdle() {
    if (this.telemetrySubs.size === 0 && this.timerId !== null) {
      clearInterval(this.timerId);
      this.timerId = null;
    }
  }

  private appendLog(taskId: string, segmentIndex: number, level: "info" | "warn" | "error", message: string) {
    const existing = this.logs[taskId] ?? [];
    const entry: ConnectionLogEntry = {
      timestampMs: Date.now(),
      segmentIndex,
      level,
      message,
    };
    this.logs[taskId] = [...existing.slice(-79), entry];
  }

  private tick(dtMs: number) {
    const dtSec = dtMs / 1000;
    const globalCeiling =
      this.settings.speedLimiterEnabled && this.settings.globalSpeedLimitBps
        ? this.settings.globalSpeedLimitBps
        : null;

    const activeTasks = this.tasks.filter((t) => t.status === "downloading");
    const perTaskGlobalCap =
      globalCeiling && activeTasks.length > 0
        ? Math.floor(globalCeiling / activeTasks.length)
        : null;

    const recentLogs: Record<string, ConnectionLogEntry[]> = {};

    this.tasks = this.tasks.map((task) => {
      if (task.status !== "downloading" || !task.totalBytes) {
        return task;
      }

      let capBps = task.speedLimitBps ?? perTaskGlobalCap;
      if (task.speedLimitBps && perTaskGlobalCap) {
        capBps = Math.min(task.speedLimitBps, perTaskGlobalCap);
      }

      const activeWorkers = task.segments.filter((s) => s.state === "downloading");
      const workerCount = Math.max(1, activeWorkers.length);
      const baseWorkerSpeed = capBps
        ? capBps / workerCount
        : task.maxConnections >= 32
          ? 3.6 * 1024 * 1024
          : 18.2 * 1024 * 1024;

      let newlyFinishedWorker = false;

      const updatedSegments: SegmentSnapshot[] = task.segments.map((seg, idx) => {
        if (seg.state !== "downloading") return seg;
        const wave = 0.88 + 0.24 * Math.sin(Date.now() / 420 + idx * 1.3);
        const speedBps = Math.max(1024, Math.round(baseWorkerSpeed * wave));
        const deltaBytes = Math.max(1, Math.round(speedBps * dtSec));
        const nextByte = seg.currentByte + deltaBytes;

        if (nextByte > seg.endByte) {
          newlyFinishedWorker = true;
          return {
            ...seg,
            currentByte: seg.endByte + 1,
            speedBps: 0,
            state: "completed",
          };
        }

        return {
          ...seg,
          currentByte: nextByte,
          speedBps,
        };
      });

      // Activate idle segment or perform dynamic work-stealing split
      if (newlyFinishedWorker) {
        const idleIdx = updatedSegments.findIndex((s) => s.state === "idle");
        if (idleIdx !== -1) {
          updatedSegments[idleIdx] = {
            ...updatedSegments[idleIdx],
            state: "downloading",
            speedBps: Math.round(baseWorkerSpeed),
          };
        } else {
          // Find largest remaining segment to split if > 2 MB
          let largestIdx = -1;
          let largestRem = 0;
          updatedSegments.forEach((s, i) => {
            if (s.state === "downloading") {
              const rem = s.endByte - s.currentByte + 1;
              if (rem > largestRem) {
                largestRem = rem;
                largestIdx = i;
              }
            }
          });
          if (largestIdx !== -1 && largestRem > this.settings.minSplitSizeBytes * 2 && updatedSegments.length < 32) {
            const target = updatedSegments[largestIdx];
            const mid = target.currentByte + Math.floor(largestRem / 2);
            updatedSegments[largestIdx] = {
              ...target,
              endByte: mid - 1,
            };
            const stolenSeg: SegmentSnapshot = {
              index: updatedSegments.length,
              startByte: mid,
              currentByte: mid,
              endByte: target.endByte,
              speedBps: Math.round(baseWorkerSpeed),
              state: "downloading",
              wasSplit: true,
            };
            updatedSegments.push(stolenSeg);
            this.appendLog(
              task.id,
              stolenSeg.index,
              "warn",
              `Dynamic split -> Worker #${stolenSeg.index + 1} stole bytes=${mid}-${target.endByte}`
            );
            recentLogs[task.id] = this.logs[task.id]?.slice(-3) ?? [];
          }
        }
      }

      const downloadedBytes = Math.min(
        task.totalBytes,
        updatedSegments.reduce((sum, s) => sum + Math.max(0, s.currentByte - s.startByte), 0)
      );
      const speedBps = updatedSegments.reduce((sum, s) => sum + s.speedBps, 0);
      const activeConnections = updatedSegments.filter((s) => s.state === "downloading").length;
      const allDone =
        downloadedBytes >= task.totalBytes ||
        updatedSegments.every((s) => s.state === "completed");

      if (allDone) {
        const finalizedSegments = updatedSegments.map((s) => ({
          ...s,
          currentByte: s.endByte + 1,
          speedBps: 0,
          state: "completed" as const,
        }));
        this.appendLog(task.id, 0, "info", "All HTTP Range segments flushed to disk (.minpart -> final)");
        recentLogs[task.id] = this.logs[task.id]?.slice(-3) ?? [];
        queueMicrotask(() => {
          this.completedSubs.forEach((cb) =>
            cb({ taskId: task.id, fileName: task.fileName })
          );
        });
        return {
          ...task,
          downloadedBytes: task.totalBytes,
          speedBps: 0,
          etaSeconds: 0,
          status: "completed",
          activeConnections: 0,
          segments: finalizedSegments,
          completedAtMs: Date.now(),
          computedChecksum:
            task.expectedChecksum ??
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
          checksumVerified: task.expectedChecksum ? true : null,
        };
      }

      const remaining = Math.max(0, task.totalBytes - downloadedBytes);
      const etaSeconds = speedBps > 0 ? Math.ceil(remaining / speedBps) : null;

      return {
        ...task,
        downloadedBytes,
        speedBps,
        etaSeconds,
        activeConnections,
        segments: updatedSegments,
      };
    });

    const totalDownloadSpeedBps = this.tasks.reduce((sum, t) => sum + t.speedBps, 0);
    const activeTaskCount = this.tasks.filter((t) => t.status === "downloading").length;

    const frame: TelemetryFrame = {
      timestampMs: Date.now(),
      totalDownloadSpeedBps,
      activeTaskCount,
      tasks: this.tasks,
      recentLogs,
    };

    this.telemetrySubs.forEach((cb) => cb(frame));
  }

  onTelemetry(cb: (frame: TelemetryFrame) => void): () => void {
    this.telemetrySubs.add(cb);
    this.ensureTicker();
    return () => {
      this.telemetrySubs.delete(cb);
      this.stopTickerIfIdle();
    };
  }

  onTaskCompleted(cb: (info: { taskId: string; fileName?: string }) => void): () => void {
    this.completedSubs.add(cb);
    return () => {
      this.completedSubs.delete(cb);
    };
  }

  onPowerCountdown(cb: (state: NormalizedPowerCountdown) => void): () => void {
    this.powerSubs.add(cb);
    return () => {
      this.powerSubs.delete(cb);
    };
  }

  emitPowerCountdown(state: NormalizedPowerCountdown) {
    this.powerSubs.forEach((cb) => cb(state));
  }

  createTaskFromRequest(req: AddDownloadRequest): DownloadTaskSnapshot {
    const fileName = (req.fileName && req.fileName.trim()) || inferFileNameFromUrl(req.url);
    const category = req.category ?? inferCategoryFromFileName(fileName);
    const rule = this.settings.categoryRules.find((r) => r.category === category);
    const saveDir = req.saveDir || rule?.saveDir || this.settings.defaultSaveDir;
    const maxConnections = Math.max(
      1,
      Math.min(32, req.maxConnections ?? this.settings.defaultMaxConnections)
    );
    const totalBytes = req.isMediaStream ? 890 * 1024 * 1024 : 512 * 1024 * 1024;
    const startImmediately = req.startImmediately ?? true;
    const status: DownloadTaskSnapshot["status"] = startImmediately
      ? "downloading"
      : req.queueId
        ? "queued"
        : "paused";

    const chunk = Math.floor(totalBytes / maxConnections);
    const segments: SegmentSnapshot[] = Array.from({ length: maxConnections }, (_, i) => {
      const startByte = i * chunk;
      const endByte = i === maxConnections - 1 ? totalBytes - 1 : (i + 1) * chunk - 1;
      return {
        index: i,
        startByte,
        currentByte: startByte,
        endByte,
        speedBps: status === "downloading" ? 6 * 1024 * 1024 : 0,
        state: status === "downloading" ? "downloading" : "idle",
        wasSplit: false,
      };
    });

    const id = `task-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
    const newTask: DownloadTaskSnapshot = {
      id,
      url: req.url,
      finalUrl: req.url,
      fileName,
      saveDir,
      category,
      totalBytes,
      downloadedBytes: 0,
      speedBps: status === "downloading" ? maxConnections * 6 * 1024 * 1024 : 0,
      etaSeconds: status === "downloading" ? 12 : null,
      resumable: true,
      status,
      queueId: req.queueId ?? null,
      activeConnections: status === "downloading" ? maxConnections : 0,
      maxConnections,
      segments,
      speedLimitBps: req.speedLimitBps ?? null,
      checksumAlgo: req.checksumAlgo ?? null,
      expectedChecksum: req.expectedChecksum ?? null,
      computedChecksum: null,
      checksumVerified: null,
      isMediaStream: Boolean(req.isMediaStream),
      mediaFormatId: req.mediaFormatId ?? null,
      etag: `"etag-${id}"`,
      lastModified: new Date().toUTCString(),
      referer: req.referer ?? null,
      userAgent: req.userAgent ?? null,
      errorMessage: null,
      createdAtMs: Date.now(),
      completedAtMs: null,
    };

    this.tasks = [newTask, ...this.tasks];
    this.appendLog(
      id,
      0,
      "info",
      `Initialized ${maxConnections}-segment download for ${fileName}`
    );

    if (req.queueId) {
      this.queues = this.queues.map((q) =>
        q.id === req.queueId && !q.taskIds.includes(id)
          ? { ...q, taskIds: [...q.taskIds, id] }
          : q
      );
    }

    return newTask;
  }
}

const mockEngine = new MockEngine();

// ============================================================================
// Unified Tauri v2 IPC Client + Browser Preview Fallback
// ============================================================================

export const tauriClient = {
  isTauri: isTauriRuntime,

  async probeUrl(req: ProbeUrlRequest): Promise<ProbeUrlResult> {
    if (isTauriRuntime()) {
      return invoke<ProbeUrlResult>(IPC_COMMANDS.PROBE_URL, { req });
    }
    const suggestedFileName = inferFileNameFromUrl(req.url);
    const category = inferCategoryFromFileName(suggestedFileName);
    const rule = mockEngine.settings.categoryRules.find((r) => r.category === category);
    return {
      url: req.url,
      finalUrl: req.url,
      suggestedFileName,
      contentType: "application/octet-stream",
      totalBytes: 1.48 * 1024 * 1024 * 1024,
      resumable: true,
      category,
      defaultSaveDir: rule?.saveDir ?? mockEngine.settings.defaultSaveDir,
      diskFreeBytes: 412 * 1024 * 1024 * 1024,
      etag: '"584000ab-2026"',
      lastModified: new Date().toUTCString(),
    };
  },

  async addDownload(req: AddDownloadRequest): Promise<DownloadTaskSnapshot> {
    if (isTauriRuntime()) {
      return invoke<DownloadTaskSnapshot>(IPC_COMMANDS.ADD_DOWNLOAD, { req });
    }
    return mockEngine.createTaskFromRequest(req);
  },

  async addBatchDownloads(reqs: AddDownloadRequest[]): Promise<DownloadTaskSnapshot[]> {
    if (isTauriRuntime()) {
      return invoke<DownloadTaskSnapshot[]>(IPC_COMMANDS.ADD_BATCH_DOWNLOADS, { reqs });
    }
    return reqs.map((req) => mockEngine.createTaskFromRequest(req));
  },

  async expandBatchPattern(req: BatchExpandRequest): Promise<BatchPreviewItem[]> {
    if (isTauriRuntime()) {
      return invoke<BatchPreviewItem[]>(IPC_COMMANDS.EXPAND_BATCH_PATTERN, { req });
    }
    return expandWildcardPatternClient(req.pattern);
  },

  async pauseDownload(taskId: string): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.PAUSE_DOWNLOAD, { taskId });
      return;
    }
    mockEngine.tasks = mockEngine.tasks.map((t) =>
      t.id === taskId && t.status !== "completed"
        ? {
            ...t,
            status: "paused",
            speedBps: 0,
            etaSeconds: null,
            activeConnections: 0,
            segments: t.segments.map((s) =>
              s.state === "downloading" ? { ...s, state: "idle", speedBps: 0 } : s
            ),
          }
        : t
    );
  },

  async resumeDownload(taskId: string): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.RESUME_DOWNLOAD, { taskId });
      return;
    }
    mockEngine.tasks = mockEngine.tasks.map((t) => {
      if (t.id !== taskId || t.status === "completed") return t;
      const nextSegs = t.segments.map((s) =>
        s.state !== "completed" ? { ...s, state: "downloading" as const } : s
      );
      return {
        ...t,
        status: "downloading",
        errorMessage: null,
        activeConnections: nextSegs.filter((s) => s.state === "downloading").length,
        segments: nextSegs,
      };
    });
  },

  async pauseAll(): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.PAUSE_ALL, {});
      return;
    }
    mockEngine.tasks = mockEngine.tasks.map((t) =>
      t.status === "downloading" || t.status === "queued"
        ? {
            ...t,
            status: "paused",
            speedBps: 0,
            etaSeconds: null,
            activeConnections: 0,
            segments: t.segments.map((s) =>
              s.state === "downloading" ? { ...s, state: "idle", speedBps: 0 } : s
            ),
          }
        : t
    );
  },

  async resumeAll(): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.RESUME_ALL, {});
      return;
    }
    mockEngine.tasks = mockEngine.tasks.map((t) => {
      if (t.status !== "paused" && t.status !== "queued" && t.status !== "failed") {
        return t;
      }
      const nextSegs = t.segments.map((s) =>
        s.state !== "completed" ? { ...s, state: "downloading" as const } : s
      );
      return {
        ...t,
        status: "downloading",
        errorMessage: null,
        activeConnections: nextSegs.filter((s) => s.state === "downloading").length,
        segments: nextSegs,
      };
    });
  },

  async deleteDownload(taskId: string, deleteFile: boolean): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.DELETE_DOWNLOAD, { taskId, deleteFile });
      return;
    }
    mockEngine.tasks = mockEngine.tasks.filter((t) => t.id !== taskId);
    mockEngine.queues = mockEngine.queues.map((q) => ({
      ...q,
      taskIds: q.taskIds.filter((id) => id !== taskId),
    }));
  },

  async refreshDownloadUrl(
    taskId: string,
    newUrl: string,
    cookies?: string | null,
    referer?: string | null
  ): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.REFRESH_DOWNLOAD_URL, {
        taskId,
        newUrl,
        cookies: cookies ?? null,
        referer: referer ?? null,
      });
      return;
    }
    mockEngine.tasks = mockEngine.tasks.map((t) => {
      if (t.id !== taskId) return t;
      const nextSegs = t.segments.map((s) =>
        s.state !== "completed" ? { ...s, state: "downloading" as const } : s
      );
      return {
        ...t,
        url: newUrl,
        finalUrl: newUrl,
        referer: referer ?? t.referer,
        errorMessage: null,
        status: t.status === "completed" ? "completed" : "downloading",
        activeConnections:
          t.status === "completed"
            ? 0
            : nextSegs.filter((s) => s.state === "downloading").length,
        segments: t.status === "completed" ? t.segments : nextSegs,
      };
    });
  },

  async setTaskSpeedLimit(
    taskId: string,
    speedLimitBps: number | null
  ): Promise<DownloadTaskSnapshot | void> {
    if (isTauriRuntime()) {
      return invoke<DownloadTaskSnapshot>(IPC_COMMANDS.SET_TASK_SPEED_LIMIT, {
        taskId,
        speedLimitBps,
      });
    }
    const clean = speedLimitBps && speedLimitBps > 0 ? speedLimitBps : null;
    mockEngine.tasks = mockEngine.tasks.map((t) =>
      t.id === taskId ? { ...t, speedLimitBps: clean } : t
    );
  },

  async verifyTaskChecksum(
    taskId: string,
    algo: ChecksumAlgorithm,
    expected?: string | null
  ): Promise<ChecksumVerifyResult> {
    if (isTauriRuntime()) {
      return invoke<ChecksumVerifyResult>(IPC_COMMANDS.VERIFY_TASK_CHECKSUM, {
        taskId,
        algo,
        expected: expected ?? null,
      });
    }
    const sampleHashes: Record<ChecksumAlgorithm, string> = {
      crc32: "00000000",
      md5: "d41d8cd98f00b204e9800998ecf8427e",
      sha1: "da39a3ee5e6b4b0d3255bfef95601890afd80709",
      sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
      sha512:
        "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e",
      blake3: "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262",
    };
    const task = mockEngine.tasks.find((t) => t.id === taskId);
    const sameAlgo = task?.checksumAlgo === algo;
    const computedChecksum =
      (sameAlgo ? task?.computedChecksum : null) || sampleHashes[algo];
    const cleanExpected = expected?.trim().toLowerCase() || null;
    const matched = cleanExpected
      ? cleanExpected === computedChecksum.toLowerCase()
      : null;

    mockEngine.tasks = mockEngine.tasks.map((t) =>
      t.id === taskId
        ? {
            ...t,
            checksumAlgo: algo,
            expectedChecksum: cleanExpected,
            computedChecksum,
            checksumVerified: matched,
          }
        : t
    );

    return {
      taskId,
      algorithm: algo,
      computedChecksum,
      expectedChecksum: cleanExpected,
      matched,
    };
  },

  async listDownloads(): Promise<DownloadTaskSnapshot[]> {
    if (isTauriRuntime()) {
      return invoke<DownloadTaskSnapshot[]>(IPC_COMMANDS.LIST_DOWNLOADS, {});
    }
    return [...mockEngine.tasks];
  },

  async getTaskLogs(taskId: string): Promise<ConnectionLogEntry[]> {
    if (isTauriRuntime()) {
      return invoke<ConnectionLogEntry[]>(IPC_COMMANDS.GET_TASK_LOGS, { taskId });
    }
    return [...(mockEngine.logs[taskId] ?? [])];
  },

  async openTaskFile(taskId: string): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.OPEN_TASK_FILE, { taskId });
    }
  },

  async openTaskFolder(taskId: string): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.OPEN_TASK_FOLDER, { taskId });
    }
  },

  async probeMediaUrl(
    url: string,
    cookies?: string | null,
    referer?: string | null,
    sniffedSubtitles?: { url: string; label?: string | null; lang?: string | null }[] | null
  ): Promise<MediaProbeResult> {
    if (isTauriRuntime()) {
      return invoke<MediaProbeResult>(IPC_COMMANDS.PROBE_MEDIA_URL, {
        url,
        cookies: cookies ?? null,
        referer: referer ?? null,
        sniffedSubtitles: sniffedSubtitles ?? null,
      });
    }
    return createMockMediaProbe(url);
  },

  async getBinaryToolsStatus(): Promise<BinaryToolStatus> {
    if (isTauriRuntime()) {
      return invoke<BinaryToolStatus>(IPC_COMMANDS.GET_BINARY_TOOLS_STATUS, {});
    }
    return createMockBinaryStatus(mockEngine.ytdlpInstalled);
  },

  async installYtdlp(): Promise<BinaryToolStatus> {
    if (isTauriRuntime()) {
      const res = await invoke<BinaryToolStatus | string>(IPC_COMMANDS.INSTALL_YTDLP, {});
      if (res && typeof res === "object" && "ytdlpAvailable" in res) {
        return res;
      }
      return invoke<BinaryToolStatus>(IPC_COMMANDS.GET_BINARY_TOOLS_STATUS, {});
    }
    mockEngine.ytdlpInstalled = true;
    return createMockBinaryStatus(true);
  },

  async updateYtdlp(): Promise<BinaryToolStatus> {
    if (isTauriRuntime()) {
      return invoke<BinaryToolStatus>(IPC_COMMANDS.UPDATE_YTDLP, {});
    }
    mockEngine.ytdlpInstalled = true;
    return createMockBinaryStatus(true);
  },

  async installFfmpeg(): Promise<BinaryToolStatus> {
    if (isTauriRuntime()) {
      return invoke<BinaryToolStatus>(IPC_COMMANDS.INSTALL_FFMPEG, {});
    }
    return createMockBinaryStatus(mockEngine.ytdlpInstalled);
  },

  async updateTaskProperties(
    req: UpdateTaskPropertiesRequest
  ): Promise<DownloadTaskSnapshot> {
    if (isTauriRuntime()) {
      return invoke<DownloadTaskSnapshot>(IPC_COMMANDS.UPDATE_TASK_PROPERTIES, {
        req,
      });
    }
    const idx = mockEngine.tasks.findIndex((t) => t.id === req.taskId);
    if (idx === -1) throw new Error(`Task not found: ${req.taskId}`);
    const prev = mockEngine.tasks[idx];
    const next: DownloadTaskSnapshot = {
      ...prev,
      url: req.url?.trim() || prev.url,
      fileName: req.fileName?.trim() || prev.fileName,
      saveDir: req.saveDir?.trim() || prev.saveDir,
      category: req.category ?? prev.category,
      maxConnections: req.maxConnections ?? prev.maxConnections,
      speedLimitBps:
        req.speedLimitBps === undefined
          ? prev.speedLimitBps
          : req.speedLimitBps && req.speedLimitBps > 0
            ? req.speedLimitBps
            : null,
      referer: req.referer !== undefined ? req.referer : prev.referer,
      userAgent: req.userAgent !== undefined ? req.userAgent : prev.userAgent,
      checksumAlgo:
        req.checksumAlgo !== undefined ? req.checksumAlgo : prev.checksumAlgo,
      expectedChecksum:
        req.expectedChecksum !== undefined
          ? req.expectedChecksum
          : prev.expectedChecksum,
      postAction: req.postAction !== undefined ? req.postAction : prev.postAction,
    };
    mockEngine.tasks[idx] = next;
    return next;
  },

  async assignTaskToQueue(
    taskId: string,
    queueId: string | null
  ): Promise<DownloadTaskSnapshot> {
    if (isTauriRuntime()) {
      return invoke<DownloadTaskSnapshot>(IPC_COMMANDS.ASSIGN_TASK_TO_QUEUE, {
        taskId,
        queueId,
      });
    }
    const idx = mockEngine.tasks.findIndex((t) => t.id === taskId);
    if (idx === -1) throw new Error(`Task not found: ${taskId}`);
    mockEngine.tasks[idx] = { ...mockEngine.tasks[idx], queueId };
    mockEngine.queues = mockEngine.queues.map((q) => {
      const cleaned = q.taskIds.filter((id) => id !== taskId);
      if (queueId && q.id === queueId) {
        return { ...q, taskIds: [...cleaned, taskId] };
      }
      return { ...q, taskIds: cleaned };
    });
    return mockEngine.tasks[idx];
  },

  async setTaskMaxConnections(
    taskId: string,
    maxConnections: number
  ): Promise<DownloadTaskSnapshot> {
    if (isTauriRuntime()) {
      return invoke<DownloadTaskSnapshot>(
        IPC_COMMANDS.SET_TASK_MAX_CONNECTIONS,
        { taskId, maxConnections }
      );
    }
    const idx = mockEngine.tasks.findIndex((t) => t.id === taskId);
    if (idx === -1) throw new Error(`Task not found: ${taskId}`);
    mockEngine.tasks[idx] = {
      ...mockEngine.tasks[idx],
      maxConnections: Math.min(32, Math.max(1, maxConnections)),
    };
    return mockEngine.tasks[idx];
  },

  async clearCompletedTasks(): Promise<number> {
    if (isTauriRuntime()) {
      return invoke<number>(IPC_COMMANDS.CLEAR_COMPLETED_TASKS, {});
    }
    const before = mockEngine.tasks.length;
    mockEngine.tasks = mockEngine.tasks.filter((t) => t.status !== "completed");
    return before - mockEngine.tasks.length;
  },

  async retryFailedDownloads(): Promise<number> {
    if (isTauriRuntime()) {
      return invoke<number>(IPC_COMMANDS.RETRY_FAILED_DOWNLOADS, {});
    }
    let count = 0;
    mockEngine.tasks = mockEngine.tasks.map((t) => {
      if (t.status === "failed") {
        count += 1;
        return { ...t, status: "downloading", errorMessage: null };
      }
      return t;
    });
    return count;
  },

  async cleanupOrphanTempFiles(): Promise<number> {
    if (isTauriRuntime()) {
      return invoke<number>(IPC_COMMANDS.CLEANUP_ORPHAN_TEMP_FILES, {});
    }
    return 0;
  },

  async importLinksFromFile(
    path: string,
    formatHint?: string | null
  ): Promise<AddDownloadRequest[]> {
    if (isTauriRuntime()) {
      return invoke<AddDownloadRequest[]>(IPC_COMMANDS.IMPORT_LINKS_FROM_FILE, {
        path,
        formatHint: formatHint ?? null,
      });
    }
    return [];
  },

  async exportTasksToFile(
    path: string,
    format: "txt" | "ef2" | "json",
    taskIds?: string[] | null
  ): Promise<number> {
    if (isTauriRuntime()) {
      return invoke<number>(IPC_COMMANDS.EXPORT_TASKS_TO_FILE, {
        path,
        format,
        taskIds: taskIds && taskIds.length > 0 ? taskIds : null,
      });
    }
    return taskIds?.length ?? mockEngine.tasks.length;
  },

  async backupDatabase(destPath: string): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.BACKUP_DATABASE, { destPath });
    }
  },

  async vacuumDatabase(): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.VACUUM_DATABASE, {});
    }
  },

  async listQueues(): Promise<DownloadQueue[]> {
    if (isTauriRuntime()) {
      return invoke<DownloadQueue[]>(IPC_COMMANDS.LIST_QUEUES, {});
    }
    return [...mockEngine.queues];
  },

  async saveQueue(queue: DownloadQueue): Promise<DownloadQueue> {
    if (isTauriRuntime()) {
      const saved = await invoke<DownloadQueue | null | undefined>(
        IPC_COMMANDS.SAVE_QUEUE,
        { queue }
      );
      return saved ?? queue;
    }
    const exists = mockEngine.queues.some((q) => q.id === queue.id);
    mockEngine.queues = exists
      ? mockEngine.queues.map((q) => (q.id === queue.id ? queue : q))
      : [...mockEngine.queues, queue];
    return queue;
  },

  async deleteQueue(queueId: string): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.DELETE_QUEUE, { queueId });
      return;
    }
    mockEngine.queues = mockEngine.queues.filter((q) => q.id !== queueId);
  },

  async startQueue(queueId: string): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.START_QUEUE, { queueId });
      return;
    }
    mockEngine.queues = mockEngine.queues.map((q) =>
      q.id === queueId ? { ...q, isRunning: true } : q
    );
    mockEngine.tasks = mockEngine.tasks.map((t) =>
      t.queueId === queueId && (t.status === "queued" || t.status === "paused")
        ? {
            ...t,
            status: "downloading",
            segments: t.segments.map((s) =>
              s.state !== "completed" ? { ...s, state: "downloading" as const } : s
            ),
          }
        : t
    );
  },

  async stopQueue(queueId: string): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.STOP_QUEUE, { queueId });
      return;
    }
    mockEngine.queues = mockEngine.queues.map((q) =>
      q.id === queueId ? { ...q, isRunning: false } : q
    );
    mockEngine.tasks = mockEngine.tasks.map((t) =>
      t.queueId === queueId && t.status === "downloading"
        ? {
            ...t,
            status: "paused",
            speedBps: 0,
            activeConnections: 0,
            segments: t.segments.map((s) =>
              s.state === "downloading" ? { ...s, state: "idle", speedBps: 0 } : s
            ),
          }
        : t
    );
  },

  async cancelPowerAction(): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.CANCEL_POWER_ACTION, {});
      return;
    }
    mockEngine.emitPowerCountdown({ active: false, seconds: 0, action: "none" });
  },

  triggerMockPowerCountdown(action: PostQueueAction = "shutdown", seconds = 60): void {
    mockEngine.emitPowerCountdown({ active: true, seconds, action });
  },

  async getSettings(): Promise<AppSettings> {
    if (isTauriRuntime()) {
      return invoke<AppSettings>(IPC_COMMANDS.GET_SETTINGS, {});
    }
    return { ...mockEngine.settings };
  },

  async updateSettings(settings: AppSettings): Promise<AppSettings> {
    if (isTauriRuntime()) {
      const updated = await invoke<AppSettings | null | undefined>(
        IPC_COMMANDS.UPDATE_SETTINGS,
        { settings }
      );
      return updated ?? settings;
    }
    mockEngine.settings = { ...settings };
    persistMockSettings(mockEngine.settings);
    return { ...mockEngine.settings };
  },

  async getRpcBridgeStatus(): Promise<RpcBridgeStatus> {
    if (isTauriRuntime()) {
      return invoke<RpcBridgeStatus>(IPC_COMMANDS.GET_RPC_BRIDGE_STATUS, {});
    }
    return {
      running: false,
      boundPort: null,
      configuredPort: mockEngine.settings.rpcPort,
      error: "Preview mode",
    };
  },

  async getExtensionInstallDir(): Promise<string | null> {
    if (isTauriRuntime()) {
      return invoke<string | null>(IPC_COMMANDS.GET_EXTENSION_INSTALL_DIR, {});
    }
    return null;
  },

  async toggleMiniWidget(visible?: boolean | null): Promise<boolean> {
    if (isTauriRuntime()) {
      const next = await invoke<boolean | null | undefined>(
        IPC_COMMANDS.TOGGLE_MINI_WIDGET,
        {
          visible: visible ?? null,
        }
      );
      return Boolean(next);
    }
    const nextVisible =
      visible !== null && visible !== undefined
        ? visible
        : !mockEngine.settings.showMiniWidget;
    mockEngine.settings = { ...mockEngine.settings, showMiniWidget: nextVisible };
    persistMockSettings(mockEngine.settings);
    if (nextVisible && typeof window !== "undefined") {
      window.open(
        `${window.location.pathname}?window=mini-widget`,
        "min-mini-widget",
        "width=276,height=84,menubar=no,toolbar=no,location=no,status=no"
      );
    } else if (
      !nextVisible &&
      typeof window !== "undefined" &&
      new URLSearchParams(window.location.search).get("window") === "mini-widget"
    ) {
      window.close();
    }
    return nextVisible;
  },

  async openTransferWindow(taskId: string): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.OPEN_TRANSFER_WINDOW, { taskId });
      return;
    }
    if (typeof window !== "undefined") {
      window.open(
        `${window.location.pathname}?window=transfer-popup&taskId=${encodeURIComponent(
          taskId
        )}`,
        `min-transfer-${taskId}`,
        "width=640,height=510,menubar=no,toolbar=no,location=no,status=no"
      );
    }
  },

  async getCaptureSession(captureId: string): Promise<CaptureSessionSnapshot | null> {
    if (isTauriRuntime()) {
      return invoke<CaptureSessionSnapshot | null>(IPC_COMMANDS.GET_CAPTURE_SESSION, {
        captureId,
      });
    }
    if (typeof window === "undefined") return null;
    const params = new URLSearchParams(window.location.search);
    const previewUrl =
      params.get("url") ||
      "https://releases.ubuntu.com/26.04/ubuntu-26.04-desktop-amd64.iso";
    const previewMedia = params.get("media") === "1";
    const sourceParam = (params.get("source") as CaptureSource | null) ?? "extension";
    return {
      captureId,
      source: sourceParam,
      payload: {
        url: previewUrl,
        pageUrl: previewMedia ? previewUrl : null,
        fileName: inferFileNameFromUrl(previewUrl),
        fileSize: 1.48 * 1024 * 1024 * 1024,
        mimeType: previewMedia ? "application/vnd.apple.mpegurl" : "application/octet-stream",
        referer: "https://releases.ubuntu.com/",
        userAgent: navigator.userAgent,
        cookies: null,
        tabTitle: "Browser Preview Intercept",
        isMediaStream: previewMedia,
        sniffedSubtitles: null,
      },
      createdAtMs: Date.now(),
      initialError: null,
    };
  },

  async dismissCaptureSession(captureId: string): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.DISMISS_CAPTURE_SESSION, { captureId });
    }
  },

  async promoteCaptureToTransfer(captureId: string, taskId: string): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.PROMOTE_CAPTURE_TO_TRANSFER, {
        captureId,
        taskId,
      });
    }
  },

  async captureExternalUrl(
    url: string,
    source: CaptureSource = "dropzone",
    isMediaStream?: boolean | null
  ): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.CAPTURE_EXTERNAL_URL, {
        url,
        source,
        isMediaStream: isMediaStream ?? null,
      });
      return;
    }
    if (typeof window !== "undefined") {
      const id = `preview-${Date.now().toString(36)}`;
      window.open(
        `${window.location.pathname}?window=capture-dialog&captureId=${encodeURIComponent(
          id
        )}&source=${encodeURIComponent(source)}&url=${encodeURIComponent(url)}`,
        `min-capture-${id}`,
        "width=640,height=540,menubar=no,toolbar=no,location=no,status=no"
      );
    }
  },

  async revealMainWindow(taskId?: string | null): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.REVEAL_MAIN_WINDOW, {
        taskId: taskId ?? null,
      });
    }
  },

  async closeCurrentWindow(): Promise<void> {
    if (isTauriRuntime()) {
      const win = getCurrentWindow();
      try {
        await win.close();
        return;
      } catch {
        try {
          await win.destroy();
          return;
        } catch {
          // fallback
        }
      }
    }
    if (typeof window !== "undefined") {
      window.close();
    }
  },

  async subscribeTelemetry(cb: (frame: TelemetryFrame) => void): Promise<() => void> {
    if (isTauriRuntime()) {
      return listen<TelemetryFrame>(IPC_EVENTS.TELEMETRY, (event) => {
        if (event.payload) cb(event.payload);
      });
    }
    return mockEngine.onTelemetry(cb);
  },

  async subscribeInterceptDownload(
    cb: (payload: ExtensionInterceptPayload) => void
  ): Promise<() => void> {
    if (isTauriRuntime()) {
      return listen<ExtensionInterceptPayload>(IPC_EVENTS.INTERCEPT_DOWNLOAD, (event) => {
        if (event.payload) cb(event.payload);
      });
    }
    return () => {};
  },

  async subscribeClipboardUrl(cb: (url: string) => void): Promise<() => void> {
    if (isTauriRuntime()) {
      return listen<string | { url?: string }>(IPC_EVENTS.CLIPBOARD_URL, (event) => {
        const raw = event.payload;
        const url = typeof raw === "string" ? raw : raw?.url;
        if (url) cb(url);
      });
    }
    return () => {};
  },

  async subscribePowerCountdown(
    cb: (state: NormalizedPowerCountdown) => void
  ): Promise<() => void> {
    if (isTauriRuntime()) {
      return listen<
        | number
        | {
            remainingSeconds?: number;
            secondsRemaining?: number;
            seconds?: number;
            action?: PostQueueAction;
            cancelled?: boolean;
          }
      >(IPC_EVENTS.POWER_COUNTDOWN, (event) => {
        const raw = event.payload;
        if (typeof raw === "number") {
          cb({
            active: raw > 0,
            seconds: Math.max(0, raw),
            action: "shutdown",
          });
        } else if (raw && typeof raw === "object") {
          const secs =
            raw.remainingSeconds ?? raw.secondsRemaining ?? raw.seconds ?? 60;
          const active = !raw.cancelled && secs > 0;
          cb({
            active,
            seconds: Math.max(0, secs),
            action: raw.action ?? "shutdown",
          });
        }
      });
    }
    return mockEngine.onPowerCountdown(cb);
  },

  async subscribeTaskCompleted(
    cb: (info: { taskId: string; fileName?: string }) => void
  ): Promise<() => void> {
    if (isTauriRuntime()) {
      return listen<
        string | { id?: string; taskId?: string; fileName?: string }
      >(IPC_EVENTS.TASK_COMPLETED, (event) => {
        const raw = event.payload;
        if (typeof raw === "string") {
          cb({ taskId: raw });
        } else if (raw && typeof raw === "object") {
          const taskId = raw.taskId ?? raw.id;
          if (taskId) cb({ taskId, fileName: raw.fileName });
        }
      });
    }
    return mockEngine.onTaskCompleted(cb);
  },

  async subscribeSettingsChanged(
    cb: (settings: AppSettings) => void
  ): Promise<() => void> {
    if (isTauriRuntime()) {
      return listen<AppSettings>(IPC_EVENTS.SETTINGS_CHANGED, (event) => {
        if (event.payload) cb(event.payload);
      });
    }
    return () => {};
  },

  async subscribeQueueCompleted(
    cb: (payload: QueueCompletedPayload) => void
  ): Promise<() => void> {
    if (isTauriRuntime()) {
      return listen<QueueCompletedPayload>(IPC_EVENTS.QUEUE_COMPLETED, (event) => {
        if (event.payload) cb(event.payload);
      });
    }
    return () => {};
  },

  async checkForUpdate(manual = true): Promise<UpdateInfo> {
    if (isTauriRuntime()) {
      return invoke<UpdateInfo>(IPC_COMMANDS.CHECK_FOR_UPDATE, { manual });
    }
    // Browser preview simulation
    await new Promise((r) => setTimeout(r, 320));
    const currentVersion =
      typeof __APP_VERSION__ !== "undefined" ? __APP_VERSION__ : "4.2.0";
    const latestVersion = currentVersion;
    const isSkipped =
      !manual && mockEngine.settings.skippedUpdateVersion === latestVersion;
    return {
      available: !isSkipped,
      currentVersion,
      latestVersion,
      releaseNotes:
        `### Điểm mới trong v${latestVersion}\n- Tự động thông báo & nâng cấp 1-chạm kèm xác thực chữ ký Ed25519.\n- Tự động gom single-stream, đồng hồ tốc độ 60s trực tiếp & tối ưu Dynamic Split 32-luồng.\n- Giao diện Ocean Cobalt Studio tương phản WCAG AA trên cả Dark & Light Mode.`,
      publishedAt: "2026-12-26",
      releaseUrl: `https://github.com/pqminh-4/MinDownloader/releases/tag/v${latestVersion}`,
      checkedAtMs: Date.now(),
    };
  },

  async installAvailableUpdate(): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.INSTALL_AVAILABLE_UPDATE);
      return;
    }
    // Realistic browser preview simulation of download -> verify -> pause -> install
    const total = 6_082_560;
    const steps: Array<[UpdateProgressEvent, number]> = [
      [
        {
          stage: "downloading",
          downloadedBytes: Math.round(total * 0.22),
          totalBytes: total,
          percent: 22,
          speedBps: 14_800_000,
          message: null,
        },
        360,
      ],
      [
        {
          stage: "downloading",
          downloadedBytes: Math.round(total * 0.58),
          totalBytes: total,
          percent: 58,
          speedBps: 18_400_000,
          message: null,
        },
        420,
      ],
      [
        {
          stage: "downloading",
          downloadedBytes: total,
          totalBytes: total,
          percent: 100,
          speedBps: 16_900_000,
          message: null,
        },
        280,
      ],
      [
        {
          stage: "verifying",
          downloadedBytes: total,
          totalBytes: total,
          percent: 100,
          speedBps: 0,
          message: null,
        },
        420,
      ],
      [
        {
          stage: "pausing_tasks",
          downloadedBytes: total,
          totalBytes: total,
          percent: 100,
          speedBps: 0,
          message: null,
        },
        340,
      ],
      [
        {
          stage: "installing",
          downloadedBytes: total,
          totalBytes: total,
          percent: 100,
          speedBps: 0,
          message: null,
        },
        450,
      ],
    ];
    for (const [ev, delay] of steps) {
      mockEngine.emitMockUpdateProgress(ev);
      await new Promise((r) => setTimeout(r, delay));
    }
  },

  async skipUpdateVersion(version: string): Promise<AppSettings> {
    if (isTauriRuntime()) {
      return invoke<AppSettings>(IPC_COMMANDS.SKIP_UPDATE_VERSION, { version });
    }
    mockEngine.settings = {
      ...mockEngine.settings,
      skippedUpdateVersion: version || null,
    };
    persistMockSettings(mockEngine.settings);
    return mockEngine.settings;
  },

  async openReleasePage(url?: string): Promise<void> {
    const fallback = "https://github.com/pqminh-4/MinDownloader/releases/latest";
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.OPEN_RELEASE_PAGE, { url: url ?? fallback });
      return;
    }
    if (typeof window !== "undefined") {
      window.open(url ?? fallback, "_blank", "noopener,noreferrer");
    }
  },

  async subscribeUpdateAvailable(
    cb: (info: UpdateInfo) => void
  ): Promise<() => void> {
    if (isTauriRuntime()) {
      return listen<UpdateInfo>(IPC_EVENTS.UPDATE_AVAILABLE, (event) => {
        if (event.payload) cb(event.payload);
      });
    }
    return () => {};
  },

  async subscribeUpdateProgress(
    cb: (ev: UpdateProgressEvent) => void
  ): Promise<() => void> {
    if (isTauriRuntime()) {
      return listen<UpdateProgressEvent>(IPC_EVENTS.UPDATE_PROGRESS, (event) => {
        if (event.payload) cb(event.payload);
      });
    }
    return mockEngine.onUpdateProgress(cb);
  },

  async subscribeCheckUpdateRequested(cb: () => void): Promise<() => void> {
    if (isTauriRuntime()) {
      return listen<boolean>(IPC_EVENTS.CHECK_UPDATE_REQUESTED, () => {
        cb();
      });
    }
    return () => {};
  },

  async subscribeFocusTask(cb: (taskId: string) => void): Promise<() => void> {
    if (isTauriRuntime()) {
      return listen<string>(IPC_EVENTS.FOCUS_TASK, (event) => {
        if (typeof event.payload === "string" && event.payload) {
          cb(event.payload);
        }
      });
    }
    return () => {};
  },

  async pickDirectory(
    defaultPath?: string | null,
    title?: string
  ): Promise<string | null> {
    if (!isTauriRuntime()) {
      return null;
    }
    const cleanDefault = defaultPath?.trim() || undefined;
    const picked = await openDialog({
      directory: true,
      multiple: false,
      defaultPath: cleanDefault,
      title,
    });
    if (typeof picked === "string" && picked.trim().length > 0) {
      return picked.trim();
    }
    return null;
  },

  async pickFile(opts?: {
    defaultPath?: string | null;
    title?: string;
    filters?: { name: string; extensions: string[] }[];
  }): Promise<string | null> {
    if (!isTauriRuntime()) {
      return null;
    }
    const picked = await openDialog({
      directory: false,
      multiple: false,
      defaultPath: opts?.defaultPath?.trim() || undefined,
      title: opts?.title,
      filters: opts?.filters,
    });
    if (typeof picked === "string" && picked.trim().length > 0) {
      return picked.trim();
    }
    return null;
  },

  async pickSaveFile(opts?: {
    defaultPath?: string | null;
    title?: string;
    filters?: { name: string; extensions: string[] }[];
  }): Promise<string | null> {
    if (!isTauriRuntime()) {
      return null;
    }
    const picked = await saveDialog({
      defaultPath: opts?.defaultPath?.trim() || undefined,
      title: opts?.title,
      filters: opts?.filters,
    });
    if (typeof picked === "string" && picked.trim().length > 0) {
      return picked.trim();
    }
    return null;
  },

  async getNativeMessagingStatus(): Promise<NativeMessagingStatus> {
    if (isTauriRuntime()) {
      return invoke<NativeMessagingStatus>(
        IPC_COMMANDS.GET_NATIVE_MESSAGING_STATUS
      );
    }
    return {
      registered: false,
      hostName: "com.minstudio.mindownloader",
      chromiumManifestPath: null,
      firefoxManifestPath: null,
      allowedChromiumOrigins: [],
      error: null,
    };
  },

  async registerNativeMessagingHost(
    extraChromiumExtensionId?: string | null
  ): Promise<NativeMessagingStatus> {
    if (isTauriRuntime()) {
      return invoke<NativeMessagingStatus>(
        IPC_COMMANDS.REGISTER_NATIVE_MESSAGING_HOST,
        { extraChromiumExtensionId: extraChromiumExtensionId?.trim() || null }
      );
    }
    return {
      registered: true,
      hostName: "com.minstudio.mindownloader",
      chromiumManifestPath: "%APPDATA%\\MinDownloader\\native-messaging\\com.minstudio.mindownloader.chromium.json",
      firefoxManifestPath: "%APPDATA%\\MinDownloader\\native-messaging\\com.minstudio.mindownloader.firefox.json",
      allowedChromiumOrigins: extraChromiumExtensionId?.trim()
        ? [`chrome-extension://${extraChromiumExtensionId.trim()}/`]
        : [],
      error: null,
    };
  },

  async approveExtensionPairing(requestId: string): Promise<boolean> {
    if (isTauriRuntime()) {
      return invoke<boolean>(IPC_COMMANDS.APPROVE_EXTENSION_PAIRING, {
        requestId,
      });
    }
    return true;
  },

  async rejectExtensionPairing(requestId: string): Promise<void> {
    if (isTauriRuntime()) {
      await invoke<void>(IPC_COMMANDS.REJECT_EXTENSION_PAIRING, { requestId });
    }
  },

  async subscribeExtensionPairRequest(
    cb: (payload: ExtensionPairRequestPayload) => void
  ): Promise<() => void> {
    if (isTauriRuntime()) {
      return listen<ExtensionPairRequestPayload>(
        IPC_EVENTS.EXTENSION_PAIR_REQUEST,
        (event) => {
          if (event.payload) cb(event.payload);
        }
      );
    }
    return () => {};
  },

  async consumePendingMainEvents(): Promise<PendingMainEventsPayload> {
    if (isTauriRuntime()) {
      return invoke<PendingMainEventsPayload>(
        IPC_COMMANDS.CONSUME_PENDING_MAIN_EVENTS
      );
    }
    return {
      focusTaskId: null,
      checkUpdateRequested: false,
      clipboardUrl: null,
      interceptPayload: null,
      extensionPairRequest: null,
      powerCountdown: null,
      updateAvailable: null,
    };
  },
};
