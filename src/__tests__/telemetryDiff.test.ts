import { describe, expect, it } from "vitest";
import type { DownloadTaskSnapshot, SegmentSnapshot } from "../types/ipc";
import {
  computeProgressVisualState,
  hitTestSegmentAtX,
  isTaskSnapshotEqual,
  reconcileTasksWithSharing,
} from "../utils/telemetryDiff";
import { useStudioStore } from "../stores/useStudioStore";

function makeSegment(overrides: Partial<SegmentSnapshot> = {}): SegmentSnapshot {
  return {
    index: 0,
    startByte: 0,
    currentByte: 500,
    endByte: 999,
    speedBps: 100,
    state: "downloading",
    wasSplit: false,
    ...overrides,
  };
}

function makeTask(
  overrides: Partial<DownloadTaskSnapshot> = {}
): DownloadTaskSnapshot {
  return {
    id: "task-1",
    url: "https://cdn.example.com/archive.iso",
    finalUrl: null,
    fileName: "archive.iso",
    saveDir: "C:\\Downloads",
    category: "programs",
    totalBytes: 2000,
    downloadedBytes: 500,
    speedBps: 100,
    etaSeconds: 15,
    status: "downloading",
    resumable: true,
    maxConnections: 8,
    activeConnections: 2,
    queueId: null,
    speedLimitBps: null,
    etag: null,
    lastModified: null,
    referer: null,
    userAgent: null,
    checksumAlgo: null,
    expectedChecksum: null,
    computedChecksum: null,
    checksumVerified: null,
    isMediaStream: false,
    mediaFormatId: null,
    audioOnly: false,
    embedSubtitles: false,
    errorMessage: null,
    createdAtMs: 1000,
    completedAtMs: null,
    segments: [
      makeSegment({ index: 0, startByte: 0, currentByte: 500, endByte: 999 }),
      makeSegment({
        index: 1,
        startByte: 1000,
        currentByte: 1000,
        endByte: 1999,
        speedBps: 0,
        state: "idle",
      }),
    ],
    ...overrides,
  };
}

describe("Telemetry Structural Sharing, Progress Visual Math & Segment Hit-Testing", () => {
  it("preserves exact object references for unchanged tasks across telemetry ticks", () => {
    const activePrev = makeTask({ id: "t-active", downloadedBytes: 500 });
    const donePrev = makeTask({
      id: "t-done",
      status: "completed",
      downloadedBytes: 2000,
      speedBps: 0,
      activeConnections: 0,
      segments: [
        makeSegment({
          index: 0,
          startByte: 0,
          currentByte: 2000,
          endByte: 1999,
          speedBps: 0,
          state: "completed",
        }),
      ],
    });

    const prevTasks = [activePrev, donePrev];
    const prevById = { "t-active": activePrev, "t-done": donePrev };
    const prevIds = ["t-active", "t-done"];

    // Clone incoming frame where only t-active progressed
    const incomingActive = makeTask({
      id: "t-active",
      downloadedBytes: 750,
      segments: [
        makeSegment({ index: 0, startByte: 0, currentByte: 750, endByte: 999 }),
        makeSegment({
          index: 1,
          startByte: 1000,
          currentByte: 1000,
          endByte: 1999,
          speedBps: 0,
          state: "idle",
        }),
      ],
    });
    const incomingDoneClone = makeTask({
      id: "t-done",
      status: "completed",
      downloadedBytes: 2000,
      speedBps: 0,
      activeConnections: 0,
      segments: [
        makeSegment({
          index: 0,
          startByte: 0,
          currentByte: 2000,
          endByte: 1999,
          speedBps: 0,
          state: "completed",
        }),
      ],
    });

    const res = reconcileTasksWithSharing(prevTasks, prevById, prevIds, [
      incomingActive,
      incomingDoneClone,
    ]);

    expect(res.anyTaskChanged).toBe(true);
    expect(res.orderChanged).toBe(false);
    expect(res.taskIds).toBe(prevIds); // exact same array reference!
    expect(res.tasksById["t-done"]).toBe(donePrev); // completed task kept reference!
    expect(res.tasksById["t-active"]).toBe(incomingActive);
  });

  it("returns exact previous collections when nothing changed at all", () => {
    const t1 = makeTask({ id: "a", status: "paused", speedBps: 0 });
    const prevTasks = [t1];
    const prevById = { a: t1 };
    const prevIds = ["a"];
    const cloned = makeTask({ id: "a", status: "paused", speedBps: 0 });

    expect(isTaskSnapshotEqual(t1, cloned)).toBe(true);
    const res = reconcileTasksWithSharing(prevTasks, prevById, prevIds, [cloned]);
    expect(res.anyTaskChanged).toBe(false);
    expect(res.orderChanged).toBe(false);
    expect(res.tasks).toBe(prevTasks);
    expect(res.tasksById).toBe(prevById);
    expect(res.taskIds).toBe(prevIds);
  });

  it("computes clamped GPU scaleX ratios and indeterminate states accurately", () => {
    expect(computeProgressVisualState(500, 2000, "downloading")).toEqual({
      ratio: 0.25,
      percent: 25,
      indeterminate: false,
    });

    expect(computeProgressVisualState(0, null, "downloading")).toEqual({
      ratio: 0,
      percent: 0,
      indeterminate: true,
    });

    expect(computeProgressVisualState(100, 1000, "merging_media")).toEqual({
      ratio: 0.1,
      percent: 10,
      indeterminate: true,
    });

    expect(computeProgressVisualState(0, null, "completed")).toEqual({
      ratio: 1,
      percent: 100,
      indeterminate: false,
    });

    expect(computeProgressVisualState(9999, 1000, "downloading")).toEqual({
      ratio: 1,
      percent: 100,
      indeterminate: false,
    });
  });

  it("hit-tests proportional multi-segment coordinates accurately for SegmentCanvas tooltips", () => {
    const segments: SegmentSnapshot[] = [
      makeSegment({
        index: 0,
        startByte: 0,
        currentByte: 250,
        endByte: 249,
        state: "completed",
      }), // 25% width
      makeSegment({
        index: 1,
        startByte: 250,
        currentByte: 625,
        endByte: 999,
        state: "downloading",
        wasSplit: true,
      }), // 75% width, 50% done
    ];

    const hitFirst = hitTestSegmentAtX(segments, 1000, 0.1);
    expect(hitFirst?.segment.index).toBe(0);
    expect(hitFirst?.percent).toBe(100);

    const hitSecond = hitTestSegmentAtX(segments, 1000, 0.6);
    expect(hitSecond?.segment.index).toBe(1);
    expect(hitSecond?.segment.wasSplit).toBe(true);
    expect(hitSecond?.percent).toBeCloseTo(50, 1);

    expect(hitTestSegmentAtX([], 1000, 0.5)).toBeNull();
  });

  it("skips store notification completely on idle no-op telemetry frames", () => {
    const idleTask = makeTask({
      id: "idle-1",
      status: "completed",
      downloadedBytes: 2000,
      speedBps: 0,
      activeConnections: 0,
      segments: [],
    });

    useStudioStore.setState({
      tasks: [idleTask],
      tasksById: { "idle-1": idleTask },
      taskIds: ["idle-1"],
      totalDownloadSpeedBps: 0,
      activeTaskCount: 0,
      activeConnectionsCount: 0,
      speedHistory: Array.from({ length: 60 }, () => 0),
      taskLogs: {},
    });

    let notifyCount = 0;
    const unsub = useStudioStore.subscribe(() => {
      notifyCount += 1;
    });

    try {
      useStudioStore.getState().applyTelemetryFrame({
        timestampMs: Date.now() + 2000,
        totalDownloadSpeedBps: 0,
        activeTaskCount: 0,
        tasks: [
          makeTask({
            id: "idle-1",
            status: "completed",
            downloadedBytes: 2000,
            speedBps: 0,
            activeConnections: 0,
            segments: [],
          }),
        ],
        recentLogs: {},
      });

      expect(notifyCount).toBe(0);
    } finally {
      unsub();
    }
  });
});
