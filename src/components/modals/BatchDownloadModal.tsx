import React, { useEffect, useRef, useState } from "react";
import {
  CheckSquare,
  Code2,
  Download,
  FileUp,
  FolderOpen,
  Layers,
  Sparkles,
  Square,
  X,
} from "lucide-react";
import type { AddDownloadRequest, BatchPreviewItem } from "../../types/ipc";
import { useI18n } from "../../hooks/useI18n";
import { tauriClient } from "../../services/tauriClient";
import { useStudioStore } from "../../stores/useStudioStore";
import {
  formatIpcError,
  inferCategoryFromFileName,
  inferFileNameFromUrl,
} from "../../utils/formatters";
import { GlassModal } from "../ui/GlassModal";
import { GlassSwitch } from "../ui/GlassSwitch";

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
  const [importedMetaByUrl, setImportedMetaByUrl] = useState<
    Record<string, AddDownloadRequest>
  >({});
  const [selectedUrls, setSelectedUrls] = useState<Set<string>>(new Set());
  const [submitting, setSubmitting] = useState(false);

  const expandSeqRef = useRef(0);

  const runExpand = async (targetPattern: string, refererOverride?: string) => {
    const seq = ++expandSeqRef.current;
    try {
      const effectiveReferer =
        refererOverride !== undefined ? refererOverride : referer;
      const expanded = await tauriClient.expandBatchPattern({
        pattern: targetPattern,
        referer: effectiveReferer.trim() || null,
      });
      if (seq !== expandSeqRef.current) return;
      setItems(expanded);
      setSelectedUrls(new Set(expanded.map((x) => x.url)));
    } catch (err) {
      if (seq !== expandSeqRef.current) return;
      setItems([]);
      setSelectedUrls(new Set());
      pushToast(
        "error",
        formatIpcError(err, "Failed to expand batch pattern")
      );
    }
  };

  useEffect(() => {
    if (!batchModal.open) {
      expandSeqRef.current += 1;
      return;
    }
    setPattern(batchModal.initialPattern);
    setSaveDir(settings.defaultSaveDir);
    setReferer("");
    setQueueId("");
    setStartImmediately(true);
    void runExpand(batchModal.initialPattern, "");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [batchModal.open, batchModal.initialPattern]);

  const handlePickSaveDir = async () => {
    try {
      const picked = await tauriClient.pickDirectory(
        saveDir,
        t.addModal.browseTitle
      );
      if (picked) setSaveDir(picked);
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to open folder picker"));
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

  const handleImportFile = async () => {
    try {
      const picked = await tauriClient.pickFile({
        title: t.batchModal.importFileBtn,
        filters: [
          { name: "Download Lists", extensions: ["txt", "ef2", "json"] },
        ],
      });
      if (!picked) return;
      const imported = await tauriClient.importLinksFromFile(picked);
      if (imported.length === 0) return;
      const metaMap: Record<string, AddDownloadRequest> = {};
      const previewItems: BatchPreviewItem[] = imported.map((req) => {
        metaMap[req.url] = req;
        const fn = req.fileName?.trim() || inferFileNameFromUrl(req.url);
        return {
          url: req.url,
          suggestedFileName: fn,
          category: req.category ?? inferCategoryFromFileName(fn),
        };
      });
      setImportedMetaByUrl(metaMap);
      setItems(previewItems);
      setSelectedUrls(new Set(previewItems.map((x) => x.url)));
      setPattern(previewItems.map((x) => x.url).join("\n"));
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to import link file"));
    }
  };

  const handleSubmitBatch = async () => {
    const chosen = items.filter((item) => selectedUrls.has(item.url));
    if (chosen.length === 0) return;

    setSubmitting(true);
    try {
      await tauriClient.addBatchDownloads(
        chosen.map((item) => {
          const meta = importedMetaByUrl[item.url];
          return {
            ...(meta ?? {}),
            url: item.url,
            fileName: meta?.fileName ?? item.suggestedFileName,
            saveDir: saveDir.trim() || meta?.saveDir || null,
            category: meta?.category ?? item.category,
            maxConnections: meta?.maxConnections ?? settings.defaultMaxConnections,
            startImmediately,
            queueId: queueId || meta?.queueId || null,
            referer: referer.trim() || meta?.referer || null,
          };
        })
      );
      await refreshTasksAndQueues();
      pushToast(
        "success",
        `${t.batchModal.addBatchBtn}: ${chosen.length} ${t.sidebar.tasksCount}`
      );
      closeBatchModal();
    } catch (err) {
      pushToast(
        "error",
        formatIpcError(err, "Failed to add batch downloads")
      );
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <GlassModal
      open={batchModal.open}
      onClose={closeBatchModal}
      maxWidthClass="max-w-3xl"
      accent="aurora"
    >
      {/* Header */}
      <div className="px-5 py-3.5 bg-elevated/45 border-b border-hairline flex items-center justify-between">
        <div className="flex items-center gap-2.5">
          <div className="w-8 h-8 rounded-lg bg-[var(--accent-soft)] border border-[var(--accent-border)] text-aurora-cyan flex items-center justify-center">
            <Layers className="w-4 h-4" />
          </div>
          <div>
            <h2 className="text-sm font-bold tracking-tight text-fg">
              {t.batchModal.title}
            </h2>
            <p className="text-[11px] text-fg-muted">{t.batchModal.subtitle}</p>
          </div>
        </div>
        <button
          type="button"
          onClick={closeBatchModal}
          className="p-1.5 rounded-lg hover:bg-subtle/70 text-fg-muted hover:text-fg transition-colors cursor-pointer"
        >
          <X className="w-4 h-4" />
        </button>
      </div>

      {/* Body */}
      <div className="p-5 flex flex-col gap-4 overflow-y-auto">
        {/* Pattern Input */}
        <div className="flex flex-col gap-2">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <label className="text-xs font-medium text-fg-secondary">
              {t.batchModal.patternLabel}
            </label>
            <div className="flex items-center gap-1.5 font-mono text-[10.5px]">
              <button
                type="button"
                onClick={() => void handleImportFile()}
                className="px-2.5 py-0.5 rounded-lg bg-[var(--accent-soft)] border border-[var(--accent-border)] text-cobalt-hover flex items-center gap-1 cursor-pointer"
              >
                <FileUp className="w-3 h-3" />
                <span>{t.batchModal.importFileBtn}</span>
              </button>
              <button
                type="button"
                onClick={() =>
                  applyPreset("https://cdn.archive.org/dataset/part_[01-20].zip")
                }
                className="px-2.5 py-0.5 rounded-lg glass-card-interactive text-aurora-cyan cursor-pointer"
              >
                {t.batchModal.presetNumPadded}
              </button>
              <button
                type="button"
                onClick={() =>
                  applyPreset("https://cdn.example.com/frames/render_[001-050].png")
                }
                className="px-2.5 py-0.5 rounded-lg glass-card-interactive text-fg-secondary hover:text-fg cursor-pointer"
              >
                {t.batchModal.presetNumTriple}
              </button>
              <button
                type="button"
                onClick={() =>
                  applyPreset("https://mirror.example.org/split/volume_[a-f].7z")
                }
                className="px-2.5 py-0.5 rounded-lg glass-card-interactive text-fg-secondary hover:text-fg cursor-pointer"
              >
                {t.batchModal.presetAlpha}
              </button>
            </div>
          </div>

          <div className="flex items-start gap-2">
            <div className="flex-1 flex items-start gap-2 glass-input rounded-xl px-3 py-2">
              <Code2 className="w-4 h-4 text-aurora-cyan shrink-0 mt-0.5" />
              <textarea
                rows={3}
                value={pattern}
                onChange={(e) => setPattern(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
                    e.preventDefault();
                    void runExpand(pattern);
                  }
                }}
                placeholder={t.batchModal.patternPlaceholder}
                className="w-full bg-transparent font-mono text-xs text-fg focus:outline-none resize-y leading-relaxed"
              />
            </div>

            <button
              type="button"
              onClick={() => void runExpand(pattern)}
              className="px-3.5 py-2 rounded-xl bg-[var(--accent-soft)] hover:bg-cobalt/20 border border-[var(--accent-border)] text-aurora-cyan text-xs font-semibold flex items-center gap-1.5 shrink-0 cursor-pointer"
            >
              <Sparkles className="w-3.5 h-3.5" />
              <span>{t.batchModal.expandBtn}</span>
            </button>
          </div>
        </div>

        {/* Preview Matrix Table */}
        <div className="flex flex-col gap-1.5">
          <div className="flex items-center justify-between text-xs">
            <span className="font-mono text-[10.5px] tracking-wider text-fg-muted uppercase">
              {t.batchModal.previewHeader} ({selectedUrls.size}/{items.length}{" "}
              {t.batchModal.itemsSelected})
            </span>
            <div className="flex items-center gap-2 text-[11px] font-mono">
              <button
                type="button"
                onClick={() => setSelectedUrls(new Set(items.map((x) => x.url)))}
                className="text-aurora-cyan hover:underline cursor-pointer"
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

          <div className="rounded-xl bg-[var(--bg-input)] border border-hairline max-h-52 overflow-y-auto">
            <table className="w-full text-left font-mono text-xs border-collapse">
              <tbody className="divide-y divide-hairline/50">
                {items.map((item, idx) => {
                  const checked = selectedUrls.has(item.url);
                  return (
                    <tr
                      key={item.url}
                      onClick={() => toggleItem(item.url)}
                      className="hover:bg-[var(--glass-row-hover)] cursor-pointer transition-colors"
                    >
                      <td className="py-1.5 px-2.5 w-8 text-center">
                        {checked ? (
                          <CheckSquare className="w-3.5 h-3.5 text-aurora-cyan inline" />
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

        {/* Save Dir + Queue + Referer */}
        <div className="grid grid-cols-1 sm:grid-cols-3 gap-3 items-end">
          <div className="flex flex-col gap-1.5">
            <label className="text-xs text-fg-secondary">
              {t.addModal.saveDirLabel}
            </label>
            <div className="flex items-center gap-1.5">
              <input
                type="text"
                value={saveDir}
                onChange={(e) => setSaveDir(e.target.value)}
                className="flex-1 min-w-0 glass-input rounded-lg px-2.5 py-1.5 font-mono text-xs text-fg focus:outline-none"
              />
              <button
                type="button"
                onClick={() => void handlePickSaveDir()}
                title={t.addModal.browseTitle}
                className="px-2.5 py-1.5 rounded-lg glass-card-interactive text-xs font-medium text-fg flex items-center gap-1 shrink-0 cursor-pointer"
              >
                <FolderOpen className="w-3.5 h-3.5 text-aurora-cyan" />
              </button>
            </div>
          </div>

          <div className="flex flex-col gap-1.5">
            <label className="text-xs text-fg-secondary">
              {t.addModal.queueLabel}
            </label>
            <select
              value={queueId}
              onChange={(e) => setQueueId(e.target.value)}
              className="glass-input rounded-lg px-2.5 py-1.5 text-xs text-fg focus:outline-none cursor-pointer"
            >
              <option value="">{t.addModal.noQueue}</option>
              {queues.map((q) => (
                <option key={q.id} value={q.id}>
                  {q.name}
                </option>
              ))}
            </select>
          </div>

          <div className="flex flex-col gap-1.5">
            <label className="text-xs text-fg-secondary">
              {t.addModal.refererLabel}
            </label>
            <input
              type="text"
              value={referer}
              onChange={(e) => setReferer(e.target.value)}
              placeholder="https://example.com/"
              className="glass-input rounded-lg px-2.5 py-1.5 font-mono text-xs text-fg focus:outline-none"
            />
          </div>
        </div>

        {/* Footer */}
        <div className="pt-3 border-t border-hairline flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2.5 text-xs text-fg-secondary">
            <GlassSwitch
              size="sm"
              tone="cobalt"
              checked={startImmediately}
              onChange={setStartImmediately}
            />
            <span>{t.batchModal.startImmediately}</span>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={closeBatchModal}
              className="px-3.5 py-1.5 rounded-lg glass-card-interactive text-xs text-fg-secondary hover:text-fg cursor-pointer"
            >
              {t.addModal.cancel}
            </button>
            <button
              type="button"
              disabled={submitting || selectedUrls.size === 0}
              onClick={() => void handleSubmitBatch()}
              className="px-4 py-1.5 rounded-lg aurora-cta disabled:opacity-50 text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
            >
              <Download className="w-3.5 h-3.5" />
              <span>
                {t.batchModal.addBatchBtn} ({selectedUrls.size})
              </span>
            </button>
          </div>
        </div>
      </div>
    </GlassModal>
  );
};
