import React, { useEffect, useState } from "react";
import { CheckSquare, Code2, Download, Layers, Sparkles, Square, X } from "lucide-react";
import type { BatchPreviewItem } from "../../types/ipc";
import { useI18n } from "../../hooks/useI18n";
import { tauriClient } from "../../services/tauriClient";
import { useStudioStore } from "../../stores/useStudioStore";

export const BatchDownloadModal: React.FC = () => {
  const { t } = useI18n();

  const batchModal = useStudioStore((s) => s.batchModal);
  const closeBatchModal = useStudioStore((s) => s.closeBatchModal);
  const settings = useStudioStore((s) => s.settings);
  const queues = useStudioStore((s) => s.queues);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const pushToast = useStudioStore((s) => s.pushToast);

  const [pattern, setPattern] = useState(batchModal.initialPattern);
  const [referer, setReferer] = useState("");
  const [saveDir, setSaveDir] = useState(settings.defaultSaveDir);
  const [queueId, setQueueId] = useState<string>("");
  const [startImmediately, setStartImmediately] = useState(true);

  const [items, setItems] = useState<BatchPreviewItem[]>([]);
  const [selectedUrls, setSelectedUrls] = useState<Set<string>>(new Set());
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (!batchModal.open) return;
    setPattern(batchModal.initialPattern);
    setSaveDir(settings.defaultSaveDir);
    void runExpand(batchModal.initialPattern);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [batchModal.open, batchModal.initialPattern]);

  const runExpand = async (targetPattern: string) => {
    try {
      const expanded = await tauriClient.expandBatchPattern({
        pattern: targetPattern,
        referer: referer.trim() || null,
      });
      setItems(expanded);
      setSelectedUrls(new Set(expanded.map((x) => x.url)));
    } catch (err) {
      pushToast(
        "error",
        err instanceof Error ? err.message : "Failed to expand batch pattern"
      );
    }
  };

  const applyPreset = (presetPattern: string) => {
    setPattern(presetPattern);
    void runExpand(presetPattern);
  };

  const toggleItem = (url: string) => {
    setSelectedUrls((prev) => {
      const next = new Set(prev);
      if (next.has(url)) next.delete(url);
      else next.add(url);
      return next;
    });
  };

  const handleSubmitBatch = async () => {
    const chosen = items.filter((item) => selectedUrls.has(item.url));
    if (chosen.length === 0) return;

    setSubmitting(true);
    try {
      await tauriClient.addBatchDownloads(
        chosen.map((item) => ({
          url: item.url,
          fileName: item.suggestedFileName,
          saveDir: saveDir.trim() || null,
          category: item.category,
          maxConnections: settings.defaultMaxConnections,
          startImmediately,
          queueId: queueId || null,
          referer: referer.trim() || null,
        }))
      );
      await refreshTasksAndQueues();
      pushToast("success", `Added ${chosen.length} batch downloads`);
      closeBatchModal();
    } catch (err) {
      pushToast(
        "error",
        err instanceof Error ? err.message : "Failed to add batch downloads"
      );
    } finally {
      setSubmitting(false);
    }
  };

  if (!batchModal.open) return null;

  return (
    <div
      className="fixed inset-0 z-50 bg-black/65 backdrop-blur-xs flex items-center justify-center p-4"
      onClick={closeBatchModal}
    >
      <div
        className="w-full max-w-3xl rounded-xl bg-surface border border-hairline shadow-2xl overflow-hidden flex flex-col max-h-[90vh]"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="px-4 py-3 bg-elevated border-b border-hairline flex items-center justify-between">
          <div className="flex items-center gap-2.5">
            <div className="w-8 h-8 rounded-lg bg-cobalt/15 text-cobalt flex items-center justify-center">
              <Layers className="w-4 h-4" />
            </div>
            <div>
              <h2 className="text-sm font-bold text-fg">{t.batchModal.title}</h2>
              <p className="text-[11px] text-fg-muted">{t.batchModal.subtitle}</p>
            </div>
          </div>
          <button
            type="button"
            onClick={closeBatchModal}
            className="p-1 rounded hover:bg-subtle text-fg-muted hover:text-fg cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Body */}
        <div className="p-4 flex flex-col gap-3.5 overflow-y-auto">
          {/* Pattern Input */}
          <div className="flex flex-col gap-1.5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <label className="text-xs font-medium text-fg-secondary">
                {t.batchModal.patternLabel}
              </label>
              <div className="flex items-center gap-1.5 font-mono text-[10.5px]">
                <button
                  type="button"
                  onClick={() =>
                    applyPreset("https://cdn.archive.org/dataset/part_[01-20].zip")
                  }
                  className="px-2 py-0.5 rounded bg-elevated hover:bg-subtle border border-hairline text-cobalt cursor-pointer"
                >
                  {t.batchModal.presetNumPadded}
                </button>
                <button
                  type="button"
                  onClick={() =>
                    applyPreset("https://cdn.example.com/frames/render_[001-050].png")
                  }
                  className="px-2 py-0.5 rounded bg-elevated hover:bg-subtle border border-hairline text-fg-secondary cursor-pointer"
                >
                  {t.batchModal.presetNumTriple}
                </button>
                <button
                  type="button"
                  onClick={() =>
                    applyPreset("https://mirror.example.org/split/volume_[a-f].7z")
                  }
                  className="px-2 py-0.5 rounded bg-elevated hover:bg-subtle border border-hairline text-fg-secondary cursor-pointer"
                >
                  {t.batchModal.presetAlpha}
                </button>
              </div>
            </div>

            <div className="flex items-center gap-2">
              <div className="flex-1 flex items-center gap-2 bg-canvas border border-hairline focus-within:border-cobalt rounded-lg px-3 py-2">
                <Code2 className="w-4 h-4 text-cobalt shrink-0" />
                <input
                  type="text"
                  value={pattern}
                  onChange={(e) => setPattern(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      void runExpand(pattern);
                    }
                  }}
                  placeholder={t.batchModal.patternPlaceholder}
                  className="w-full bg-transparent font-mono text-xs text-fg focus:outline-none"
                />
              </div>

              <button
                type="button"
                onClick={() => void runExpand(pattern)}
                className="px-3.5 py-2 rounded-lg bg-cobalt/15 hover:bg-cobalt/25 border border-cobalt/30 text-cobalt text-xs font-semibold flex items-center gap-1.5 shrink-0 cursor-pointer"
              >
                <Sparkles className="w-3.5 h-3.5" />
                <span>{t.batchModal.expandBtn}</span>
              </button>
            </div>
          </div>

          {/* Preview Matrix Table */}
          <div className="flex flex-col gap-1.5">
            <div className="flex items-center justify-between text-xs">
              <span className="font-mono text-[11px] text-fg-muted uppercase">
                {t.batchModal.previewHeader} ({selectedUrls.size}/{items.length}{" "}
                {t.batchModal.itemsSelected})
              </span>
              <div className="flex items-center gap-2 text-[11px] font-mono">
                <button
                  type="button"
                  onClick={() => setSelectedUrls(new Set(items.map((x) => x.url)))}
                  className="text-cobalt hover:underline cursor-pointer"
                >
                  {t.batchModal.selectAll}
                </button>
                <span className="text-hairline">|</span>
                <button
                  type="button"
                  onClick={() => setSelectedUrls(new Set())}
                  className="text-fg-muted hover:text-fg cursor-pointer"
                >
                  {t.batchModal.deselectAll}
                </button>
              </div>
            </div>

            <div className="rounded-lg bg-canvas border border-hairline max-h-52 overflow-y-auto">
              <table className="w-full text-left font-mono text-xs border-collapse">
                <tbody className="divide-y divide-hairline/60">
                  {items.map((item, idx) => {
                    const checked = selectedUrls.has(item.url);
                    return (
                      <tr
                        key={item.url}
                        onClick={() => toggleItem(item.url)}
                        className="hover:bg-elevated cursor-pointer transition-colors"
                      >
                        <td className="py-1.5 px-2.5 w-8 text-center">
                          {checked ? (
                            <CheckSquare className="w-3.5 h-3.5 text-cobalt inline" />
                          ) : (
                            <Square className="w-3.5 h-3.5 text-fg-muted inline" />
                          )}
                        </td>
                        <td className="py-1.5 px-2 w-10 text-fg-muted tabular-nums">
                          {(idx + 1).toString().padStart(2, "0")}
                        </td>
                        <td className="py-1.5 px-2 text-fg truncate max-w-[380px]">
                          {item.url}
                        </td>
                        <td className="py-1.5 px-2.5 text-right text-emerald text-[10.5px]">
                          {item.suggestedFileName}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          </div>

          {/* Save Dir + Queue + Start Immediately */}
          <div className="grid grid-cols-1 sm:grid-cols-3 gap-3 items-end">
            <div className="flex flex-col gap-1">
              <label className="text-xs text-fg-secondary">
                {t.addModal.saveDirLabel}
              </label>
              <input
                type="text"
                value={saveDir}
                onChange={(e) => setSaveDir(e.target.value)}
                className="bg-canvas border border-hairline rounded px-2.5 py-1.5 font-mono text-xs text-fg focus:outline-none focus:border-cobalt"
              />
            </div>

            <div className="flex flex-col gap-1">
              <label className="text-xs text-fg-secondary">
                {t.addModal.queueLabel}
              </label>
              <select
                value={queueId}
                onChange={(e) => setQueueId(e.target.value)}
                className="bg-canvas border border-hairline rounded px-2.5 py-1.5 text-xs text-fg focus:outline-none cursor-pointer"
              >
                <option value="">{t.addModal.noQueue}</option>
                {queues.map((q) => (
                  <option key={q.id} value={q.id}>
                    {q.name}
                  </option>
                ))}
              </select>
            </div>

            <div className="flex flex-col gap-1">
              <label className="text-xs text-fg-secondary">
                {t.addModal.refererLabel}
              </label>
              <input
                type="text"
                value={referer}
                onChange={(e) => setReferer(e.target.value)}
                placeholder="Optional Referer"
                className="bg-canvas border border-hairline rounded px-2.5 py-1.5 font-mono text-xs text-fg focus:outline-none focus:border-cobalt"
              />
            </div>
          </div>

          <div className="pt-2 border-t border-hairline flex flex-wrap items-center justify-between gap-2">
            <label className="flex items-center gap-2 text-xs text-fg-secondary cursor-pointer">
              <input
                type="checkbox"
                checked={startImmediately}
                onChange={(e) => setStartImmediately(e.target.checked)}
                className="rounded accent-cobalt cursor-pointer"
              />
              <span>{t.batchModal.startImmediately}</span>
            </label>

            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={closeBatchModal}
                className="px-3 py-1.5 rounded-lg bg-canvas hover:bg-elevated border border-hairline text-xs text-fg-secondary cursor-pointer"
              >
                {t.addModal.cancel}
              </button>
              <button
                type="button"
                disabled={submitting || selectedUrls.size === 0}
                onClick={() => void handleSubmitBatch()}
                className="px-4 py-1.5 rounded-lg bg-cobalt hover:bg-cobalt-hover disabled:opacity-50 text-white text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
              >
                <Download className="w-3.5 h-3.5" />
                <span>
                  {t.batchModal.addBatchBtn} ({selectedUrls.size})
                </span>
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
