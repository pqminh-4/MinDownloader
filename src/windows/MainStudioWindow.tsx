import React, { useEffect, useState } from "react";
import { AlertOctagon, ClipboardCheck, Download, Film, UploadCloud, X } from "lucide-react";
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
import { useI18n } from "../hooks/useI18n";
import { tauriClient } from "../services/tauriClient";
import { useStudioStore } from "../stores/useStudioStore";

export const MainStudioWindow: React.FC = () => {
  const { t } = useI18n();

  const clipboardUrlBanner = useStudioStore((s) => s.clipboardUrlBanner);
  const setClipboardUrlBanner = useStudioStore((s) => s.setClipboardUrlBanner);
  const powerCountdown = useStudioStore((s) => s.powerCountdown);
  const setPowerCountdown = useStudioStore((s) => s.setPowerCountdown);
  const toasts = useStudioStore((s) => s.toasts);
  const dismissToast = useStudioStore((s) => s.dismissToast);

  const openAddModal = useStudioStore((s) => s.openAddModal);
  const openMediaModal = useStudioStore((s) => s.openMediaModal);
  const openBatchModal = useStudioStore((s) => s.openBatchModal);
  const openQueueModal = useStudioStore((s) => s.openQueueModal);

  const [draggingUrl, setDraggingUrl] = useState(false);

  // Global Precision Keyboard Shortcuts (Ctrl+N, Ctrl+M, Ctrl+B, Ctrl+Q)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey)) return;
      const key = e.key.toLowerCase();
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
  }, [openAddModal, openMediaModal, openBatchModal, openQueueModal]);

  const handleDrop = (e: React.DragEvent) => {
    e.preventDefault();
    setDraggingUrl(false);
    const raw =
      e.dataTransfer.getData("text/uri-list") ||
      e.dataTransfer.getData("text/plain") ||
      "";
    const firstUrl = raw
      .split(/\r?\n/)
      .map((s) => s.trim())
      .find((s) => /^https?:\/\//i.test(s));
    if (firstUrl) {
      openAddModal({ url: firstUrl });
    }
  };

  return (
    <div
      onDragOver={(e) => {
        e.preventDefault();
        if (!draggingUrl) setDraggingUrl(true);
      }}
      onDragLeave={(e) => {
        if (e.currentTarget === e.target) setDraggingUrl(false);
      }}
      onDrop={handleDrop}
      className="h-screen w-screen bg-canvas text-fg flex flex-col overflow-hidden relative"
    >
      {/* 60-Second Safety Power Action Countdown Banner */}
      {powerCountdown?.active && (
        <div className="bg-crimson text-white px-4 py-2 flex items-center justify-between gap-3 text-xs font-medium shadow-md z-40">
          <div className="flex items-center gap-2">
            <AlertOctagon className="w-4 h-4 animate-pulse shrink-0" />
            <span className="font-bold">{t.powerBanner.title}:</span>
            <span>
              {powerCountdown.action === "sleep"
                ? t.powerBanner.descSleep
                : t.powerBanner.descShutdown}
            </span>
            <span className="font-mono font-bold text-sm px-2 py-0.5 rounded bg-black/25">
              {powerCountdown.seconds}s
            </span>
          </div>
          <button
            type="button"
            onClick={async () => {
              await tauriClient.cancelPowerAction();
              setPowerCountdown(null);
            }}
            className="px-3 py-1 rounded bg-white text-crimson font-bold hover:bg-slate-100 cursor-pointer"
          >
            {t.powerBanner.cancelBtn}
          </button>
        </div>
      )}

      {/* Smart Clipboard URL Detected Banner */}
      {clipboardUrlBanner && (
        <div className="bg-cobalt/15 border-b border-cobalt/35 px-4 py-1.5 flex items-center justify-between gap-3 text-xs">
          <div className="flex items-center gap-2 min-w-0">
            <ClipboardCheck className="w-4 h-4 text-cobalt shrink-0" />
            <span className="font-medium text-fg shrink-0">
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
              className="px-2.5 py-1 rounded bg-cobalt text-white font-semibold flex items-center gap-1 cursor-pointer"
            >
              <Download className="w-3 h-3" />
              <span>{t.app.downloadNow}</span>
            </button>
            <button
              type="button"
              onClick={() => {
                const url = clipboardUrlBanner;
                setClipboardUrlBanner(null);
                openMediaModal(url);
              }}
              className="px-2.5 py-1 rounded bg-violet text-white font-semibold flex items-center gap-1 cursor-pointer"
            >
              <Film className="w-3 h-3" />
              <span>{t.app.grabMedia}</span>
            </button>
            <button
              type="button"
              onClick={() => setClipboardUrlBanner(null)}
              className="p-1 rounded text-fg-muted hover:text-fg cursor-pointer"
              title={t.app.dismiss}
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>
      )}

      {/* Top Studio Header & Dense Command Toolbar */}
      <TopCommandBar />

      {/* Main Studio 2-Column Workspace (Smart Sidebar + Center Table + Bottom Inspector) */}
      <div className="flex-1 flex min-h-0 overflow-hidden">
        <SmartSidebar />
        <main className="flex-1 flex flex-col min-w-0 min-h-0 overflow-hidden">
          <DownloadTable />
          <InspectorDrawer />
        </main>
      </div>

      {/* Drag & Drop URL Overlay */}
      {draggingUrl && (
        <div className="pointer-events-none absolute inset-3 z-50 rounded-2xl border-2 border-dashed border-cobalt bg-canvas/85 backdrop-blur-xs flex flex-col items-center justify-center gap-2">
          <UploadCloud className="w-10 h-10 text-cobalt animate-bounce" />
          <p className="text-base font-bold text-fg">{t.app.dropOverlayTitle}</p>
          <p className="text-xs text-fg-muted">{t.app.dropOverlaySubtitle}</p>
        </div>
      )}

      {/* Toast Notifications */}
      {toasts.length > 0 && (
        <div className="fixed bottom-4 right-4 z-50 flex flex-col gap-2 max-w-sm">
          {toasts.map((toast) => (
            <div
              key={toast.id}
              onClick={() => dismissToast(toast.id)}
              className={`px-3.5 py-2.5 rounded-lg border shadow-lg text-xs font-medium cursor-pointer flex items-center justify-between gap-2 ${
                toast.tone === "success"
                  ? "bg-surface border-emerald/45 text-emerald"
                  : toast.tone === "error"
                    ? "bg-surface border-crimson/45 text-crimson"
                    : toast.tone === "warn"
                      ? "bg-surface border-amber/45 text-amber"
                      : "bg-surface border-cobalt/45 text-fg"
              }`}
            >
              <span>{toast.message}</span>
              <X className="w-3.5 h-3.5 opacity-70 shrink-0" />
            </div>
          ))}
        </div>
      )}

      {/* Studio Modals */}
      <AddDownloadModal />
      <MediaGrabberModal />
      <BatchDownloadModal />
      <QueueSchedulerModal />
      <SettingsModal />
      <DeleteConfirmModal />
    </div>
  );
};
