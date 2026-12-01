import React, { useEffect, useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  ClipboardPaste,
  Download,
  HardDrive,
  Lock,
  RefreshCw,
  Search,
  Sliders,
  X,
  Zap,
} from "lucide-react";
import type {
  ChecksumAlgorithm,
  DownloadCategory,
  ProbeUrlResult,
} from "../../types/ipc";
import { useI18n } from "../../hooks/useI18n";
import { tauriClient } from "../../services/tauriClient";
import { useStudioStore } from "../../stores/useStudioStore";
import {
  formatBytes,
  inferCategoryFromFileName,
  inferFileNameFromUrl,
  parseMbpsToBps,
} from "../../utils/formatters";

export const AddDownloadModal: React.FC = () => {
  const { t } = useI18n();

  const addModal = useStudioStore((s) => s.addModal);
  const closeAddModal = useStudioStore((s) => s.closeAddModal);
  const settings = useStudioStore((s) => s.settings);
  const queues = useStudioStore((s) => s.queues);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const selectTask = useStudioStore((s) => s.selectTask);
  const pushToast = useStudioStore((s) => s.pushToast);

  const isRefreshMode = Boolean(addModal.refreshTask);
  const intercept = addModal.interceptPayload;

  const [url, setUrl] = useState("");
  const [fileName, setFileName] = useState("");
  const [category, setCategory] = useState<DownloadCategory>("other");
  const [saveDir, setSaveDir] = useState(settings.defaultSaveDir);
  const [queueId, setQueueId] = useState<string>("");
  const [maxConnections, setMaxConnections] = useState<number>(
    settings.defaultMaxConnections
  );
  const [speedLimitMbps, setSpeedLimitMbps] = useState<string>("");
  const [referer, setReferer] = useState("");
  const [cookies, setCookies] = useState("");
  const [userAgent, setUserAgent] = useState("");
  const [checksumAlgo, setChecksumAlgo] = useState<ChecksumAlgorithm>("sha256");
  const [expectedChecksum, setExpectedChecksum] = useState("");
  const [showAdvanced, setShowAdvanced] = useState(false);

  const [probing, setProbing] = useState(false);
  const [probeResult, setProbeResult] = useState<ProbeUrlResult | null>(null);
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (!addModal.open) return;

    const initialUrl = addModal.initialUrl || "";
    setUrl(initialUrl);
    setProbeResult(null);
    setSpeedLimitMbps("");
    setExpectedChecksum("");

    if (addModal.refreshTask) {
      const rt = addModal.refreshTask;
      setFileName(rt.fileName);
      setCategory(rt.category);
      setSaveDir(rt.saveDir);
      setReferer(rt.referer ?? "");
      setUserAgent(rt.userAgent ?? "");
      setCookies("");
      setShowAdvanced(true);
    } else if (intercept) {
      const fn = intercept.fileName || inferFileNameFromUrl(intercept.url);
      const cat = inferCategoryFromFileName(fn);
      const rule = settings.categoryRules.find((r) => r.category === cat);
      setFileName(fn);
      setCategory(cat);
      setSaveDir(rule?.saveDir ?? settings.defaultSaveDir);
      setReferer(intercept.referer ?? "");
      setCookies(intercept.cookies ?? "");
      setUserAgent(intercept.userAgent ?? "");
      setMaxConnections(settings.defaultMaxConnections);
      setShowAdvanced(false);
      if (intercept.url) {
        void runProbe(intercept.url, intercept.referer, intercept.cookies, intercept.userAgent);
      }
    } else {
      const fn = initialUrl ? inferFileNameFromUrl(initialUrl) : "";
      const cat = fn ? inferCategoryFromFileName(fn) : "other";
      const rule = settings.categoryRules.find((r) => r.category === cat);
      setFileName(fn);
      setCategory(cat);
      setSaveDir(rule?.saveDir ?? settings.defaultSaveDir);
      setReferer("");
      setCookies("");
      setUserAgent("");
      setMaxConnections(settings.defaultMaxConnections);
      setShowAdvanced(false);
      if (initialUrl && /^https?:\/\//i.test(initialUrl)) {
        void runProbe(initialUrl);
      }
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [addModal.open, addModal.initialUrl, addModal.refreshTask, intercept]);

  const runProbe = async (
    targetUrl: string,
    ref?: string | null,
    ck?: string | null,
    ua?: string | null
  ) => {
    const clean = targetUrl.trim();
    if (!/^https?:\/\//i.test(clean)) return;
    setProbing(true);
    try {
      const res = await tauriClient.probeUrl({
        url: clean,
        referer: ref || referer || null,
        cookies: ck || cookies || null,
        userAgent: ua || userAgent || null,
      });
      setProbeResult(res);
      if (!isRefreshMode) {
        setFileName(res.suggestedFileName);
        setCategory(res.category);
        setSaveDir(res.defaultSaveDir || settings.defaultSaveDir);
        if (!res.resumable) {
          setMaxConnections(1);
        }
      }
    } catch {
      // fallback silently to inferred name
      if (!fileName && !isRefreshMode) {
        const guessed = inferFileNameFromUrl(clean);
        setFileName(guessed);
        setCategory(inferCategoryFromFileName(guessed));
      }
    } finally {
      setProbing(false);
    }
  };

  const handleCategoryChange = (nextCat: DownloadCategory) => {
    setCategory(nextCat);
    const rule = settings.categoryRules.find((r) => r.category === nextCat);
    if (rule) {
      setSaveDir(rule.saveDir);
    }
  };

  const handlePasteClipboard = async () => {
    try {
      const clip = await navigator.clipboard.readText();
      if (clip && clip.trim()) {
        setUrl(clip.trim());
        void runProbe(clip.trim());
      }
    } catch {
      // ignore clipboard permission errors
    }
  };

  const handleSubmit = async (mode: "now" | "queue" | "later") => {
    const cleanUrl = url.trim();
    if (!cleanUrl) return;
    setSubmitting(true);

    try {
      if (isRefreshMode && addModal.refreshTask) {
        await tauriClient.refreshDownloadUrl(
          addModal.refreshTask.id,
          cleanUrl,
          cookies.trim() || null,
          referer.trim() || null
        );
        await refreshTasksAndQueues();
        closeAddModal();
        return;
      }

      const chosenQueue =
        mode === "queue"
          ? queueId || queues[0]?.id || null
          : queueId || null;

      const created = await tauriClient.addDownload({
        url: cleanUrl,
        fileName: fileName.trim() || null,
        saveDir: saveDir.trim() || null,
        category,
        maxConnections,
        startImmediately: mode === "now",
        queueId: chosenQueue,
        speedLimitBps: parseMbpsToBps(speedLimitMbps),
        checksumAlgo: expectedChecksum.trim() ? checksumAlgo : null,
        expectedChecksum: expectedChecksum.trim() || null,
        referer: referer.trim() || null,
        userAgent: userAgent.trim() || null,
        cookies: cookies.trim() || null,
      });

      await refreshTasksAndQueues();
      selectTask(created.id);
      closeAddModal();
    } catch (err) {
      pushToast(
        "error",
        err instanceof Error ? err.message : "Failed to add download"
      );
    } finally {
      setSubmitting(false);
    }
  };

  if (!addModal.open) return null;

  const modalTitle = isRefreshMode
    ? t.addModal.titleRefresh
    : intercept
      ? t.addModal.titleIntercept
      : t.addModal.titleNew;

  return (
    <div
      className="fixed inset-0 z-50 bg-black/60 backdrop-blur-xs flex items-center justify-center p-4"
      onClick={closeAddModal}
    >
      <div
        className="w-full max-w-2xl rounded-xl bg-surface border border-hairline shadow-2xl overflow-hidden flex flex-col max-h-[90vh]"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Titlebar */}
        <div className="px-4 py-3 bg-elevated border-b border-hairline flex items-center justify-between">
          <div className="flex items-center gap-2.5">
            <div className="w-7 h-7 rounded-md bg-cobalt text-white flex items-center justify-center">
              {isRefreshMode ? (
                <RefreshCw className="w-4 h-4" />
              ) : (
                <Zap className="w-4 h-4 fill-current" />
              )}
            </div>
            <h2 className="text-sm font-bold text-fg">{modalTitle}</h2>
          </div>
          <button
            type="button"
            onClick={closeAddModal}
            className="p-1 rounded hover:bg-subtle text-fg-muted hover:text-fg transition-colors cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Body */}
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void handleSubmit("now");
          }}
          className="p-4 flex flex-col gap-3.5 overflow-y-auto"
        >
          {isRefreshMode && (
            <div className="p-2.5 rounded-lg bg-amber/10 border border-amber/30 text-xs text-amber">
              {t.addModal.refreshHint}
            </div>
          )}

          {/* URL Input + Paste + Probe */}
          <div className="flex flex-col gap-1">
            <label className="text-xs font-medium text-fg-secondary">
              {t.addModal.urlLabel}
            </label>
            <div className="flex items-center gap-1.5">
              <div className="flex-1 flex items-center gap-2 bg-canvas border border-hairline focus-within:border-cobalt rounded-lg px-2.5 py-1.5">
                <Lock className="w-3.5 h-3.5 text-emerald shrink-0" />
                <input
                  type="url"
                  required
                  autoFocus
                  value={url}
                  onChange={(e) => setUrl(e.target.value)}
                  onBlur={() => {
                    if (!probeResult && url.trim()) void runProbe(url);
                  }}
                  placeholder={t.addModal.urlPlaceholder}
                  className="w-full bg-transparent font-mono text-xs text-fg focus:outline-none"
                />
              </div>
              <button
                type="button"
                onClick={() => void handlePasteClipboard()}
                className="px-2.5 py-1.5 rounded-lg bg-elevated hover:bg-subtle border border-hairline text-xs text-fg flex items-center gap-1 shrink-0 cursor-pointer"
              >
                <ClipboardPaste className="w-3.5 h-3.5" />
                <span>{t.addModal.pasteBtn}</span>
              </button>
              <button
                type="button"
                onClick={() => void runProbe(url)}
                disabled={probing || !url.trim()}
                className="px-3 py-1.5 rounded-lg bg-cobalt/15 hover:bg-cobalt/25 border border-cobalt/30 text-cobalt text-xs font-semibold flex items-center gap-1 shrink-0 cursor-pointer disabled:opacity-40"
              >
                <Search className="w-3.5 h-3.5" />
                <span>{probing ? t.addModal.probing : t.addModal.probeBtn}</span>
              </button>
            </div>
          </div>

          {/* Server Capabilities Badges */}
          {(probeResult || intercept?.fileSize) && (
            <div className="p-2.5 rounded-lg bg-elevated/60 border border-hairline flex flex-wrap items-center justify-between gap-2 text-[11px] font-mono">
              <div className="flex flex-wrap items-center gap-2">
                <span
                  className={`px-2 py-0.5 rounded font-semibold ${
                    probeResult?.resumable !== false
                      ? "bg-emerald/15 text-emerald"
                      : "bg-amber/15 text-amber"
                  }`}
                >
                  {probeResult?.resumable !== false
                    ? t.addModal.resumableBadge
                    : t.addModal.nonResumableBadge}
                </span>
                <span className="px-2 py-0.5 rounded bg-canvas border border-hairline text-fg">
                  {formatBytes(probeResult?.totalBytes ?? intercept?.fileSize)}
                </span>
              </div>
              {probeResult?.diskFreeBytes && (
                <span className="text-fg-muted flex items-center gap-1">
                  <HardDrive className="w-3.5 h-3.5 text-cobalt" />
                  {t.addModal.diskFree}{" "}
                  <strong className="text-emerald">
                    {formatBytes(probeResult.diskFreeBytes)}
                  </strong>
                </span>
              )}
            </div>
          )}

          {!isRefreshMode && (
            <>
              {/* Filename & Category */}
              <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
                <div className="sm:col-span-2 flex flex-col gap-1">
                  <label className="text-xs font-medium text-fg-secondary">
                    {t.addModal.fileNameLabel}
                  </label>
                  <input
                    type="text"
                    value={fileName}
                    onChange={(e) => setFileName(e.target.value)}
                    placeholder="archive.zip"
                    className="bg-canvas border border-hairline rounded-lg px-2.5 py-1.5 font-mono text-xs text-fg focus:outline-none focus:border-cobalt"
                  />
                </div>

                <div className="flex flex-col gap-1">
                  <label className="text-xs font-medium text-fg-secondary">
                    {t.addModal.categoryLabel}
                  </label>
                  <select
                    value={category}
                    onChange={(e) =>
                      handleCategoryChange(e.target.value as DownloadCategory)
                    }
                    className="bg-canvas border border-hairline rounded-lg px-2.5 py-1.5 text-xs text-fg focus:outline-none focus:border-cobalt cursor-pointer"
                  >
                    <option value="programs">{t.sidebar.catPrograms}</option>
                    <option value="compressed">{t.sidebar.catCompressed}</option>
                    <option value="video">{t.sidebar.catVideo}</option>
                    <option value="music">{t.sidebar.catMusic}</option>
                    <option value="documents">{t.sidebar.catDocuments}</option>
                    <option value="other">{t.sidebar.catOther}</option>
                  </select>
                </div>
              </div>

              {/* Save Dir & Target Queue */}
              <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
                <div className="sm:col-span-2 flex flex-col gap-1">
                  <label className="text-xs font-medium text-fg-secondary">
                    {t.addModal.saveDirLabel}
                  </label>
                  <input
                    type="text"
                    value={saveDir}
                    onChange={(e) => setSaveDir(e.target.value)}
                    className="bg-canvas border border-hairline rounded-lg px-2.5 py-1.5 font-mono text-xs text-fg focus:outline-none focus:border-cobalt"
                  />
                </div>

                <div className="flex flex-col gap-1">
                  <label className="text-xs font-medium text-fg-secondary">
                    {t.addModal.queueLabel}
                  </label>
                  <select
                    value={queueId}
                    onChange={(e) => setQueueId(e.target.value)}
                    className="bg-canvas border border-hairline rounded-lg px-2.5 py-1.5 text-xs text-fg focus:outline-none focus:border-cobalt cursor-pointer"
                  >
                    <option value="">{t.addModal.noQueue}</option>
                    {queues.map((q) => (
                      <option key={q.id} value={q.id}>
                        {q.name}
                      </option>
                    ))}
                  </select>
                </div>
              </div>

              {/* Connections Slider + Task Speed Limit */}
              <div className="p-3 rounded-lg bg-elevated/60 border border-hairline grid grid-cols-1 sm:grid-cols-3 gap-3 items-center">
                <div className="sm:col-span-2 flex flex-col gap-1.5">
                  <div className="flex items-center justify-between text-xs">
                    <span className="font-medium text-fg flex items-center gap-1.5">
                      <Sliders className="w-3.5 h-3.5 text-cobalt" />
                      {t.addModal.connectionsLabel}
                    </span>
                    <span className="font-mono text-[11px] font-bold text-cobalt tabular-nums">
                      {maxConnections} {t.addModal.connectionsUnit}
                    </span>
                  </div>
                  <input
                    type="range"
                    min={1}
                    max={32}
                    value={maxConnections}
                    onChange={(e) => setMaxConnections(Number(e.target.value))}
                    className="w-full accent-cobalt cursor-pointer"
                  />
                </div>

                <div className="flex flex-col gap-1">
                  <label className="text-[11px] text-fg-muted">
                    {t.addModal.speedLimitLabel}
                  </label>
                  <input
                    type="number"
                    min={0.1}
                    step={0.5}
                    value={speedLimitMbps}
                    onChange={(e) => setSpeedLimitMbps(e.target.value)}
                    placeholder={t.addModal.speedLimitPlaceholder}
                    className="bg-canvas border border-hairline rounded px-2.5 py-1 font-mono text-xs text-fg focus:outline-none focus:border-cobalt"
                  />
                </div>
              </div>
            </>
          )}

          {/* Captured Browser Headers Pill Summary */}
          {(intercept?.cookies || intercept?.referer) && !showAdvanced && (
            <div className="flex flex-wrap items-center gap-1.5 text-[10.5px] font-mono">
              <span className="text-fg-muted">{t.addModal.capturedHeaders}:</span>
              {intercept.cookies && (
                <span className="px-2 py-0.5 rounded bg-elevated border border-hairline text-emerald">
                  Cookies attached
                </span>
              )}
              {intercept.referer && (
                <span className="px-2 py-0.5 rounded bg-elevated border border-hairline text-fg-secondary truncate max-w-[260px]">
                  Referer: {intercept.referer}
                </span>
              )}
            </div>
          )}

          {/* Collapsible Advanced Headers & Checksum */}
          <div>
            <button
              type="button"
              onClick={() => setShowAdvanced(!showAdvanced)}
              className="text-xs font-medium text-cobalt flex items-center gap-1 hover:underline cursor-pointer"
            >
              {showAdvanced ? (
                <ChevronDown className="w-3.5 h-3.5" />
              ) : (
                <ChevronRight className="w-3.5 h-3.5" />
              )}
              <span>{t.addModal.advancedToggle}</span>
            </button>

            {showAdvanced && (
              <div className="mt-2 p-3 rounded-lg bg-elevated/40 border border-hairline flex flex-col gap-2.5">
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                  <div className="flex flex-col gap-1">
                    <label className="text-[11px] text-fg-muted">
                      {t.addModal.refererLabel}
                    </label>
                    <input
                      type="text"
                      value={referer}
                      onChange={(e) => setReferer(e.target.value)}
                      placeholder="https://example.com/"
                      className="bg-canvas border border-hairline rounded px-2 py-1 font-mono text-xs text-fg focus:outline-none focus:border-cobalt"
                    />
                  </div>
                  <div className="flex flex-col gap-1">
                    <label className="text-[11px] text-fg-muted">
                      {t.addModal.cookiesLabel}
                    </label>
                    <input
                      type="text"
                      value={cookies}
                      onChange={(e) => setCookies(e.target.value)}
                      placeholder="session_id=..."
                      className="bg-canvas border border-hairline rounded px-2 py-1 font-mono text-xs text-fg focus:outline-none focus:border-cobalt"
                    />
                  </div>
                </div>

                {!isRefreshMode && (
                  <div className="flex flex-col gap-1">
                    <label className="text-[11px] text-fg-muted">
                      {t.addModal.expectedHashLabel}
                    </label>
                    <div className="flex items-center gap-1.5">
                      <select
                        value={checksumAlgo}
                        onChange={(e) =>
                          setChecksumAlgo(e.target.value as ChecksumAlgorithm)
                        }
                        className="bg-canvas border border-hairline rounded px-2 py-1 font-mono text-xs text-fg focus:outline-none"
                      >
                        <option value="sha256">SHA-256</option>
                        <option value="blake3">BLAKE3</option>
                        <option value="md5">MD5</option>
                      </select>
                      <input
                        type="text"
                        value={expectedChecksum}
                        onChange={(e) => setExpectedChecksum(e.target.value)}
                        placeholder="e3b0c44298fc1c149afbf4c8996fb924..."
                        className="flex-1 bg-canvas border border-hairline rounded px-2 py-1 font-mono text-xs text-fg focus:outline-none focus:border-cobalt"
                      />
                    </div>
                  </div>
                )}
              </div>
            )}
          </div>

          {/* Footer Action Bar */}
          <div className="pt-2 border-t border-hairline flex flex-wrap items-center justify-between gap-2">
            {!isRefreshMode ? (
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  disabled={submitting || !url.trim()}
                  onClick={() => void handleSubmit("queue")}
                  className="px-3 py-1.5 rounded-lg bg-elevated hover:bg-subtle border border-hairline text-xs font-medium text-fg transition-colors cursor-pointer disabled:opacity-40"
                >
                  {t.addModal.enqueue}
                </button>
                <button
                  type="button"
                  disabled={submitting || !url.trim()}
                  onClick={() => void handleSubmit("later")}
                  className="px-3 py-1.5 rounded-lg bg-elevated hover:bg-subtle border border-hairline text-xs font-medium text-fg-secondary hover:text-fg transition-colors cursor-pointer disabled:opacity-40"
                >
                  {t.addModal.downloadLater}
                </button>
              </div>
            ) : (
              <div />
            )}

            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={closeAddModal}
                className="px-3 py-1.5 rounded-lg bg-canvas hover:bg-elevated border border-hairline text-xs text-fg-secondary hover:text-fg transition-colors cursor-pointer"
              >
                {t.addModal.cancel}
              </button>
              <button
                type="submit"
                disabled={submitting || !url.trim()}
                className="px-4 py-1.5 rounded-lg bg-cobalt hover:bg-cobalt-hover disabled:opacity-50 text-white text-xs font-semibold shadow-sm flex items-center gap-1.5 transition-colors cursor-pointer"
              >
                <Download className="w-3.5 h-3.5" />
                <span>
                  {isRefreshMode ? t.addModal.saveRefresh : t.addModal.downloadNow}
                </span>
              </button>
            </div>
          </div>
        </form>
      </div>
    </div>
  );
};
