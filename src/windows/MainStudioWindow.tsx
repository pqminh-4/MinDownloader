import React, { Suspense, lazy, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertOctagon,
  CheckCircle2,
  ClipboardCheck,
  Download,
  Film,
  Info,
  Link2,
  Sparkles,
  UploadCloud,
  X,
} from "lucide-react";
import { DownloadTable } from "../components/DownloadTable";
import { InspectorDrawer } from "../components/InspectorDrawer";
import { SmartSidebar } from "../components/SmartSidebar";
import { TopCommandBar } from "../components/TopCommandBar";
import { useI18n } from "../hooks/useI18n";
import { tauriClient } from "../services/tauriClient";
import { useStudioStore } from "../stores/useStudioStore";
import { filterTasks, formatIpcError } from "../utils/formatters";

const AddDownloadModal = lazy(() =>
  import("../components/modals/AddDownloadModal").then((m) => ({
    default: m.AddDownloadModal,
  }))
);
const BatchDownloadModal = lazy(() =>
  import("../components/modals/BatchDownloadModal").then((m) => ({
    default: m.BatchDownloadModal,
  }))
);
const DeleteConfirmModal = lazy(() =>
  import("../components/modals/DeleteConfirmModal").then((m) => ({
    default: m.DeleteConfirmModal,
  }))
);
const MediaGrabberModal = lazy(() =>
  import("../components/modals/MediaGrabberModal").then((m) => ({
    default: m.MediaGrabberModal,
  }))
);
const QueueSchedulerModal = lazy(() =>
  import("../components/modals/QueueSchedulerModal").then((m) => ({
    default: m.QueueSchedulerModal,
  }))
);
const SettingsModal = lazy(() =>
  import("../components/modals/SettingsModal").then((m) => ({
    default: m.SettingsModal,
  }))
);
const TaskPropertiesModal = lazy(() =>
  import("../components/modals/TaskPropertiesModal").then((m) => ({
    default: m.TaskPropertiesModal,
  }))
);
const UpdateModal = lazy(() =>
  import("../components/modals/UpdateModal").then((m) => ({
    default: m.UpdateModal,
  }))
);
const CommandPalette = lazy(() =>
  import("../components/ui/CommandPalette").then((m) => ({
    default: m.CommandPalette,
  }))
);

export const MainStudioWindow: React.FC = () => {
  const { t } = useI18n();

  const clipboardUrlBanner = useStudioStore((s) => s.clipboardUrlBanner);
  const setClipboardUrlBanner = useStudioStore((s) => s.setClipboardUrlBanner);
  const extensionPairRequest = useStudioStore((s) => s.extensionPairRequest);
  const setExtensionPairRequest = useStudioStore((s) => s.setExtensionPairRequest);
  const powerCountdown = useStudioStore((s) => s.powerCountdown);
  const setPowerCountdown = useStudioStore((s) => s.setPowerCountdown);
  const toasts = useStudioStore((s) => s.toasts);
  const dismissToast = useStudioStore((s) => s.dismissToast);
  const pushToast = useStudioStore((s) => s.pushToast);

  const openAddModal = useStudioStore((s) => s.openAddModal);
  const openMediaModal = useStudioStore((s) => s.openMediaModal);
  const openBatchModal = useStudioStore((s) => s.openBatchModal);
  const openQueueModal = useStudioStore((s) => s.openQueueModal);
  const openSettingsModal = useStudioStore((s) => s.openSettingsModal);
  const openDeleteModal = useStudioStore((s) => s.openDeleteModal);
  const toggleCommandPalette = useStudioStore((s) => s.toggleCommandPalette);
  const closeInspector = useStudioStore((s) => s.closeInspector);
  const selectTask = useStudioStore((s) => s.selectTask);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const updateInfo = useStudioStore((s) => s.updateInfo);
  const updateBannerDismissed = useStudioStore((s) => s.updateBannerDismissed);
  const dismissUpdateBanner = useStudioStore((s) => s.dismissUpdateBanner);
  const openUpdateModal = useStudioStore((s) => s.openUpdateModal);

  // Fine-grained modal open flags so heavy modals are only loaded & mounted on demand
  const addModalOpen = useStudioStore((s) => s.addModal.open);
  const mediaModalOpen = useStudioStore((s) => s.mediaModal.open);
  const batchModalOpen = useStudioStore((s) => s.batchModal.open);
  const queueModalOpen = useStudioStore((s) => s.queueModal.open);
  const settingsModalOpen = useStudioStore((s) => s.settingsModal.open);
  const deleteModalOpen = useStudioStore((s) => s.deleteModal.open);
  const propertiesModalOpen = useStudioStore((s) => s.propertiesModal.open);
  const updateModalOpen = useStudioStore((s) => s.updateModalOpen);
  const commandPaletteOpen = useStudioStore((s) => s.commandPaletteOpen);

  const [draggingUrl, setDraggingUrl] = useState(false);
  const dragDepthRef = useRef(0);

  // Global Precision Keyboard Shortcuts (Ctrl+K, Ctrl+N, Ctrl+M, Ctrl+B, Ctrl+Q, Ctrl+,, Space, Enter, Delete, Arrows, Esc) — P1-03
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const st = useStudioStore.getState();
      const anyModalOpen =
        st.addModal.open ||
        st.mediaModal.open ||
        st.batchModal.open ||
        st.queueModal.open ||
        st.settingsModal.open ||
        st.deleteModal.open ||
        st.propertiesModal.open ||
        st.commandPaletteOpen ||
        st.updateModalOpen;

      if (e.key === "Escape") {
        if (!anyModalOpen && st.inspectorOpen) {
          closeInspector();
        }
        return;
      }

      const target = e.target as HTMLElement | null;
      const isEditable =
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable);

      if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey) {
        const key = e.key.toLowerCase();
        if (key === "k") {
          e.preventDefault();
          toggleCommandPalette();
          return;
        }
        if (isEditable) return;

        if (key === "n") {
          e.preventDefault();
          openAddModal();
        } else if (key === "m") {
          e.preventDefault();
          openMediaModal();
        } else if (key === "b") {
          e.preventDefault();
          openBatchModal();
        } else if (key === "q") {
          e.preventDefault();
          openQueueModal();
        } else if (key === ",") {
          e.preventDefault();
          openSettingsModal("engine");
        }
        return;
      }

      if (anyModalOpen || isEditable || e.ctrlKey || e.metaKey || e.altKey) {
        return;
      }

      const isInteractiveBtn =
        target &&
        (target.tagName === "BUTTON" ||
          target.tagName === "A" ||
          target.getAttribute("role") === "button");

      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        const visibleIds = filterTasks(st.tasks, {
          category: st.activeCategory,
          queueId: st.activeQueueFilter,
          searchQuery: st.searchQuery,
        }).map((item) => item.id);
        if (visibleIds.length === 0) return;
        e.preventDefault();
        const curIdx = st.selectedTaskId ? visibleIds.indexOf(st.selectedTaskId) : -1;
        const nextIdx =
          e.key === "ArrowDown"
            ? curIdx < 0
              ? 0
              : Math.min(visibleIds.length - 1, curIdx + 1)
            : curIdx <= 0
              ? 0
              : curIdx - 1;
        selectTask(visibleIds[nextIdx], false);
        return;
      }

      if (e.key === " " && !isInteractiveBtn) {
        const task = st.selectedTaskId ? st.tasksById[st.selectedTaskId] : null;
        if (!task) return;
        e.preventDefault();
        const isActive =
          task.status === "downloading" ||
          task.status === "probing" ||
          task.status === "merging_media" ||
          task.status === "verifying_checksum";
        if (isActive) {
          void tauriClient
            .pauseDownload(task.id)
            .then(() => refreshTasksAndQueues())
            .catch((err) => pushToast("error", formatIpcError(err, "Pause failed")));
        } else if (
          task.status === "paused" ||
          task.status === "failed" ||
          task.status === "queued"
        ) {
          void tauriClient
            .resumeDownload(task.id)
            .then(() => refreshTasksAndQueues())
            .catch((err) => pushToast("error", formatIpcError(err, "Resume failed")));
        }
        return;
      }

      if (e.key === "Enter" && !isInteractiveBtn) {
        const task = st.selectedTaskId ? st.tasksById[st.selectedTaskId] : null;
        if (!task) return;
        e.preventDefault();
        if (task.status === "completed") {
          void tauriClient
            .openTaskFile(task.id)
            .catch((err) => pushToast("error", formatIpcError(err, "Failed to open file")));
        } else {
          void tauriClient
            .openTransferWindow(task.id)
            .catch((err) =>
              pushToast("error", formatIpcError(err, "Failed to open transfer popup"))
            );
        }
        return;
      }

      if (e.key === "Delete") {
        const idsToDelete =
          st.checkedTaskIds.length > 0
            ? st.checkedTaskIds
            : st.selectedTaskId
              ? [st.selectedTaskId]
              : [];
        if (idsToDelete.length > 0) {
          e.preventDefault();
          openDeleteModal(idsToDelete);
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    openAddModal,
    openMediaModal,
    openBatchModal,
    openQueueModal,
    openSettingsModal,
    openDeleteModal,
    toggleCommandPalette,
    closeInspector,
    selectTask,
    refreshTasksAndQueues,
    pushToast,
  ]);

  useEffect(() => {
    const resetDrag = () => {
      dragDepthRef.current = 0;
      setDraggingUrl(false);
    };
    window.addEventListener("dragend", resetDrag);
    window.addEventListener("blur", resetDrag);
    return () => {
      window.removeEventListener("dragend", resetDrag);
      window.removeEventListener("blur", resetDrag);
    };
  }, []);

  const handleDrop = (e: React.DragEvent) => {
    e.preventDefault();
    dragDepthRef.current = 0;
    setDraggingUrl(false);
    const raw =
      e.dataTransfer.getData("text/uri-list") ||
      e.dataTransfer.getData("text/plain") ||
      "";
    const firstUrl = raw
      .split(/\r?\n/)
      .map((s) => s.trim())
      .filter((s) => s && !s.startsWith("#"))
      .find((s) => /^https?:\/\//i.test(s));
    if (firstUrl) {
      // Classify streaming/HLS URLs consistently with Mini Dropzone (P2-05)
      const isMedia =
        /(?:youtube\.com\/(?:watch|shorts|live|playlist)|youtu\.be\/|tiktok\.com\/|vimeo\.com\/\d+|bilibili\.com\/video\/|twitch\.tv\/|fb\.watch\/|dailymotion\.com\/video\/|\.m3u8(?:\?|$)|\.mpd(?:\?|$))/i.test(
          firstUrl
        );
      if (isMedia) {
        openMediaModal(firstUrl);
      } else {
        openAddModal({ url: firstUrl });
      }
    }
  };

  return (
    <div
      onDragEnter={(e) => {
        e.preventDefault();
        dragDepthRef.current += 1;
        if (!draggingUrl) setDraggingUrl(true);
      }}
      onDragOver={(e) => {
        e.preventDefault();
      }}
      onDragLeave={(e) => {
        e.preventDefault();
        dragDepthRef.current = Math.max(0, dragDepthRef.current - 1);
        if (dragDepthRef.current === 0) setDraggingUrl(false);
      }}
      onDrop={handleDrop}
      className="h-screen w-screen aurora-shell-bg text-fg flex flex-col overflow-hidden relative border border-hairline"
    >
      {/* Single-Row Frameless Header */}
      <TopCommandBar />

      {/* Auto-Update Available Banner */}
      <AnimatePresence>
        {updateInfo?.available && !updateBannerDismissed && (
          <motion.div
            initial={{ opacity: 0, y: -6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -6 }}
            transition={{ duration: 0.14 }}
            className="relative z-25 shrink-0 bg-[var(--accent-soft)] border-b border-cobalt/25 px-4 py-1.5 flex items-center justify-between gap-3 text-xs"
          >
            <div className="flex items-center gap-2 min-w-0">
              <Sparkles className="w-3.5 h-3.5 text-cobalt-hover shrink-0" />
              <span className="font-semibold text-fg shrink-0">
                {t.updater.bannerTitle}:
              </span>
              <span className="px-1.5 py-0.5 rounded-md font-mono text-[10.5px] font-semibold bg-emerald/14 text-emerald shrink-0">
                v{updateInfo.latestVersion}
              </span>
              <span className="text-fg-secondary truncate hidden sm:inline">
                {t.updater.bannerSubtitle}
              </span>
            </div>
            <div className="flex items-center gap-1.5 shrink-0">
              <button
                type="button"
                onClick={openUpdateModal}
                className="px-2.5 py-1 rounded-lg aurora-cta text-[11px] font-medium flex items-center gap-1 cursor-pointer"
              >
                <Download className="w-3 h-3" />
                <span>{t.updater.bannerViewBtn}</span>
              </button>
              <button
                type="button"
                onClick={dismissUpdateBanner}
                className="p-1 rounded-md text-fg-muted hover:text-fg hover:bg-[var(--bg-elevated)] transition-colors cursor-pointer"
                title={t.app.dismiss}
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* 60-Second Safety Power Action Countdown Banner */}
      <AnimatePresence>
        {powerCountdown?.active && (
          <motion.div
            initial={{ opacity: 0, y: -6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -6 }}
            transition={{ duration: 0.14 }}
            className="relative z-30 shrink-0 bg-[var(--btn-crimson-bg)] text-white px-4 py-2 flex items-center justify-between gap-3 text-xs font-medium"
          >
            <div className="flex items-center gap-2">
              <AlertOctagon className="w-4 h-4 shrink-0" />
              <span className="font-semibold">{t.powerBanner.title}:</span>
              <span>
                {powerCountdown.action === "sleep"
                  ? t.powerBanner.descSleep
                  : t.powerBanner.descShutdown}
              </span>
              <span className="font-mono font-bold text-xs px-2 py-0.5 rounded-md bg-black/25 tabular-nums">
                {powerCountdown.seconds}s
              </span>
            </div>
            <button
              type="button"
              onClick={async () => {
                try {
                  await tauriClient.cancelPowerAction();
                  setPowerCountdown(null);
                } catch (err) {
                  pushToast(
                    "error",
                    formatIpcError(err, "Failed to cancel power action")
                  );
                }
              }}
              className="px-3 py-1 rounded-lg bg-white text-[#9f1d2f] font-semibold hover:bg-rose-50 transition-colors cursor-pointer"
            >
              {t.powerBanner.cancelBtn}
            </button>
          </motion.div>
        )}
      </AnimatePresence>

      {/* 1-Click Browser Extension Pairing Approval Banner */}
      <AnimatePresence>
        {extensionPairRequest && (
          <motion.div
            initial={{ opacity: 0, y: -6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -6 }}
            transition={{ duration: 0.14 }}
            className="relative z-28 shrink-0 bg-[var(--accent-soft)] border-b border-[var(--accent-border)] px-4 py-2 flex items-center justify-between gap-3 text-xs"
          >
            <div className="flex items-center gap-2 min-w-0">
              <Link2 className="w-4 h-4 text-aurora-cyan shrink-0" />
              <span className="font-semibold text-fg shrink-0">
                {t.settingsModal.pairingBannerTitle}:
              </span>
              <span className="font-mono text-[11px] text-fg-secondary truncate">
                {extensionPairRequest.browserName} ({extensionPairRequest.extensionId ?? extensionPairRequest.extensionOrigin})
              </span>
            </div>
            <div className="flex items-center gap-1.5 shrink-0">
              <button
                type="button"
                onClick={async () => {
                  const reqId = extensionPairRequest.requestId;
                  setExtensionPairRequest(null);
                  try {
                    const ok = await tauriClient.approveExtensionPairing(reqId);
                    if (ok) {
                      pushToast("success", t.settingsModal.pairingApprovedToast);
                    }
                  } catch (err) {
                    pushToast(
                      "error",
                      formatIpcError(err, "Failed to approve extension pairing")
                    );
                  }
                }}
                className="px-3 py-1 rounded-lg aurora-cta text-[11px] font-semibold cursor-pointer"
              >
                {t.settingsModal.pairingApproveBtn}
              </button>
              <button
                type="button"
                onClick={async () => {
                  const reqId = extensionPairRequest.requestId;
                  setExtensionPairRequest(null);
                  try {
                    await tauriClient.rejectExtensionPairing(reqId);
                  } catch {
                    // ignore
                  }
                }}
                className="px-2.5 py-1 rounded-lg glass-card-interactive text-[11px] font-medium text-fg-secondary hover:text-fg cursor-pointer"
              >
                {t.settingsModal.pairingRejectBtn}
              </button>
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Smart Clipboard URL Detected Banner */}
      <AnimatePresence>
        {clipboardUrlBanner && (
          <motion.div
            initial={{ opacity: 0, y: -6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -6 }}
            transition={{ duration: 0.14 }}
            className="relative z-20 shrink-0 bg-[var(--bg-surface)] border-b border-hairline px-4 py-1.5 flex items-center justify-between gap-3 text-xs"
          >
            <div className="flex items-center gap-2 min-w-0">
              <ClipboardCheck className="w-3.5 h-3.5 text-cobalt-hover shrink-0" />
              <span className="font-medium text-fg shrink-0">
                {t.app.clipboardDetected}
              </span>
              <span className="font-mono text-[11px] text-fg-secondary truncate">
                {clipboardUrlBanner}
              </span>
            </div>
            <div className="flex items-center gap-1.5 shrink-0">
              <button
                type="button"
                onClick={() => {
                  const url = clipboardUrlBanner;
                  setClipboardUrlBanner(null);
                  openAddModal({ url });
                }}
                className="px-2.5 py-1 rounded-lg aurora-cta text-[11px] font-medium flex items-center gap-1 cursor-pointer"
              >
                <Download className="w-3 h-3" />
                <span>{t.app.downloadNow}</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  const url = clipboardUrlBanner;
                  setClipboardUrlBanner(null);
                  openMediaModal({ url });
                }}
                className="px-2.5 py-1 rounded-lg violet-cta text-[11px] font-medium flex items-center gap-1 cursor-pointer"
              >
                <Film className="w-3 h-3" />
                <span>{t.app.grabMedia}</span>
              </button>
              <button
                type="button"
                onClick={() => setClipboardUrlBanner(null)}
                className="p-1 rounded-md text-fg-muted hover:text-fg hover:bg-[var(--bg-elevated)] transition-colors cursor-pointer"
                title={t.app.dismiss}
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Main Studio Workspace: Slim Sidebar + Rich Download List + Collapsible Right Inspector */}
      <div className="relative z-10 flex-1 flex min-h-0 overflow-hidden">
        <SmartSidebar />
        <main className="flex-1 flex min-w-0 min-h-0 overflow-hidden">
          <DownloadTable />
          <InspectorDrawer />
        </main>
      </div>

      {/* Drag & Drop URL Overlay */}
      <AnimatePresence>
        {draggingUrl && (
          <motion.div
            initial={{ opacity: 0, scale: 0.98 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={{ opacity: 0, scale: 0.98 }}
            transition={{ duration: 0.14 }}
            className="pointer-events-none absolute inset-3 z-50 rounded-2xl surface-popover border-2 border-dashed border-cobalt/60 flex flex-col items-center justify-center gap-2.5"
          >
            <div className="w-12 h-12 rounded-xl bg-[var(--accent-soft)] text-cobalt-hover flex items-center justify-center">
              <UploadCloud className="w-6 h-6" />
            </div>
            <p className="text-sm font-semibold tracking-tight text-fg">
              {t.app.dropOverlayTitle}
            </p>
            <p className="text-xs text-fg-muted max-w-md text-center">
              {t.app.dropOverlaySubtitle}
            </p>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Lazy-Mounted Studio Modals & Command Palette (0 JS parsed until opened) */}
      <Suspense fallback={null}>
        {addModalOpen && <AddDownloadModal />}
        {mediaModalOpen && <MediaGrabberModal />}
        {batchModalOpen && <BatchDownloadModal />}
        {queueModalOpen && <QueueSchedulerModal />}
        {settingsModalOpen && <SettingsModal />}
        {deleteModalOpen && <DeleteConfirmModal />}
        {propertiesModalOpen && <TaskPropertiesModal />}
        {updateModalOpen && <UpdateModal />}
        {commandPaletteOpen && <CommandPalette />}
      </Suspense>

      {/* Clean Minimal Toast Stack */}
      <div className="fixed bottom-4 right-4 z-[70] flex flex-col gap-2 max-w-sm pointer-events-none">
        <AnimatePresence>
          {toasts.map((toast) => {
            const accentBar =
              toast.tone === "success"
                ? "bg-emerald"
                : toast.tone === "error"
                  ? "bg-crimson"
                  : toast.tone === "warn"
                    ? "bg-amber"
                    : "bg-cobalt";

            const iconNode =
              toast.tone === "success" ? (
                <CheckCircle2 className="w-4 h-4 text-emerald shrink-0" />
              ) : toast.tone === "error" ? (
                <AlertOctagon className="w-4 h-4 text-crimson shrink-0" />
              ) : (
                <Info className="w-4 h-4 text-cobalt-hover shrink-0" />
              );

            return (
              <motion.div
                key={toast.id}
                initial={{ opacity: 0, y: 12, scale: 0.96 }}
                animate={{ opacity: 1, y: 0, scale: 1 }}
                exit={{ opacity: 0, x: 16, scale: 0.96 }}
                transition={{ duration: 0.16, ease: "easeOut" }}
                onClick={() => dismissToast(toast.id)}
                className="pointer-events-auto relative pl-3.5 pr-3 py-2.5 rounded-xl surface-popover text-xs font-medium text-fg cursor-pointer flex items-center justify-between gap-2.5 overflow-hidden"
              >
                <span
                  className={`absolute left-0 top-1.5 bottom-1.5 w-[3px] rounded-r-full ${accentBar}`}
                />
                <div className="flex items-center gap-2 min-w-0">
                  {iconNode}
                  <span className="truncate">{toast.message}</span>
                </div>
                <X className="w-3.5 h-3.5 text-fg-muted hover:text-fg shrink-0" />
              </motion.div>
            );
          })}
        </AnimatePresence>
      </div>
    </div>
  );
};
