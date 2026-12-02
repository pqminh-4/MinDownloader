import React, { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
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
  formatIpcError,
  inferCategoryFromFileName,
  inferFileNameFromUrl,
  parseMbpsToBps,
} from "../../utils/formatters";
import { BrandLogo } from "../ui/BrandLogo";
import { GlassModal } from "../ui/GlassModal";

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

  const probeSeqRef = useRef(0);
  const fileNameDirtyRef = useRef(false);
  const saveDirDirtyRef = useRef(false);
  const lastProbedUrlRef = useRef("");

  const runProbe = async (
    targetUrl: string,
    headerOverrides?: {
      referer?: string | null;
      cookies?: string | null;
      userAgent?: string | null;
    }
  ) => {
    const clean = targetUrl.trim();
    if (!/^https?:\/\//i.test(clean)) return;
    const seq = ++probeSeqRef.current;
    lastProbedUrlRef.current = clean;
    setProbing(true);

    const effectiveReferer =
      headerOverrides && "referer" in headerOverrides
        ? headerOverrides.referer ?? null
        : referer.trim() || null;
    const effectiveCookies =
      headerOverrides && "cookies" in headerOverrides
        ? headerOverrides.cookies ?? null
        : cookies.trim() || null;
    const effectiveUserAgent =
      headerOverrides && "userAgent" in headerOverrides
        ? headerOverrides.userAgent ?? null
        : userAgent.trim() || null;

    try {
      const res = await tauriClient.probeUrl({
        url: clean,
        referer: effectiveReferer,
        cookies: effectiveCookies,
        userAgent: effectiveUserAgent,
      });
      if (seq !== probeSeqRef.current) return;
      setProbeResult(res);
      if (!isRefreshMode) {
        if (!fileNameDirtyRef.current) {
          setFileName(res.suggestedFileName);
        }
        setCategory(res.category);
        if (!saveDirDirtyRef.current) {
          setSaveDir(res.defaultSaveDir || settings.defaultSaveDir);
        }
        if (!res.resumable) {
          setMaxConnections(1);
        }
      }
    } catch {
      if (seq !== probeSeqRef.current) return;
      if (!fileNameDirtyRef.current && !isRefreshMode) {
        const guessed = inferFileNameFromUrl(clean);
        setFileName(guessed);
        setCategory(inferCategoryFromFileName(guessed));
      }
    } finally {
      if (seq === probeSeqRef.current) {
        setProbing(false);
      }
    }
  };

  useEffect(() => {
    if (!addModal.open) {
      probeSeqRef.current += 1;
      setProbing(false);
      return;
    }

    probeSeqRef.current += 1;
    fileNameDirtyRef.current = false;
    saveDirDirtyRef.current = false;
    lastProbedUrlRef.current = "";

    const initialUrl = addModal.initialUrl || "";
    setUrl(initialUrl);
    setProbeResult(null);
    setProbing(false);
    setSpeedLimitMbps("");
    setExpectedChecksum("");
    setQueueId("");
    setChecksumAlgo("sha256");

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
        void runProbe(intercept.url, {
          referer: intercept.referer ?? null,
          cookies: intercept.cookies ?? null,
          userAgent: intercept.userAgent ?? null,
        });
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
        // Explicit nulls guarantee previous modal cookies/referer/UA never leak across origins
        void runProbe(initialUrl, {
          referer: null,
          cookies: null,
          userAgent: null,
        });
      }
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [addModal.open, addModal.initialUrl, addModal.refreshTask, intercept]);

  const handleCategoryChange = (nextCat: DownloadCategory) => {
    setCategory(nextCat);
    const rule = settings.categoryRules.find((r) => r.category === nextCat);
    if (rule) {
      setSaveDir(rule.saveDir);
      saveDirDirtyRef.current = false;
    }
  };

  const handlePasteClipboard = async () => {
    try {
      const clip = await navigator.clipboard.readText();
      if (clip && clip.trim()) {
        const clean = clip.trim();
        setUrl(clean);
        setProbeResult(null);
        fileNameDirtyRef.current = false;
        void runProbe(clean);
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
      pushToast("error", formatIpcError(err, "Failed to add download"));
    } finally {
      setSubmitting(false);
    }
  };

  const modalTitle = isRefreshMode
    ? t.addModal.titleRefresh
    : intercept
      ? t.addModal.titleIntercept
      : t.addModal.titleNew;

  return (
    <GlassModal
      open={addModal.open}
      onClose={closeAddModal}
      maxWidthClass="max-w-2xl"
      accent={isRefreshMode ? "amber" : "aurora"}
    >
      {/* Titlebar */}
      <div className="px-5 py-3.5 bg-elevated/45 border-b border-hairline flex items-center justify-between">
        <div className="flex items-center gap-2.5">
          {isRefreshMode ? (
            <div className="w-8 h-8 rounded-lg bg-amber/15 border border-amber/35 text-amber flex items-center justify-center">
              <RefreshCw className="w-4 h-4" />
            </div>
          ) : (
            <BrandLogo size={32} active />
          )}
          <h2 className="text-sm font-bold tracking-tight text-fg">
            {modalTitle}
          </h2>
        </div>
        <button
          type="button"
          onClick={closeAddModal}
          className="p-1.5 rounded-lg text-fg-muted hover:text-fg hover:bg-subtle/70 transition-colors cursor-pointer"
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
        className="p-5 flex flex-col gap-4 overflow-y-auto"
      >
        {isRefreshMode && (
          <div className="p-3 rounded-xl bg-amber/12 border border-amber/35 text-xs text-amber">
            {t.addModal.refreshHint}
          </div>
        )}

        {/* URL Input + Paste + Probe */}
        <div className="flex flex-col gap-1.5">
          <label className="text-xs font-medium text-fg-secondary">
            {t.addModal.urlLabel}
          </label>
          <div className="flex items-center gap-2">
            <div className="flex-1 flex items-center gap-2 glass-input rounded-xl px-3 py-2">
              <Lock className="w-3.5 h-3.5 text-emerald shrink-0" />
              <input
                type="url"
                required
                autoFocus
                value={url}
                onChange={(e) => {
                  setUrl(e.target.value);
                  setProbeResult(null);
                }}
                onBlur={() => {
                  const trimmed = url.trim();
                  if (trimmed && trimmed !== lastProbedUrlRef.current) {
                    void runProbe(trimmed);
                  }
                }}
                placeholder={t.addModal.urlPlaceholder}
                className="w-full bg-transparent font-mono text-xs text-fg focus:outline-none"
              />
            </div>
            <button
              type="button"
              onClick={() => void handlePasteClipboard()}
              className="px-3 py-2 rounded-xl glass-card-interactive text-xs text-fg flex items-center gap-1.5 shrink-0 cursor-pointer"
            >
              <ClipboardPaste className="w-3.5 h-3.5" />
              <span>{t.addModal.pasteBtn}</span>
            </button>
            <button
              type="button"
              onClick={() => void runProbe(url)}
              disabled={probing || !url.trim()}
              className="px-3.5 py-2 rounded-xl bg-indigo-500/15 hover:bg-indigo-500/25 border border-indigo-400/35 text-aurora-cyan text-xs font-semibold flex items-center gap-1.5 shrink-0 transition-colors cursor-pointer disabled:opacity-40"
            >
              <Search className="w-3.5 h-3.5" />
              <span>{probing ? t.addModal.probing : t.addModal.probeBtn}</span>
            </button>
          </div>
        </div>

        {/* Server Capabilities Badges */}
        {(probeResult || intercept?.fileSize) && (
          <div className="p-2.5 rounded-xl glass-card flex flex-wrap items-center justify-between gap-2 text-[11px] font-mono">
            <div className="flex flex-wrap items-center gap-2">
              <span
                className={`px-2.5 py-0.5 rounded-full font-semibold border ${
                  probeResult?.resumable !== false
                    ? "bg-emerald/14 text-emerald border-emerald/30"
                    : "bg-amber/14 text-amber border-amber/30"
                }`}
              >
                {probeResult?.resumable !== false
                  ? t.addModal.resumableBadge
                  : t.addModal.nonResumableBadge}
              </span>
              <span className="px-2.5 py-0.5 rounded-full glass-pill text-fg">
                {formatBytes(probeResult?.totalBytes ?? intercept?.fileSize)}
              </span>
            </div>
            {probeResult?.diskFreeBytes !== null &&
              probeResult?.diskFreeBytes !== undefined && (
              <span className="text-fg-muted flex items-center gap-1">
                <HardDrive className="w-3.5 h-3.5 text-aurora-cyan" />
                {t.addModal.diskFree}{" "}
                <strong
                  className={
                    probeResult.diskFreeBytes === 0 ? "text-crimson" : "text-emerald"
                  }
                >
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
              <div className="sm:col-span-2 flex flex-col gap-1.5">
                <label className="text-xs font-medium text-fg-secondary">
                  {t.addModal.fileNameLabel}
                </label>
                <input
                  type="text"
                  value={fileName}
                  onChange={(e) => {
                    fileNameDirtyRef.current = true;
                    setFileName(e.target.value);
                  }}
                  placeholder="archive.zip"
                  className="glass-input rounded-xl px-3 py-2 font-mono text-xs text-fg focus:outline-none"
                />
              </div>

              <div className="flex flex-col gap-1.5">
                <label className="text-xs font-medium text-fg-secondary">
                  {t.addModal.categoryLabel}
                </label>
                <select
                  value={category}
                  onChange={(e) =>
                    handleCategoryChange(e.target.value as DownloadCategory)
                  }
                  className="glass-input rounded-xl px-3 py-2 text-xs text-fg focus:outline-none cursor-pointer"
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
              <div className="sm:col-span-2 flex flex-col gap-1.5">
                <label className="text-xs font-medium text-fg-secondary">
                  {t.addModal.saveDirLabel}
                </label>
                <input
                  type="text"
                  value={saveDir}
                  onChange={(e) => {
                    saveDirDirtyRef.current = true;
                    setSaveDir(e.target.value);
                  }}
                  className="glass-input rounded-xl px-3 py-2 font-mono text-xs text-fg focus:outline-none"
                />
              </div>

              <div className="flex flex-col gap-1.5">
                <label className="text-xs font-medium text-fg-secondary">
                  {t.addModal.queueLabel}
                </label>
                <select
                  value={queueId}
                  onChange={(e) => setQueueId(e.target.value)}
                  className="glass-input rounded-xl px-3 py-2 text-xs text-fg focus:outline-none cursor-pointer"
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
            <div className="p-3.5 rounded-xl glass-card grid grid-cols-1 sm:grid-cols-3 gap-4 items-center">
              <div className="sm:col-span-2 flex flex-col gap-2">
                <div className="flex items-center justify-between text-xs">
                  <span className="font-medium text-fg flex items-center gap-1.5">
                    <Sliders className="w-3.5 h-3.5 text-aurora-cyan" />
                    {t.addModal.connectionsLabel}
                  </span>
                  <span className="font-mono text-[11px] font-bold text-aurora-cyan tabular-nums">
                    {maxConnections} {t.addModal.connectionsUnit}
                  </span>
                </div>
                <input
                  type="range"
                  min={1}
                  max={32}
                  value={maxConnections}
                  onChange={(e) => setMaxConnections(Number(e.target.value))}
                  className="w-full glass-range cursor-pointer"
                />
              </div>

              <div className="flex flex-col gap-1.5">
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
                  className="glass-input rounded-lg px-2.5 py-1.5 font-mono text-xs text-fg focus:outline-none"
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
              <span className="px-2 py-0.5 rounded-full glass-pill text-emerald">
                Cookies attached
              </span>
            )}
            {intercept.referer && (
              <span className="px-2 py-0.5 rounded-full glass-pill text-fg-secondary truncate max-w-[260px]">
                Referer: {intercept.referer}
              </span>
            )}
          </div>
        )}

        {/* Smooth Collapsible Advanced Headers & Checksum */}
        <div>
          <button
            type="button"
            onClick={() => setShowAdvanced(!showAdvanced)}
            className="text-xs font-medium text-aurora-cyan flex items-center gap-1 hover:underline cursor-pointer"
          >
            {showAdvanced ? (
              <ChevronDown className="w-3.5 h-3.5" />
            ) : (
              <ChevronRight className="w-3.5 h-3.5" />
            )}
            <span>{t.addModal.advancedToggle}</span>
          </button>

          <AnimatePresence initial={false}>
            {showAdvanced && (
              <motion.div
                initial={{ height: 0, opacity: 0 }}
                animate={{ height: "auto", opacity: 1 }}
                exit={{ height: 0, opacity: 0 }}
                transition={{ duration: 0.2 }}
                className="overflow-hidden"
              >
                <div className="mt-2.5 p-3.5 rounded-xl glass-card flex flex-col gap-3">
                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                    <div className="flex flex-col gap-1">
                      <label className="text-[11px] text-fg-muted">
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
                    <div className="flex flex-col gap-1">
                      <label className="text-[11px] text-fg-muted">
                        {t.addModal.cookiesLabel}
                      </label>
                      <input
                        type="text"
                        value={cookies}
                        onChange={(e) => setCookies(e.target.value)}
                        placeholder="session_id=..."
                        className="glass-input rounded-lg px-2.5 py-1.5 font-mono text-xs text-fg focus:outline-none"
                      />
                    </div>
                  </div>

                  {!isRefreshMode && (
                    <div className="flex flex-col gap-1">
                      <label className="text-[11px] text-fg-muted">
                        {t.addModal.expectedHashLabel}
                      </label>
                      <div className="flex items-center gap-2">
                        <select
                          value={checksumAlgo}
                          onChange={(e) =>
                            setChecksumAlgo(e.target.value as ChecksumAlgorithm)
                          }
                          className="glass-input rounded-lg px-2.5 py-1.5 font-mono text-xs text-fg focus:outline-none cursor-pointer"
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
                          className="flex-1 glass-input rounded-lg px-2.5 py-1.5 font-mono text-xs text-fg focus:outline-none"
                        />
                      </div>
                    </div>
                  )}
                </div>
              </motion.div>
            )}
          </AnimatePresence>
        </div>

        {/* Footer Action Bar */}
        <div className="pt-3 border-t border-hairline flex flex-wrap items-center justify-between gap-2">
          {!isRefreshMode ? (
            <div className="flex items-center gap-2">
              <button
                type="button"
                disabled={submitting || !url.trim()}
                onClick={() => void handleSubmit("queue")}
                className="px-3 py-1.5 rounded-lg glass-card-interactive text-xs font-medium text-fg cursor-pointer disabled:opacity-40"
              >
                {t.addModal.enqueue}
              </button>
              <button
                type="button"
                disabled={submitting || !url.trim()}
                onClick={() => void handleSubmit("later")}
                className="px-3 py-1.5 rounded-lg glass-card-interactive text-xs font-medium text-fg-secondary hover:text-fg cursor-pointer disabled:opacity-40"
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
              className="px-3.5 py-1.5 rounded-lg glass-card-interactive text-xs text-fg-secondary hover:text-fg cursor-pointer"
            >
              {t.addModal.cancel}
            </button>
            <button
              type="submit"
              disabled={submitting || !url.trim()}
              className="px-4 py-1.5 rounded-lg aurora-cta disabled:opacity-50 text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
            >
              <Download className="w-3.5 h-3.5" />
              <span>
                {isRefreshMode ? t.addModal.saveRefresh : t.addModal.downloadNow}
              </span>
            </button>
          </div>
        </div>
      </form>
    </GlassModal>
  );
};
