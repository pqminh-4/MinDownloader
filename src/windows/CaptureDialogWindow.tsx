import React, { Suspense, lazy, useEffect, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import { Loader2, X } from "lucide-react";
import type {
  CaptureSessionSnapshot,
  DownloadTaskSnapshot,
} from "../types/ipc";
import { WindowControls } from "../components/ui/WindowControls";
import { useI18n } from "../hooks/useI18n";
import { isTauriRuntime, tauriClient } from "../services/tauriClient";
import { useStudioStore } from "../stores/useStudioStore";

const AddDownloadFormContent = lazy(() =>
  import("../components/download/AddDownloadFormContent").then((m) => ({
    default: m.AddDownloadFormContent,
  }))
);
const MediaGrabberContent = lazy(() =>
  import("../components/download/MediaGrabberContent").then((m) => ({
    default: m.MediaGrabberContent,
  }))
);
const PopupTransferWindow = lazy(() =>
  import("./PopupTransferWindow").then((m) => ({
    default: m.PopupTransferWindow,
  }))
);

export const CaptureDialogWindow: React.FC<{ captureId: string | null }> = ({
  captureId,
}) => {
  const { t } = useI18n();
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const applyTelemetryFrame = useStudioStore((s) => s.applyTelemetryFrame);

  const [loading, setLoading] = useState(true);
  const [session, setSession] = useState<CaptureSessionSnapshot | null>(null);
  const [mode, setMode] = useState<"direct" | "media">("direct");
  const [overrideUrl, setOverrideUrl] = useState<string | null>(null);
  const [promotedTask, setPromotedTask] = useState<DownloadTaskSnapshot | null>(
    null
  );

  // Load pending capture session (including cookies/headers) strictly from Rust memory
  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setPromotedTask(null);
    setOverrideUrl(null);

    if (!captureId) {
      setSession(null);
      setLoading(false);
      return;
    }

    void tauriClient
      .getCaptureSession(captureId)
      .then((loaded) => {
        if (cancelled) return;
        setSession(loaded);
        setMode(loaded?.payload.isMediaStream ? "media" : "direct");
        setLoading(false);
      })
      .catch(() => {
        if (cancelled) return;
        setSession(null);
        setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [captureId]);

  const handleCancel = async () => {
    if (session?.captureId) {
      await tauriClient.dismissCaptureSession(session.captureId).catch(() => {});
    }
    await tauriClient.closeCurrentWindow();
  };

  // Allow dismissing confirmation window cleanly via Escape key
  useEffect(() => {
    if (promotedTask) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        void handleCancel();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [promotedTask, session?.captureId]);

  const resizeForMode = async (nextMode: "direct" | "media") => {
    if (!isTauriRuntime()) return;
    try {
      const win = getCurrentWindow();
      if (nextMode === "media") {
        await win.setSize(new LogicalSize(900, 660));
      } else {
        await win.setSize(new LogicalSize(640, 540));
      }
    } catch {
      // Ignore resize failures on unsupported WMs
    }
  };

  const handleSwitchMode = (nextMode: "direct" | "media", currentUrl: string) => {
    if (currentUrl.trim()) {
      setOverrideUrl(currentUrl.trim());
    }
    setMode(nextMode);
    void resizeForMode(nextMode);
  };

  const handleDirectTaskCreated = async (
    created: DownloadTaskSnapshot,
    submitMode: "now" | "queue" | "later"
  ) => {
    await refreshTasksAndQueues();
    if (submitMode === "now" && session) {
      await tauriClient
        .promoteCaptureToTransfer(session.captureId, created.id)
        .catch(() => {});
      setPromotedTask(created);
      return;
    }
    if (session?.captureId) {
      await tauriClient.dismissCaptureSession(session.captureId).catch(() => {});
    }
    await tauriClient.closeCurrentWindow();
  };

  const handleMediaTaskCreated = async (
    created: DownloadTaskSnapshot,
    enqueueOnly: boolean
  ) => {
    await refreshTasksAndQueues();
    if (!enqueueOnly && session) {
      await tauriClient
        .promoteCaptureToTransfer(session.captureId, created.id)
        .catch(() => {});
      setPromotedTask(created);
      return;
    }
    if (session?.captureId) {
      await tauriClient.dismissCaptureSession(session.captureId).catch(() => {});
    }
    await tauriClient.closeCurrentWindow();
  };

  // Subscribe to telemetry ONLY after this dialog promotes into an active transfer window
  useEffect(() => {
    if (!promotedTask) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;

    void tauriClient
      .subscribeTelemetry((frame) => {
        applyTelemetryFrame(frame, { trackedTaskId: promotedTask.id });
      })
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      })
      .catch(() => {});

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [promotedTask, applyTelemetryFrame]);

  // Phase 2: Seamless 0ms in-place morph into the dedicated Per-File Transfer Progress Window
  if (promotedTask) {
    return (
      <motion.div
        key={`transfer-${promotedTask.id}`}
        initial={{ opacity: 0.72, scale: 0.99 }}
        animate={{ opacity: 1, scale: 1 }}
        transition={{ duration: 0.16, ease: "easeOut" }}
        className="h-screen w-screen overflow-hidden"
      >
        <Suspense fallback={null}>
          <PopupTransferWindow
            taskId={promotedTask.id}
            initialTask={promotedTask}
          />
        </Suspense>
      </motion.div>
    );
  }

  if (loading) {
    return (
      <div className="h-screen w-screen aurora-shell-bg text-fg flex flex-col overflow-hidden text-xs relative border border-hairline">
        <div
          data-tauri-drag-region
          className="relative z-20 px-4 py-2.5 glass-topbar flex items-center justify-between gap-2"
        >
          <span
            data-tauri-drag-region
            className="font-semibold text-fg tracking-tight"
          >
            Min Downloader
          </span>
          <WindowControls compact hideMaximize />
        </div>
        <div className="relative z-10 flex-1 flex flex-col items-center justify-center gap-3 p-6 text-fg-muted">
          <Loader2 className="w-6 h-6 text-cobalt-hover animate-spin" />
          <span>{t.captureDialog.loadingSession}</span>
        </div>
      </div>
    );
  }

  if (!session) {
    return (
      <div className="h-screen w-screen aurora-shell-bg text-fg flex flex-col overflow-hidden text-xs relative border border-hairline">
        <div
          data-tauri-drag-region
          className="relative z-20 px-4 py-2.5 glass-topbar flex items-center justify-between gap-2"
        >
          <span
            data-tauri-drag-region
            className="font-semibold text-fg tracking-tight"
          >
            Min Downloader
          </span>
          <WindowControls compact hideMaximize />
        </div>
        <div className="relative z-10 flex-1 flex flex-col items-center justify-center gap-3 p-6 text-fg-muted text-center">
          <span>{t.captureDialog.expiredSession}</span>
          <button
            type="button"
            onClick={() => void tauriClient.closeCurrentWindow()}
            className="px-3.5 py-1.5 rounded-lg glass-card-interactive text-fg flex items-center gap-1.5 cursor-pointer"
          >
            <X className="w-3.5 h-3.5" />
            <span>{t.transferPopup.closeWindow}</span>
          </button>
        </div>
      </div>
    );
  }

  const effectiveUrl = overrideUrl ?? session.payload.url;

  return (
    <div className="h-screen w-screen aurora-shell-bg text-fg flex flex-col overflow-hidden text-xs relative border border-hairline">
      <div className="relative z-10 flex-1 flex flex-col min-h-0">
        <AnimatePresence mode="wait" initial={false}>
          {mode === "media" ? (
            <motion.div
              key="capture-media"
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              transition={{ duration: 0.14 }}
              className="flex-1 flex flex-col min-h-0"
            >
              <Suspense fallback={null}>
                <MediaGrabberContent
                  active
                  variant="window"
                  initialUrl={effectiveUrl}
                  interceptPayload={session.payload}
                  source={session.source}
                  onCancel={() => void handleCancel()}
                  onTaskCreated={handleMediaTaskCreated}
                  onSwitchToDirect={(curUrl) => handleSwitchMode("direct", curUrl)}
                />
              </Suspense>
            </motion.div>
          ) : (
            <motion.div
              key="capture-direct"
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              transition={{ duration: 0.14 }}
              className="flex-1 flex flex-col min-h-0"
            >
              <Suspense fallback={null}>
                <AddDownloadFormContent
                  active
                  variant="window"
                  initialUrl={effectiveUrl}
                  interceptPayload={session.payload}
                  source={session.source}
                  initialError={session.initialError ?? null}
                  onCancel={() => void handleCancel()}
                  onTaskCreated={handleDirectTaskCreated}
                  onSwitchToMedia={(curUrl) => handleSwitchMode("media", curUrl)}
                />
              </Suspense>
            </motion.div>
          )}
        </AnimatePresence>
      </div>
    </div>
  );
};
