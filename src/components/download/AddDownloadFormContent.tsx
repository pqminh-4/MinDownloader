import React, { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertTriangle,
  ChevronDown,
  ChevronRight,
  ClipboardPaste,
  Download,
  Film,
  FolderOpen,
  HardDrive,
  Lock,
  RefreshCw,
  Search,
  Sliders,
  X,
} from "lucide-react";
import type {
  CaptureSource,
  ChecksumAlgorithm,
  DownloadCategory,
  DownloadTaskSnapshot,
  ExtensionInterceptPayload,
  ProbeUrlResult,
  TaskPostAction,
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
import { WindowControls } from "../ui/WindowControls";

export interface AddDownloadFormContentProps {
  active: boolean;
  variant: "modal" | "window";
  initialUrl: string;
  interceptPayload?: ExtensionInterceptPayload | null;
  refreshTask?: DownloadTaskSnapshot | null;
  source?: CaptureSource | null;
  initialError?: string | null;
  onCancel: () => void;
  onTaskCreated?: (
    task: DownloadTaskSnapshot,
    mode: "now" | "queue" | "later"
  ) => void | Promise<void>;
  onRefreshDone?: () => void;
  onSwitchToMedia?: (currentUrl: string) => void;
}

export const AddDownloadFormContent: React.FC<AddDownloadFormContentProps> = ({
  active,
  variant,
  initialUrl,
  interceptPayload = null,
  refreshTask = null,
  source = null,
  initialError = null,
  onCancel,
  onTaskCreated,
  onRefreshDone,
  onSwitchToMedia,
}) => {
  const { t } = useI18n();

  const settings = useStudioStore((s) => s.settings);
  const queues = useStudioStore((s) => s.queues);
  const pushToast = useStudioStore((s) => s.pushToast);

  const isWindow = variant === "window";
  const isRefreshMode = Boolean(refreshTask);
  const intercept = interceptPayload;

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
  const [authUsername, setAuthUsername] = useState("");
  const [authPassword, setAuthPassword] = useState("");
  const [allowInsecureTls, setAllowInsecureTls] = useState(false);
  const [postAction, setPostAction] = useState<TaskPostAction>("none");
  const [duplicateConflict, setDuplicateConflict] = useState<{
    existingId: string;
    existingName: string;
    mode: "now" | "queue" | "later";
  } | null>(null);
  const [showAdvanced, setShowAdvanced] = useState(false);

  const [probing, setProbing] = useState(false);
  const [probeResult, setProbeResult] = useState<ProbeUrlResult | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [submitError, setSubmitError] = useState<string | null>(null);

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
    if (!active) {
      probeSeqRef.current += 1;
      setProbing(false);
      return;
    }

    const currentSettings = useStudioStore.getState().settings;
    probeSeqRef.current += 1;
    fileNameDirtyRef.current = false;
    saveDirDirtyRef.current = false;
    lastProbedUrlRef.current = "";

    const resolvedInitialUrl = initialUrl || intercept?.url || refreshTask?.url || "";
    setUrl(resolvedInitialUrl);
    setProbeResult(null);
    setProbing(false);
    setSpeedLimitMbps("");
    setExpectedChecksum("");
    setAuthUsername("");
    setAuthPassword("");
    setAllowInsecureTls(false);
    setPostAction("none");
    setDuplicateConflict(null);
    setQueueId("");
    setChecksumAlgo("sha256");
    setSubmitError(initialError || null);

    if (refreshTask) {
      setFileName(refreshTask.fileName);
      setCategory(refreshTask.category);
      setSaveDir(refreshTask.saveDir);
      setReferer(refreshTask.referer ?? "");
      setUserAgent(refreshTask.userAgent ?? "");
      setCookies("");
      setShowAdvanced(true);
    } else if (intercept) {
      const targetUrl = resolvedInitialUrl || intercept.url;
      const fn =
        (targetUrl === intercept.url ? intercept.fileName : null) ||
        inferFileNameFromUrl(targetUrl);
      const cat = inferCategoryFromFileName(fn);
      const rule = currentSettings.categoryRules.find((r) => r.category === cat);
      setFileName(fn);
      setCategory(cat);
      setSaveDir(rule?.saveDir ?? currentSettings.defaultSaveDir);
      setReferer(intercept.referer ?? "");
      setCookies(intercept.cookies ?? "");
      setUserAgent(intercept.userAgent ?? "");
      setMaxConnections(currentSettings.defaultMaxConnections);
      setShowAdvanced(false);
      if (targetUrl) {
        void runProbe(targetUrl, {
          referer: intercept.referer ?? null,
          cookies: intercept.cookies ?? null,
          userAgent: intercept.userAgent ?? null,
        });
      }
    } else {
      const fn = resolvedInitialUrl ? inferFileNameFromUrl(resolvedInitialUrl) : "";
      const cat = fn ? inferCategoryFromFileName(fn) : "other";
      const rule = currentSettings.categoryRules.find((r) => r.category === cat);
      setFileName(fn);
      setCategory(cat);
      setSaveDir(rule?.saveDir ?? currentSettings.defaultSaveDir);
      setReferer("");
      setCookies("");
      setUserAgent("");
      setMaxConnections(currentSettings.defaultMaxConnections);
      setShowAdvanced(false);
      if (resolvedInitialUrl && /^https?:\/\//i.test(resolvedInitialUrl)) {
        // Explicit nulls guarantee previous modal cookies/referer/UA never leak across origins
        void runProbe(resolvedInitialUrl, {
          referer: null,
          cookies: null,
          userAgent: null,
        });
      }
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [active, initialUrl, refreshTask, intercept, initialError]);

  // Keep saveDir & defaultMaxConnections synced if settings hydrate slightly after mount in secondary window
  useEffect(() => {
    if (!active || isRefreshMode) return;
    if (!saveDirDirtyRef.current && !probeResult) {
      const rule = settings.categoryRules.find((r) => r.category === category);
      const target = rule?.saveDir ?? settings.defaultSaveDir;
      if (target) setSaveDir(target);
    }
  }, [active, isRefreshMode, category, settings.categoryRules, settings.defaultSaveDir, probeResult]);

  const handleCategoryChange = (nextCat: DownloadCategory) => {
    setCategory(nextCat);
    const rule = settings.categoryRules.find((r) => r.category === nextCat);
    if (rule) {
      setSaveDir(rule.saveDir);
      saveDirDirtyRef.current = false;
    }
  };

  const handlePickSaveDir = async () => {
    try {
      const picked = await tauriClient.pickDirectory(
        saveDir,
        t.addModal.browseTitle
      );
      if (picked) {
        saveDirDirtyRef.current = true;
        setSaveDir(picked);
      }
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to open folder picker"));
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

  const handleSubmit = async (
    mode: "now" | "queue" | "later",
    duplicateResolution?: "auto_rename" | "overwrite" | "resume_existing" | "skip"
  ) => {
    const cleanUrl = url.trim();
    if (!cleanUrl || submitting) return;
    setSubmitting(true);
    setSubmitError(null);
    setDuplicateConflict(null);

    try {
      if (isRefreshMode && refreshTask) {
        await tauriClient.refreshDownloadUrl(
          refreshTask.id,
          cleanUrl,
          cookies.trim() || null,
          referer.trim() || null
        );
        onRefreshDone?.();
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
        authUsername: authUsername.trim() || null,
        authPassword: authPassword || null,
        allowInsecureTls: allowInsecureTls || null,
        postAction: postAction === "none" ? null : postAction,
        duplicateResolution: duplicateResolution ?? null,
      });

      await onTaskCreated?.(created, mode);
    } catch (err) {
      const rawMsg = err instanceof Error ? err.message : String(err ?? "");
      if (rawMsg.includes("DUPLICATE_URL|")) {
        const after = rawMsg.slice(rawMsg.indexOf("DUPLICATE_URL|"));
        const parts = after.split("|");
        setDuplicateConflict({
          existingId: parts[1] ?? "",
          existingName: parts[2] ?? fileName,
          mode,
        });
        return;
      }
      const msg = formatIpcError(err, "Failed to add download");
      setSubmitError(msg);
      if (!isWindow) {
        pushToast("error", msg);
      }
    } finally {
      setSubmitting(false);
    }
  };

  const sourceLabel =
    source === "extension"
      ? t.captureDialog.sourceExtension
      : source === "clipboard"
        ? t.captureDialog.sourceClipboard
        : source === "dropzone"
          ? t.captureDialog.sourceDropzone
          : source === "manual"
            ? t.captureDialog.sourceManual
            : null;

  const modalTitle = isRefreshMode
    ? t.addModal.titleRefresh
    : intercept
      ? t.addModal.titleIntercept
      : t.addModal.titleNew;

  return (
    <div className="flex flex-col h-full min-h-0">
      {/* Titlebar */}
      <div
        data-tauri-drag-region={isWindow ? true : undefined}
        className={`px-4 ${
          isWindow
            ? "py-2.5 glass-topbar aurora-top-beam relative z-20"
            : "px-5 py-3.5 bg-elevated/45 border-b border-hairline"
        } flex items-center justify-between gap-2 shrink-0`}
      >
        <div
          data-tauri-drag-region={isWindow ? true : undefined}
          className="flex items-center gap-2.5 min-w-0"
        >
          {isRefreshMode ? (
            <div className="w-8 h-8 rounded-lg bg-amber/15 border border-amber/35 text-amber flex items-center justify-center shrink-0">
              <RefreshCw className="w-4 h-4" />
            </div>
          ) : (
            <BrandLogo size={isWindow ? 28 : 32} active dragRegion={isWindow} />
          )}
          <div
            data-tauri-drag-region={isWindow ? true : undefined}
            className="min-w-0 flex items-center gap-2"
          >
            <h2
              data-tauri-drag-region={isWindow ? true : undefined}
              className="text-sm font-bold tracking-tight text-fg truncate"
            >
              {modalTitle}
            </h2>
            {sourceLabel && (
              <span className="px-2 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-[var(--accent-soft)] text-aurora-cyan border border-[var(--accent-border)] shrink-0">
                {sourceLabel}
              </span>
            )}
          </div>
        </div>

        <div className="flex items-center gap-1.5 shrink-0">
          {isWindow && onSwitchToMedia && (
            <button
              type="button"
              onClick={() => onSwitchToMedia(url)}
              className="px-2.5 py-1 rounded-lg bg-violet/15 hover:bg-violet/25 border border-violet/35 text-violet text-[11px] font-semibold flex items-center gap-1 transition-colors cursor-pointer"
            >
              <Film className="w-3 h-3" />
              <span>{t.captureDialog.switchToMedia}</span>
            </button>
          )}
          {isWindow ? (
            <WindowControls compact hideMaximize />
          ) : (
            <button
              type="button"
              onClick={onCancel}
              className="p-1.5 rounded-lg text-fg-muted hover:text-fg hover:bg-subtle/70 transition-colors cursor-pointer"
            >
              <X className="w-4 h-4" />
            </button>
          )}
        </div>
      </div>

      {/* Form Body + Pinned Footer */}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void handleSubmit("now");
        }}
        className="flex-1 flex flex-col min-h-0"
      >
        <div
          className={`flex-1 overflow-y-auto ${
            isWindow ? "p-4 space-y-3.5" : "p-5 space-y-4"
          }`}
        >
          {isRefreshMode && (
            <div className="p-3 rounded-xl bg-amber/12 border border-amber/35 text-xs text-amber">
              {t.addModal.refreshHint}
            </div>
          )}

          {submitError && (
            <div className="p-3 rounded-xl bg-crimson/12 border border-crimson/35 text-xs text-crimson flex items-start gap-2">
              <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" />
              <div className="min-w-0">
                {initialError && submitError === initialError && (
                  <p className="font-semibold mb-0.5">
                    {t.captureDialog.quickFallbackNotice}
                  </p>
                )}
                <p className="font-mono text-[11px] break-words">{submitError}</p>
              </div>
            </div>
          )}

          {/* URL Input + Paste + Probe */}
          <div className="flex flex-col gap-1.5">
            <label className="text-xs font-medium text-fg-secondary">
              {t.addModal.urlLabel}
            </label>
            <div className="flex items-center gap-2">
              <div className="flex-1 flex items-center gap-2 glass-input rounded-xl px-3 py-2 min-w-0">
                <Lock className="w-3.5 h-3.5 text-emerald shrink-0" />
                <input
                  type="url"
                  required
                  autoFocus={!isWindow}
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
                className="px-3.5 py-2 rounded-xl bg-[var(--accent-soft)] hover:bg-cobalt/20 border border-[var(--accent-border)] text-aurora-cyan text-xs font-semibold flex items-center gap-1.5 shrink-0 cursor-pointer disabled:opacity-40"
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
                  <div className="flex items-center gap-2">
                    <input
                      type="text"
                      value={saveDir}
                      onChange={(e) => {
                        saveDirDirtyRef.current = true;
                        setSaveDir(e.target.value);
                      }}
                      className="flex-1 min-w-0 glass-input rounded-xl px-3 py-2 font-mono text-xs text-fg focus:outline-none"
                    />
                    <button
                      type="button"
                      onClick={() => void handlePickSaveDir()}
                      title={t.addModal.browseTitle}
                      className="px-3 py-2 rounded-xl glass-card-interactive text-xs font-medium text-fg flex items-center gap-1.5 shrink-0 cursor-pointer"
                    >
                      <FolderOpen className="w-3.5 h-3.5 text-aurora-cyan" />
                      <span>{t.addModal.browseBtn}</span>
                    </button>
                  </div>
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

          {/* Duplicate URL Policy Prompt Banner (P1-08) */}
          {duplicateConflict && (
            <div className="p-3 rounded-xl bg-amber/12 border border-amber/40 text-xs space-y-2.5">
              <div className="font-semibold text-amber">
                {t.addModal.duplicatePromptTitle}:{" "}
                <span className="font-mono text-fg">{duplicateConflict.existingName}</span>
              </div>
              <div className="flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => void handleSubmit(duplicateConflict.mode, "auto_rename")}
                  className="px-2.5 py-1 rounded-lg aurora-cta text-[11px] font-semibold cursor-pointer"
                >
                  {t.addModal.duplicateAutoRename}
                </button>
                <button
                  type="button"
                  onClick={() => void handleSubmit(duplicateConflict.mode, "resume_existing")}
                  className="px-2.5 py-1 rounded-lg glass-card-interactive text-[11px] font-medium text-fg cursor-pointer"
                >
                  {t.addModal.duplicateResumeExisting}
                </button>
                <button
                  type="button"
                  onClick={() => void handleSubmit(duplicateConflict.mode, "overwrite")}
                  className="px-2.5 py-1 rounded-lg bg-[var(--btn-crimson-bg)] text-white text-[11px] font-semibold cursor-pointer"
                >
                  {t.addModal.duplicateOverwrite}
                </button>
                <button
                  type="button"
                  onClick={() => setDuplicateConflict(null)}
                  className="px-2.5 py-1 rounded-lg glass-card-interactive text-[11px] text-fg-muted cursor-pointer"
                >
                  {t.addModal.duplicateSkip}
                </button>
              </div>
            </div>
          )}

          {/* Captured Browser Headers Pill Summary */}
          {(intercept?.cookies || intercept?.referer) && !showAdvanced && (
            <div className="flex flex-wrap items-center gap-1.5 text-[10.5px] font-mono">
              <span className="text-fg-muted">{t.addModal.capturedHeaders}:</span>
              {intercept.cookies && (
                <span className="px-2 py-0.5 rounded-full glass-pill text-emerald">
                  {t.addModal.cookiesAttached}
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
                      <>
                        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                          <div className="flex flex-col gap-1">
                            <label className="text-[11px] text-fg-muted">
                              {t.addModal.authUsernameLabel}
                            </label>
                            <input
                              type="text"
                              value={authUsername}
                              onChange={(e) => setAuthUsername(e.target.value)}
                              className="glass-input rounded-lg px-2.5 py-1.5 font-mono text-xs text-fg focus:outline-none"
                            />
                          </div>
                          <div className="flex flex-col gap-1">
                            <label className="text-[11px] text-fg-muted">
                              {t.addModal.authPasswordLabel}
                            </label>
                            <input
                              type="password"
                              value={authPassword}
                              onChange={(e) => setAuthPassword(e.target.value)}
                              className="glass-input rounded-lg px-2.5 py-1.5 font-mono text-xs text-fg focus:outline-none"
                            />
                          </div>
                        </div>

                        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                          <div className="flex flex-col gap-1">
                            <label className="text-[11px] text-fg-muted">
                              {t.addModal.postActionLabel}
                            </label>
                            <select
                              value={postAction}
                              onChange={(e) =>
                                setPostAction(e.target.value as TaskPostAction)
                              }
                              className="glass-input rounded-lg px-2.5 py-1.5 text-xs text-fg focus:outline-none cursor-pointer"
                            >
                              <option value="none">{t.addModal.postActionNone}</option>
                              <option value="auto_extract">{t.addModal.postActionExtract}</option>
                              <option value="defender_scan">{t.addModal.postActionDefender}</option>
                              <option value="auto_extract_and_scan">
                                {t.addModal.postActionBoth}
                              </option>
                            </select>
                          </div>

                          <label className="flex items-center gap-2 self-end py-1.5 cursor-pointer text-[11px] text-fg-secondary">
                            <input
                              type="checkbox"
                              checked={allowInsecureTls}
                              onChange={(e) => setAllowInsecureTls(e.target.checked)}
                              className="rounded border-strong accent-[var(--accent-cobalt)] cursor-pointer"
                            />
                            <span>{t.addModal.allowInsecureTlsLabel}</span>
                          </label>
                        </div>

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
                              <option value="crc32">CRC32</option>
                              <option value="md5">MD5</option>
                              <option value="sha1">SHA-1</option>
                              <option value="sha256">SHA-256</option>
                              <option value="sha512">SHA-512</option>
                              <option value="blake3">BLAKE3</option>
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
                      </>
                    )}
                  </div>
                </motion.div>
              )}
            </AnimatePresence>
          </div>
        </div>

        {/* Pinned Footer Action Bar */}
        <div
          className={`${
            isWindow
              ? "px-4 py-2.5 glass-drawer relative z-20"
              : "px-5 py-3.5 bg-elevated/35 border-t border-hairline"
          } flex flex-wrap items-center justify-between gap-2 shrink-0`}
        >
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
              onClick={onCancel}
              className="px-3.5 py-1.5 rounded-lg glass-card-interactive text-xs text-fg-secondary hover:text-fg cursor-pointer"
            >
              {t.addModal.cancel}
            </button>
            <button
              type="submit"
              autoFocus={isWindow}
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
    </div>
  );
};
