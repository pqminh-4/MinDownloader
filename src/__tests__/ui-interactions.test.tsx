// @vitest-environment jsdom

import React, { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ChecksumPanel } from "../components/ChecksumPanel";
import { DownloadTable } from "../components/DownloadTable";
import { GlassModal } from "../components/ui/GlassModal";
import { createInitialMockQueues, createInitialMockTasks } from "../services/mockData";
import { useStudioStore } from "../stores/useStudioStore";
import { formatIpcError, localizeDefaultQueueName } from "../utils/formatters";

// Tell React 19 this environment supports act()
(globalThis as unknown as { IS_REACT_ACT_ENVIRONMENT: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

function createContainer(): { container: HTMLDivElement; root: Root } {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const root = createRoot(container);
  return { container, root };
}

describe("UI Interactions, Accessibility & Regression Suite", () => {
  let activeCleanup: (() => void) | null = null;

  beforeEach(() => {
    useStudioStore.setState({
      tasks: [],
      tasksById: {},
      taskIds: [],
      queues: [],
      selectedTaskId: null,
      checkedTaskIds: [],
      activeCategory: "all",
      activeQueueFilter: null,
      searchQuery: "",
      activeTaskCount: 0,
      checkingUpdate: false,
      updateProgress: null,
      updateModalOpen: false,
    });
  });

  afterEach(() => {
    if (activeCleanup) {
      activeCleanup();
      activeCleanup = null;
    }
    document.body.innerHTML = "";
  });

  it("traps Tab/Shift+Tab focus inside GlassModal, handles Escape, and restores focus on close", () => {
    const trigger = document.createElement("button");
    trigger.textContent = "Open Dialog";
    document.body.appendChild(trigger);
    trigger.focus();
    expect(document.activeElement).toBe(trigger);

    const onClose = vi.fn();
    const { container, root } = createContainer();
    activeCleanup = () => {
      act(() => root.unmount());
      container.remove();
    };

    const renderModal = (open: boolean) => {
      act(() => {
        root.render(
          <GlassModal open={open} onClose={onClose}>
            <button type="button" id="first-btn">
              First
            </button>
            <button type="button" id="last-btn">
              Last
            </button>
          </GlassModal>
        );
      });
    };

    renderModal(true);

    const dialog = container.querySelector('[role="dialog"]') as HTMLElement | null;
    expect(dialog).not.toBeNull();

    const firstBtn = container.querySelector("#first-btn") as HTMLButtonElement;
    const lastBtn = container.querySelector("#last-btn") as HTMLButtonElement;
    expect(firstBtn).not.toBeNull();
    expect(lastBtn).not.toBeNull();

    // Tab at last focusable element wraps around to first focusable element inside dialog
    lastBtn.focus();
    act(() => {
      window.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Tab", bubbles: true, cancelable: true })
      );
    });
    expect(document.activeElement).toBe(firstBtn);

    // Shift+Tab at first focusable element wraps back to last focusable element
    firstBtn.focus();
    act(() => {
      window.dispatchEvent(
        new KeyboardEvent("keydown", {
          key: "Tab",
          shiftKey: true,
          bubbles: true,
          cancelable: true,
        })
      );
    });
    expect(document.activeElement).toBe(lastBtn);

    // Escape closes modal
    act(() => {
      window.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })
      );
    });
    expect(onClose).toHaveBeenCalledTimes(1);

    // Unmounting/closing modal restores focus to the trigger element
    renderModal(false);
    expect(document.activeElement).toBe(trigger);
  });

  it("blocks closing UpdateModal while checkingUpdate or downloading/installing", () => {
    useStudioStore.setState({
      updateModalOpen: true,
      checkingUpdate: true,
      updateProgress: null,
    });
    useStudioStore.getState().closeUpdateModal();
    expect(useStudioStore.getState().updateModalOpen).toBe(true);

    useStudioStore.setState({
      updateModalOpen: true,
      checkingUpdate: false,
      updateProgress: {
        stage: "checking",
        downloadedBytes: 0,
        totalBytes: null,
        percent: 0,
        speedBps: 0,
        message: "Checking...",
      },
    });
    useStudioStore.getState().closeUpdateModal();
    expect(useStudioStore.getState().updateModalOpen).toBe(true);

    useStudioStore.setState({
      updateModalOpen: true,
      checkingUpdate: false,
      updateProgress: {
        stage: "error",
        downloadedBytes: 0,
        totalBytes: null,
        percent: 0,
        speedBps: 0,
        message: "Network error",
      },
    });
    useStudioStore.getState().closeUpdateModal();
    expect(useStudioStore.getState().updateModalOpen).toBe(false);
  });

  it("renders all 6 checksum algorithms in ChecksumPanel", () => {
    const sampleTask = createInitialMockTasks()[0];
    const { container, root } = createContainer();
    activeCleanup = () => {
      act(() => root.unmount());
      container.remove();
    };

    act(() => {
      root.render(<ChecksumPanel task={sampleTask} />);
    });

    const text = container.textContent ?? "";
    for (const label of ["CRC32", "MD5", "SHA-1", "SHA-256", "SHA-512", "BLAKE3"]) {
      expect(text).toContain(label);
    }
  });

  it("keeps Pause All enabled when a queue is running even if activeTaskCount is 0, and renders HLS / Media badge", () => {
    const tasks = createInitialMockTasks();
    const mediaTask = {
      ...tasks[0],
      id: "task-hls-demo",
      fileName: "Demo Stream.mp4",
      status: "queued" as const,
      isMediaStream: true,
      speedBps: 0,
      activeConnections: 0,
      segments: [
        {
          index: 0,
          startByte: 0,
          currentByte: 1024,
          endByte: 2048,
          speedBps: 0,
          state: "downloading" as const,
          wasSplit: true,
        },
      ],
    };
    const queues = createInitialMockQueues().map((q, idx) => ({
      ...q,
      isRunning: idx === 0,
    }));

    useStudioStore.setState({
      tasks: [mediaTask],
      tasksById: { [mediaTask.id]: mediaTask },
      taskIds: [mediaTask.id],
      queues,
      activeTaskCount: 0,
    });

    const { container, root } = createContainer();
    activeCleanup = () => {
      act(() => root.unmount());
      container.remove();
    };

    act(() => {
      root.render(<DownloadTable />);
    });

    // Badge must show "HLS / Media" rather than hardcoded "yt-dlp"
    expect(container.textContent).toContain("HLS / Media");
    expect(container.textContent).not.toContain("yt-dlp");

    // Pause All button must remain enabled because queue is running / task is queued
    const pauseAllBtn = Array.from(container.querySelectorAll("button")).find((btn) =>
      (btn.getAttribute("title") ?? "").includes("Tạm dừng tất cả")
    );
    expect(pauseAllBtn).toBeDefined();
    expect(pauseAllBtn!.disabled).toBe(false);
  });

  it("humanizes raw network/OS errors and localizes default queue names cleanly", () => {
    expect(formatIpcError("dns error: failed to lookup address", "fallback")).toContain(
      "DNS"
    );
    expect(formatIpcError("operation timed out", "fallback")).toContain("Timeout");
    expect(formatIpcError("HTTP 403 Forbidden", "fallback")).toContain("HTTP 401/403");
    expect(formatIpcError("os error 32: being used by another process", "fallback")).toContain(
      "đang được chương trình khác mở"
    );
    expect(formatIpcError("No space left on device (os error 112)", "fallback")).toContain(
      "dung lượng trống"
    );
    // Already localized Vietnamese error stays verbatim
    expect(formatIpcError("Tệp đã bị khóa bởi trình phát", "fallback")).toBe(
      "Tệp đã bị khóa bởi trình phát"
    );

    expect(localizeDefaultQueueName("Hàng đợi Chính", "en")).toBe("Main Queue");
    expect(localizeDefaultQueueName("Main Queue", "vi")).toBe("Hàng đợi Chính");
    expect(localizeDefaultQueueName("My Custom Queue", "en")).toBe("My Custom Queue");
  });
});
