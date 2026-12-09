import type {
  DownloadTaskSnapshot,
  SegmentSnapshot,
  TaskStatus,
} from "../types/ipc";

/**
 * Fast equality check for two segment arrays so unchanged completed/paused tasks
 * keep exact object identity across high-frequency 140ms telemetry frames.
 */
export function areSegmentsEqual(
  a: SegmentSnapshot[],
  b: SegmentSnapshot[]
): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const sa = a[i];
    const sb = b[i];
    if (
      sa.index !== sb.index ||
      sa.startByte !== sb.startByte ||
      sa.currentByte !== sb.currentByte ||
      sa.endByte !== sb.endByte ||
      sa.speedBps !== sb.speedBps ||
      sa.state !== sb.state ||
      sa.wasSplit !== sb.wasSplit
    ) {
      return false;
    }
  }
  return true;
}

/**
 * Compares live telemetry & display fields of two DownloadTaskSnapshots.
 * Returning true preserves the previous snapshot reference to avoid unnecessary
 * React re-renders in memoized DownloadRow components.
 */
export function isTaskSnapshotEqual(
  prev: DownloadTaskSnapshot | undefined,
  next: DownloadTaskSnapshot
): boolean {
  if (!prev) return false;
  if (prev === next) return true;
  if (
    prev.id !== next.id ||
    prev.status !== next.status ||
    prev.downloadedBytes !== next.downloadedBytes ||
    prev.totalBytes !== next.totalBytes ||
    prev.speedBps !== next.speedBps ||
    prev.etaSeconds !== next.etaSeconds ||
    prev.activeConnections !== next.activeConnections ||
    prev.maxConnections !== next.maxConnections ||
    prev.fileName !== next.fileName ||
    prev.category !== next.category ||
    prev.queueId !== next.queueId ||
    prev.saveDir !== next.saveDir ||
    prev.url !== next.url ||
    prev.resumable !== next.resumable ||
    prev.speedLimitBps !== next.speedLimitBps ||
    prev.errorMessage !== next.errorMessage ||
    prev.checksumAlgo !== next.checksumAlgo ||
    prev.expectedChecksum !== next.expectedChecksum ||
    prev.computedChecksum !== next.computedChecksum ||
    prev.checksumVerified !== next.checksumVerified ||
    prev.completedAtMs !== next.completedAtMs ||
    prev.isMediaStream !== next.isMediaStream
  ) {
    return false;
  }
  return areSegmentsEqual(prev.segments, next.segments);
}

export interface ReconciledTasksResult {
  tasks: DownloadTaskSnapshot[];
  tasksById: Record<string, DownloadTaskSnapshot>;
  taskIds: string[];
  orderChanged: boolean;
  anyTaskChanged: boolean;
}

/**
 * Reconciles incoming telemetry task list against the previous normalized map using
 * structural sharing. Unchanged tasks keep identical references; unchanged order keeps
 * the previous taskIds array reference.
 */
export function reconcileTasksWithSharing(
  prevTasks: DownloadTaskSnapshot[],
  prevById: Record<string, DownloadTaskSnapshot>,
  prevIds: string[],
  incoming: DownloadTaskSnapshot[]
): ReconciledTasksResult {
  const nextById: Record<string, DownloadTaskSnapshot> = {};
  const nextTasks: DownloadTaskSnapshot[] = new Array(incoming.length);
  const nextIds: string[] = new Array(incoming.length);

  let anyTaskChanged = incoming.length !== prevTasks.length;
  let orderChanged = incoming.length !== prevIds.length;

  for (let i = 0; i < incoming.length; i++) {
    const inc = incoming[i];
    const prev = prevById[inc.id];
    const same = isTaskSnapshotEqual(prev, inc);
    const chosen = same && prev ? prev : inc;

    nextTasks[i] = chosen;
    nextById[inc.id] = chosen;
    nextIds[i] = inc.id;

    if (!same) {
      anyTaskChanged = true;
    }
    if (!orderChanged && prevIds[i] !== inc.id) {
      orderChanged = true;
    }
  }

  if (!anyTaskChanged && !orderChanged) {
    return {
      tasks: prevTasks,
      tasksById: prevById,
      taskIds: prevIds,
      orderChanged: false,
      anyTaskChanged: false,
    };
  }

  return {
    tasks: nextTasks,
    tasksById: nextById,
    taskIds: orderChanged ? nextIds : prevIds,
    orderChanged,
    anyTaskChanged,
  };
}

export interface ProgressVisualState {
  ratio: number; // clamped 0..1
  percent: number; // clamped 0..100
  indeterminate: boolean;
}

/**
 * Resolves exact GPU scaleX ratio (0..1) and indeterminate flag for LiquidProgressBar.
 */
export function computeProgressVisualState(
  downloadedBytes: number,
  totalBytes: number | null | undefined,
  status: TaskStatus
): ProgressVisualState {
  if (status === "completed") {
    return { ratio: 1, percent: 100, indeterminate: false };
  }

  const isPostOrProbe =
    status === "probing" ||
    status === "merging_media" ||
    status === "verifying_checksum";

  if (!totalBytes || totalBytes <= 0 || !Number.isFinite(downloadedBytes)) {
    const indeterminate = isPostOrProbe || status === "downloading";
    return { ratio: 0, percent: 0, indeterminate };
  }

  const rawRatio = Math.max(0, Math.min(1, downloadedBytes / totalBytes));
  return {
    ratio: rawRatio,
    percent: rawRatio * 100,
    indeterminate: isPostOrProbe,
  };
}

export interface SegmentHitResult {
  segment: SegmentSnapshot;
  percent: number;
  downloadedBytes: number;
  lengthBytes: number;
  centerXRatio: number;
}

/**
 * Pure hit-test geometry helper for SegmentCanvas pointer hover tooltips.
 * Maps a normalized X coordinate [0..1] across proportional byte ranges.
 */
export function hitTestSegmentAtX(
  segments: SegmentSnapshot[],
  totalBytes: number | null | undefined,
  normalizedX: number
): SegmentHitResult | null {
  if (!segments || segments.length === 0) return null;
  const clampedX = Math.max(0, Math.min(1, normalizedX));
  const effectiveTotal =
    totalBytes && totalBytes > 0
      ? totalBytes
      : segments.reduce(
          (acc, s) => acc + Math.max(1, s.endByte - s.startByte + 1),
          0
        );
  if (effectiveTotal <= 0) return null;

  let cursor = 0;
  for (let i = 0; i < segments.length; i++) {
    const seg = segments[i];
    const lengthBytes = Math.max(1, seg.endByte - seg.startByte + 1);
    const widthRatio = lengthBytes / effectiveTotal;
    const endCursor = i === segments.length - 1 ? 1 : cursor + widthRatio;

    if (clampedX <= endCursor || i === segments.length - 1) {
      const downloadedBytes =
        seg.state === "completed"
          ? lengthBytes
          : Math.max(0, Math.min(lengthBytes, seg.currentByte - seg.startByte));
      const percent =
        seg.state === "completed"
          ? 100
          : Math.max(0, Math.min(100, (downloadedBytes / lengthBytes) * 100));
      return {
        segment: seg,
        percent,
        downloadedBytes,
        lengthBytes,
        centerXRatio: Math.max(0.06, Math.min(0.94, cursor + widthRatio / 2)),
      };
    }
    cursor = endCursor;
  }

  return null;
}
