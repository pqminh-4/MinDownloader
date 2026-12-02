import React, { useEffect, useRef, useState } from "react";
import { ClipboardPaste, X } from "lucide-react";
import { SpeedSparkline } from "../components/SpeedSparkline";
import { BrandLogo } from "../components/ui/BrandLogo";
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

  const [dragOver, setDragOver] = useState(false);
  const dragDepthRef = useRef(0);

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
      await tauriClient.addDownload({ url: clean, startImmediately: true });
    } catch {
      // keep mini dropzone non-intrusive on invalid drop
    }
  };

  const handlePaste = async () => {
    try {
      const text = await navigator.clipboard.readText();
      await quickAddUrl(text);
    } catch {
      // ignore clipboard errors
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
        className={`h-full w-full rounded-2xl glass-modal aurora-top-beam px-3 py-2 flex items-center justify-between gap-2.5 transition-all ${
          isActive
            ? "aurora-border aurora-pulse-border shadow-[0_14px_34px_-8px_rgba(99,102,241,0.55)]"
            : "aurora-border-subtle"
        }`}
      >
        <div data-tauri-drag-region className="flex items-center gap-2.5 min-w-0">
          <BrandLogo size={34} active={isActive} dragRegion />
          <div data-tauri-drag-region className="min-w-0">
            <div
              data-tauri-drag-region
              className="font-mono text-xs font-bold text-emerald tabular-nums leading-tight drop-shadow-[0_0_8px_rgba(16,185,129,0.3)]"
            >
              {formatSpeed(totalDownloadSpeedBps)}
            </div>
            <div
              data-tauri-drag-region
              className="text-[10px] text-fg-muted truncate"
            >
              {dragOver
                ? t.miniWidget.dropHere
                : activeTaskCount > 0
                  ? `${activeTaskCount} ${t.miniWidget.activeUnit}`
                  : t.miniWidget.idleReady}
            </div>
          </div>
        </div>

        <div className="w-16 shrink-0 pointer-events-none">
          <SpeedSparkline samples={speedHistory.slice(-24)} height={30} />
        </div>

        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            onClick={() => void handlePaste()}
            title={t.miniWidget.pasteTooltip}
            className="p-1.5 rounded-lg glass-card-interactive hover:bg-indigo-500 hover:border-indigo-400 hover:text-white text-fg-secondary transition-colors cursor-pointer"
          >
            <ClipboardPaste className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            onClick={() => void toggleMiniWidget(false)}
            title={t.miniWidget.hideTooltip}
            className="p-1.5 rounded-lg hover:bg-crimson/20 text-fg-muted hover:text-crimson transition-colors cursor-pointer"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>
    </div>
  );
};
