import React, { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertOctagon,
  CheckCircle2,
  ClipboardCheck,
  Download,
  Film,
  Info,
  Sparkles,
  UploadCloud,
  X,
} from "lucide-react";
import { DownloadTable } from "../components/DownloadTable";
import { InspectorDrawer } from "../components/InspectorDrawer";
import { SmartSidebar } from "../components/SmartSidebar";
import { TopCommandBar } from "../components/TopCommandBar";
import { AddDownloadModal } from "../components/modals/AddDownloadModal";
import { BatchDownloadModal } from "../components/modals/BatchDownloadModal";
import { DeleteConfirmModal } from "../components/modals/DeleteConfirmModal";
import { MediaGrabberModal } from "../components/modals/MediaGrabberModal";
import { QueueSchedulerModal } from "../components/modals/QueueSchedulerModal";
import { SettingsModal } from "../components/modals/SettingsModal";
import { UpdateModal } from "../components/modals/UpdateModal";
import { CommandPalette } from "../components/ui/CommandPalette";
import { useI18n } from "../hooks/useI18n";
import { tauriClient } from "../services/tauriClient";
import { useStudioStore } from "../stores/useStudioStore";
import { formatIpcError } from "../utils/formatters";

export const MainStudioWindow: React.FC = () => {
  const { t } = useI18n();

  const clipboardUrlBanner = useStudioStore((s) => s.clipboardUrlBanner);
  const setClipboardUrlBanner = useStudioStore((s) => s.setClipboardUrlBanner);
  const powerCountdown = useStudioStore((s) => s.powerCountdown);
  const setPowerCountdown = useStudioStore((s) => s.setPowerCountdown);
  const toasts = useStudioStore((s) => s.toasts);
  const dismissToast = useStudioStore((s) => s.dismissToast);
  const pushToast = useStudioStore((s) => s.pushToast);

  const openAddModal = useStudioStore((s) => s.openAddModal);
  const openMediaModal = useStudioStore((s) => s.openMediaModal);
  const openBatchModal = useStudioStore((s) => s.openBatchModal);
  const openQueueModal = useStudioStore((s) => s.openQueueModal);
  const toggleCommandPalette = useStudioStore((s) => s.toggleCommandPalette);
  const updateInfo = useStudioStore((s) => s.updateInfo);
  const updateBannerDismissed = useStudioStore((s) => s.updateBannerDismissed);
  const dismissUpdateBanner = useStudioStore((s) => s.dismissUpdateBanner);
  const openUpdateModal = useStudioStore((s) => s.openUpdateModal);

  const [draggingUrl, setDraggingUrl] = useState(false);
  const dragDepthRef = useRef(0);

  // Global Precision Keyboard Shortcuts (Ctrl+K, Ctrl+N, Ctrl+M, Ctrl+B, Ctrl+Q)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey) return;
      const key = e.key.toLowerCase();
      const target = e.target as HTMLElement | null;
      const isEditable =
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable);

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
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [openAddModal, openMediaModal, openBatchModal, openQueueModal, toggleCommandPalette]);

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
      openAddModal({ url: firstUrl });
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
      className="h-screen w-screen aurora-shell-bg text-fg flex flex-col overflow-hidden relative border border-hairline/80"
    >
      {/* Subtle Micro-Noise Film Grain Layer for Tactile Frosted Glass */}
      <div className="noise-overlay absolute inset-0 z-0" aria-hidden="true" />

      {/* Top Studio Frameless Header & Floating Glass Command Dock */}
      <TopCommandBar />

      {/* Auto-Update Available Aurora Glass Banner */}
      <AnimatePresence>
        {updateInfo?.available && !updateBannerDismissed && (
          <motion.div
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ type: "spring", stiffness: 420, damping: 34 }}
            className="relative z-35 overflow-hidden"
          >
            <div className="bg-gradient-to-r from-indigo-500/18 via-sky-500/14 to-emerald-500/16 backdrop-blur-xl border-b border-sky-400/35 px-4 py-1.5 flex items-center justify-between gap-3 text-xs">
              <div className="flex items-center gap-2 min-w-0">
                <Sparkles className="w-4 h-4 text-aurora-cyan shrink-0 animate-pulse" />
                <span className="font-bold text-fg shrink-0">
                  {t.updater.bannerTitle}:
                </span>
                <span className="px-2 py-0.5 rounded-full font-mono text-[10.5px] font-bold bg-emerald/15 text-emerald border border-emerald/35 shrink-0">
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
                  className="px-3 py-1 rounded-lg aurora-cta font-semibold flex items-center gap-1.5 cursor-pointer"
                >
                  <Download className="w-3 h-3" />
                  <span>{t.updater.bannerViewBtn}</span>
                </button>
                <button
                  type="button"
                  onClick={dismissUpdateBanner}
                  className="p-1 rounded-lg text-fg-muted hover:text-fg hover:bg-subtle/70 transition-colors cursor-pointer"
                  title={t.app.dismiss}
                >
                  <X className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* 60-Second Safety Power Action Countdown Banner */}
      <AnimatePresence>
        {powerCountdown?.active && (
          <motion.div
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ type: "spring", stiffness: 420, damping: 34 }}
            className="relative z-40 overflow-hidden"
          >
            <div className="bg-crimson/90 backdrop-blur-xl border-b border-rose-300/40 text-white px-4 py-2 flex items-center justify-between gap-3 text-xs font-medium shadow-[0_8px_28px_rgba(244,63,94,0.35)]">
              <div className="flex items-center gap-2">
                <AlertOctagon className="w-4 h-4 animate-pulse shrink-0" />
                <span className="font-bold">{t.powerBanner.title}:</span>
                <span>
                  {powerCountdown.action === "sleep"
                    ? t.powerBanner.descSleep
                    : t.powerBanner.descShutdown}
                </span>
                <span className="font-mono font-bold text-sm px-2 py-0.5 rounded-md bg-black/25 border border-white/20 tabular-nums">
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
                className="px-3 py-1 rounded-lg bg-white text-crimson font-bold hover:bg-rose-50 transition-colors shadow-sm cursor-pointer"
              >
                {t.powerBanner.cancelBtn}
              </button>
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Smart Clipboard URL Detected Banner */}
      <AnimatePresence>
        {clipboardUrlBanner && (
          <motion.div
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ type: "spring", stiffness: 420, damping: 34 }}
            className="relative z-30 overflow-hidden"
          >
            <div className="bg-indigo-500/12 backdrop-blur-xl border-b border-indigo-400/30 px-4 py-1.5 flex items-center justify-between gap-3 text-xs">
              <div className="flex items-center gap-2 min-w-0">
                <ClipboardCheck className="w-4 h-4 text-aurora-cyan shrink-0" />
                <span className="font-semibold text-fg shrink-0">
                  {t.app.clipboardDetected}
                </span>
                <span className="font-mono text-fg-secondary truncate">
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
                  className="px-2.5 py-1 rounded-lg aurora-cta font-semibold flex items-center gap-1 cursor-pointer"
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
                  className="px-2.5 py-1 rounded-lg violet-cta font-semibold flex items-center gap-1 cursor-pointer"
                >
                  <Film className="w-3 h-3" />
                  <span>{t.app.grabMedia}</span>
                </button>
                <button
                  type="button"
                  onClick={() => setClipboardUrlBanner(null)}
                  className="p-1 rounded-lg text-fg-muted hover:text-fg hover:bg-subtle/70 transition-colors cursor-pointer"
                  title={t.app.dismiss}
                >
                  <X className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Main Studio 2-Column Workspace (Frosted Sidebar + Center Glass Table + Bottom Inspector) */}
      <div className="relative z-10 flex-1 flex min-h-0 overflow-hidden">
        <SmartSidebar />
        <main className="flex-1 flex flex-col min-w-0 min-h-0 overflow-hidden">
          <DownloadTable />
          <InspectorDrawer />
        </main>
      </div>

      {/* Futuristic Drag & Drop URL Glass Portal */}
      <AnimatePresence>
        {draggingUrl && (
          <motion.div
            initial={{ opacity: 0, scale: 0.98 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={{ opacity: 0, scale: 0.98 }}
            transition={{ duration: 0.16 }}
            className="pointer-events-none absolute inset-4 z-50 rounded-2xl glass-modal aurora-border aurora-pulse-border flex flex-col items-center justify-center gap-3"
          >
            <div className="w-16 h-16 rounded-2xl bg-gradient-to-br from-indigo-500/25 via-sky-500/20 to-violet-500/25 border border-indigo-400/40 flex items-center justify-center shadow-[0_0_40px_rgba(99,102,241,0.35)]">
              <UploadCloud className="w-8 h-8 text-aurora-cyan animate-bounce" />
            </div>
            <p className="text-base font-bold tracking-tight text-fg">
              {t.app.dropOverlayTitle}
            </p>
            <p className="text-xs text-fg-muted max-w-md text-center">
              {t.app.dropOverlaySubtitle}
            </p>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Studio Modals & Raycast Command Palette */}
      <AddDownloadModal />
      <MediaGrabberModal />
      <BatchDownloadModal />
      <QueueSchedulerModal />
      <SettingsModal />
      <DeleteConfirmModal />
      <UpdateModal />
      <CommandPalette />

      {/* Frosted Toast Notification Stack (elevated above modals) */}
      <div className="fixed bottom-4 right-4 z-[70] flex flex-col gap-2 max-w-sm pointer-events-none">
        <AnimatePresence mode="popLayout">
          {toasts.map((toast) => {
            const accentBar =
              toast.tone === "success"
                ? "bg-emerald shadow-[0_0_10px_rgba(16,185,129,0.7)]"
                : toast.tone === "error"
                  ? "bg-crimson shadow-[0_0_10px_rgba(244,63,94,0.7)]"
                  : toast.tone === "warn"
                    ? "bg-amber shadow-[0_0_10px_rgba(245,158,11,0.7)]"
                    : "bg-aurora-cyan shadow-[0_0_10px_rgba(56,189,248,0.7)]";

            const iconNode =
              toast.tone === "success" ? (
                <CheckCircle2 className="w-4 h-4 text-emerald shrink-0" />
              ) : toast.tone === "error" ? (
                <AlertOctagon className="w-4 h-4 text-crimson shrink-0" />
              ) : (
                <Info className="w-4 h-4 text-aurora-cyan shrink-0" />
              );

            return (
              <motion.div
                key={toast.id}
                layout
                initial={{ opacity: 0, y: 18, scale: 0.94 }}
                animate={{ opacity: 1, y: 0, scale: 1 }}
                exit={{ opacity: 0, x: 24, scale: 0.94 }}
                transition={{ type: "spring", stiffness: 460, damping: 32 }}
                onClick={() => dismissToast(toast.id)}
                className="pointer-events-auto relative pl-3.5 pr-3 py-2.5 rounded-xl glass-modal aurora-border-subtle text-xs font-medium text-fg cursor-pointer flex items-center justify-between gap-2.5 overflow-hidden"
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
