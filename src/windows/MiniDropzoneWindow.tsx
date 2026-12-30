import React, { useEffect, useMemo, useRef, useState } from "react";
import { ClipboardPaste, X } from "lucide-react";
import { SpeedSparkline } from "../components/SpeedSparkline";
import { BrandLogo } from "../components/ui/BrandLogo";
import { LiquidProgressBar } from "../components/ui/LiquidProgressBar";
import { useI18n } from "../hooks/useI18n";
import { tauriClient } from "../services/tauriClient";
import { useStudioStore } from "../stores/useStudioStore";
import { formatSpeed } from "../utils/formatters";

export const MiniDropzoneWindow: React.FC = () => {
  const { t } = useI18n();
  const totalDownloadSpeedBps = useStudioStore((s) => s.totalDownloadSpeedBps);
  const activeTaskCount = useStudioStore((s) => s.activeTaskCount);
  const speedHistory = useStudioStore((s) => s.speedHistory);
  const toggleMiniWidget = useStudioStore((s) => s.toggleMiniWidget);

  // Aggregate progress ratio of currently active downloads for sleek bottom indicator
  const aggregateRatio = useStudioStore((s) => {
    let dl = 0;
    let total = 0;
    for (let i = 0; i < s.tasks.length; i++) {
      const task = s.tasks[i];
      if (task.status === "downloading" && task.totalBytes && task.totalBytes > 0) {
        dl += Math.min(task.totalBytes, task.downloadedBytes);
        total += task.totalBytes;
      }
    }
    return total > 0 ? Math.max(0, Math.min(1, dl / total)) : 0;
  });

  const [dragOver, setDragOver] = useState(false);
  const [pasteNotice, setPasteNotice] = useState<string | null>(null);
  const dragDepthRef = useRef(0);
  const recentSamples = useMemo(() => speedHistory.slice(-24), [speedHistory]);

  useEffect(() => {
    const resetDrag = () => {
      dragDepthRef.current = 0;
      setDragOver(false);
    };
    window.addEventListener("dragend", resetDrag);
    window.addEventListener("blur", resetDrag);
    return () => {
      window.removeEventListener("dragend", resetDrag);
      window.removeEventListener("blur", resetDrag);
    };
  }, []);

  const extractFirstHttpUrl = (raw: string): string | null => {
    const found = raw
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter((line) => line && !line.startsWith("#"))
      .find((line) => /^https?:\/\//i.test(line));
    return found ?? null;
  };

  const quickAddUrl = async (rawUrl: string) => {
    const clean = extractFirstHttpUrl(rawUrl);
    if (!clean) return;
    try {
      await tauriClient.captureExternalUrl(clean, "dropzone");
    } catch {
      // keep mini dropzone non-intrusive on invalid drop
    }
  };

  const handlePaste = async () => {
    try {
      const text = await navigator.clipboard.readText();
      if (!extractFirstHttpUrl(text)) {
        setPasteNotice(t.miniWidget.pasteErrorHint);
        window.setTimeout(() => setPasteNotice(null), 1800);
        return;
      }
      await quickAddUrl(text);
    } catch {
      setPasteNotice(t.miniWidget.pasteErrorHint);
      window.setTimeout(() => setPasteNotice(null), 1800);
    }
  };

  const isActive = activeTaskCount > 0 || dragOver;

  return (
    <div className="h-screen w-screen p-1.5 bg-transparent select-none">
      <div
        data-tauri-drag-region
        onDragEnter={(e) => {
          e.preventDefault();
          dragDepthRef.current += 1;
          if (!dragOver) setDragOver(true);
        }}
        onDragOver={(e) => {
          e.preventDefault();
        }}
        onDragLeave={(e) => {
          e.preventDefault();
          dragDepthRef.current = Math.max(0, dragDepthRef.current - 1);
          if (dragDepthRef.current === 0) setDragOver(false);
        }}
        onDrop={(e) => {
          e.preventDefault();
          dragDepthRef.current = 0;
          setDragOver(false);
          const url =
            e.dataTransfer.getData("text/uri-list") ||
            e.dataTransfer.getData("text/plain");
          if (url) void quickAddUrl(url);
        }}
        className={`relative h-full w-full rounded-2xl surface-popover px-3 py-2 flex flex-col justify-between overflow-hidden transition-colors ${
          dragOver ? "border-cobalt" : ""
        }`}
      >
        <div
          data-tauri-drag-region
          className="flex items-center justify-between gap-2 min-w-0 flex-1"
        >
          <div data-tauri-drag-region className="flex items-center gap-2 min-w-0">
            <BrandLogo size={28} active={isActive} dragRegion />
            <div data-tauri-drag-region className="min-w-0">
              <div
                data-tauri-drag-region
                className={`font-mono text-xs font-semibold tabular-nums leading-tight ${
                  activeTaskCount > 0 ? "text-emerald" : "text-fg"
                }`}
              >
                {formatSpeed(totalDownloadSpeedBps)}
              </div>
              <div
                data-tauri-drag-region
                className="text-[10px] text-fg-muted truncate"
              >
                {dragOver
                  ? t.miniWidget.dropHere
                  : pasteNotice
                    ? pasteNotice
                    : activeTaskCount > 0
                      ? `${activeTaskCount} ${t.miniWidget.activeUnit}`
                      : t.miniWidget.idleReady}
              </div>
            </div>
          </div>

          <div className="w-16 shrink-0 pointer-events-none">
            <SpeedSparkline samples={recentSamples} height={26} />
          </div>

          <div className="flex items-center gap-0.5 shrink-0">
            <button
              type="button"
              onClick={() => void handlePaste()}
              title={t.miniWidget.pasteTooltip}
              className="w-6.5 h-6.5 icon-btn-ghost cursor-pointer"
            >
              <ClipboardPaste className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={() => void toggleMiniWidget(false)}
              title={t.miniWidget.hideTooltip}
              className="w-6.5 h-6.5 rounded-md flex items-center justify-center text-fg-muted hover:text-crimson hover:bg-crimson/12 transition-colors cursor-pointer"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        {/* Ultra-slim bottom GPU progress indicator while downloading */}
        {activeTaskCount > 0 && (
          <div className="pt-1">
            <LiquidProgressBar
              ratio={aggregateRatio}
              status="downloading"
              indeterminate={aggregateRatio === 0}
              size="xs"
            />
          </div>
        )}
      </div>
    </div>
  );
};
