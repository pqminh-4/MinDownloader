import React from "react";
import { ClipboardPaste, X, Zap } from "lucide-react";
import { SpeedSparkline } from "../components/SpeedSparkline";
import { useI18n } from "../hooks/useI18n";
import { tauriClient } from "../services/tauriClient";
import { useStudioStore } from "../stores/useStudioStore";
import { formatSpeed } from "../utils/formatters";

export const MiniDropzoneWindow: React.FC = () => {
  const { t } = useI18n();
  const totalDownloadSpeedBps = useStudioStore((s) => s.totalDownloadSpeedBps);
  const activeTaskCount = useStudioStore((s) => s.activeTaskCount);
  const speedHistory = useStudioStore((s) => s.speedHistory);

  const quickAddUrl = async (rawUrl: string) => {
    const clean = rawUrl.trim();
    if (!/^https?:\/\//i.test(clean)) return;
    await tauriClient.addDownload({ url: clean, startImmediately: true });
  };

  const handlePaste = async () => {
    try {
      const text = await navigator.clipboard.readText();
      await quickAddUrl(text);
    } catch {
      // ignore clipboard errors
    }
  };

  return (
    <div
      data-tauri-drag-region
      onDragOver={(e) => e.preventDefault()}
      onDrop={(e) => {
        e.preventDefault();
        const url =
          e.dataTransfer.getData("text/uri-list") ||
          e.dataTransfer.getData("text/plain");
        if (url) void quickAddUrl(url);
      }}
      className="h-screen w-screen bg-surface border border-cobalt/45 rounded-xl px-3 py-2 flex items-center justify-between gap-2.5 shadow-2xl select-none"
    >
      <div data-tauri-drag-region className="flex items-center gap-2 min-w-0">
        <div
          data-tauri-drag-region
          className="w-8 h-8 rounded-lg bg-cobalt text-white flex items-center justify-center shrink-0 shadow"
        >
          <Zap className="w-4 h-4" />
        </div>
        <div data-tauri-drag-region className="min-w-0">
          <div
            data-tauri-drag-region
            className="font-mono text-xs font-bold text-emerald tabular-nums leading-tight"
          >
            {formatSpeed(totalDownloadSpeedBps)}
          </div>
          <div data-tauri-drag-region className="text-[10px] text-fg-muted truncate">
            {activeTaskCount > 0
              ? `${activeTaskCount} ${t.miniWidget.activeUnit}`
              : t.miniWidget.idleReady}
          </div>
        </div>
      </div>

      <div className="w-16 shrink-0 pointer-events-none">
        <SpeedSparkline samples={speedHistory.slice(-24)} height={28} />
      </div>

      <div className="flex items-center gap-1 shrink-0">
        <button
          type="button"
          onClick={handlePaste}
          title={t.miniWidget.pasteTooltip}
          className="p-1.5 rounded-lg bg-elevated hover:bg-cobalt hover:text-white text-fg-secondary transition-colors cursor-pointer"
        >
          <ClipboardPaste className="w-3.5 h-3.5" />
        </button>
        <button
          type="button"
          onClick={() => tauriClient.toggleMiniWidget(false)}
          title={t.miniWidget.hideTooltip}
          className="p-1.5 rounded-lg hover:bg-subtle text-fg-muted hover:text-fg transition-colors cursor-pointer"
        >
          <X className="w-3.5 h-3.5" />
        </button>
      </div>
    </div>
  );
};
