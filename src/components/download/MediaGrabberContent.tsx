import React, { useEffect, useRef, useState } from "react";
import { motion } from "motion/react";
import {
  AlertTriangle,
  CheckCircle2,
  CheckSquare,
  ClipboardPaste,
  Download,
  FileDown,
  Film,
  FolderOpen,
  Headphones,
  ListVideo,
  Loader2,
  Music,
  ShieldCheck,
  Sparkles,
  Square,
  Subtitles,
  Wrench,
  X,
} from "lucide-react";
import type {
  BinaryToolStatus,
  CaptureSource,
  DownloadTaskSnapshot,
  ExtensionInterceptPayload,
  MediaFormatOption,
  MediaProbeResult,
  MediaSubtitleTrackOption,
} from "../../types/ipc";
import { useI18n } from "../../hooks/useI18n";
import { tauriClient } from "../../services/tauriClient";
import { useStudioStore } from "../../stores/useStudioStore";
import {
  formatBytes,
  formatDuration,
  formatIpcError,
} from "../../utils/formatters";
import { GlassSwitch } from "../ui/GlassSwitch";
import { WindowControls } from "../ui/WindowControls";

type StandaloneMode = "muxed" | "audio_only" | "subtitle_only";

export interface MediaGrabberContentProps {
  active: boolean;
  variant: "modal" | "window";
  initialUrl: string;
  interceptPayload?: ExtensionInterceptPayload | null;
  source?: CaptureSource | null;
  onCancel: () => void;
  onTaskCreated?: (
    task: DownloadTaskSnapshot,
    enqueueOnly: boolean
  ) => void | Promise<void>;
  onSwitchToDirect?: (currentUrl: string) => void;
}

export const MediaGrabberContent: React.FC<MediaGrabberContentProps> = ({
  active,
  variant,
  initialUrl,
  interceptPayload = null,
  source = null,
  onCancel,
  onTaskCreated,
  onSwitchToDirect,
}) => {
  const { t } = useI18n();

  const settings = useStudioStore((s) => s.settings);
  const queues = useStudioStore((s) => s.queues);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const selectTask = useStudioStore((s) => s.selectTask);
  const pushToast = useStudioStore((s) => s.pushToast);

  const isWindow = variant === "window";

  const [url, setUrl] = useState("");
  const [cookies, setCookies] = useState("");
  const [referer, setReferer] = useState("");
  const [userAgent, setUserAgent] = useState("");
  const [saveDir, setSaveDir] = useState(settings.defaultSaveDir);
  const [formatTab, setFormatTab] = useState<"muxed" | "audio" | "all">("muxed");
  const [selectedFormatId, setSelectedFormatId] = useState<string>("");
  const [embedSubtitles, setEmbedSubtitles] = useState(true);
  const [embedChapters, setEmbedChapters] = useState(true);

  // Multi-Track HLS / Voiceover / Subtitle states
  const [exportMode, setExportMode] = useState<StandaloneMode>("muxed");
  const [outputContainer, setOutputContainer] = useState<"mkv" | "mp4" | "m4a" | "mp3">("mkv");
  const [selectedAudioIds, setSelectedAudioIds] = useState<string[]>([]);
  const [selectedSubtitleIds, setSelectedSubtitleIds] = useState<string[]>([]);

  const [toolStatus, setToolStatus] = useState<BinaryToolStatus | null>(null);
  const [installingYtdlp, setInstallingYtdlp] = useState(false);
  const [updatingYtdlp, setUpdatingYtdlp] = useState(false);
  const [installingFfmpeg, setInstallingFfmpeg] = useState(false);
  const [selectedPlaylistIds, setSelectedPlaylistIds] = useState<string[]>([]);
  const [playlistFilter, setPlaylistFilter] = useState("");
  const [probing, setProbing] = useState(false);
  const [probe, setProbe] = useState<MediaProbeResult | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [inlineNotice, setInlineNotice] = useState<{
    tone: "error" | "success";
    text: string;
  } | null>(null);

  const probeSeqRef = useRef(0);

  const reportError = (text: string) => {
    setInlineNotice({ tone: "error", text });
    if (!isWindow) {
      pushToast("error", text);
    }
  };

  const reportSuccess = (text: string) => {
    setInlineNotice({ tone: "success", text });
    if (!isWindow) {
      pushToast("success", text);
    }
  };

  const applyProbeDefaults = (result: MediaProbeResult) => {
    setProbe(result);
    if (result.playlistEntries && result.playlistEntries.length > 0) {
      setSelectedPlaylistIds(result.playlistEntries.map((e) => e.id));
      setPlaylistFilter("");
    } else {
      setSelectedPlaylistIds([]);
    }
    if (result.formats.length > 0) {
      const firstVideo = result.formats.find((f) => !f.isAudioOnly) ?? result.formats[0];
      setSelectedFormatId(firstVideo.formatId);
      if (firstVideo.isAudioOnly) {
        setExportMode("audio_only");
        setOutputContainer("m4a");
      } else {
        setExportMode("muxed");
      }
    } else {
      setSelectedFormatId("");
    }

    const audTracks = result.audioTracks ?? [];
    if (audTracks.length > 0) {
      const defAud = audTracks.find((a) => a.isDefault) ?? audTracks[0];
      setSelectedAudioIds([defAud.id]);
    } else {
      setSelectedAudioIds([]);
    }

    const subTracks = result.subtitleTracks ?? [];
    if (subTracks.length > 0) {
      const vi = subTracks.find(
        (s) => !s.isGeneratedBilingual && s.language?.toLowerCase().startsWith("vi")
      );
      setSelectedSubtitleIds(vi ? [vi.id] : [subTracks[0].id]);
      setOutputContainer("mkv");
    } else {
      setSelectedSubtitleIds([]);
      setOutputContainer(audTracks.length > 1 ? "mkv" : "mp4");
    }

    if (result.streamDownloadable === false && subTracks.length > 0) {
      setExportMode("subtitle_only");
    }
  };

  const handleAnalyze = async (
    overrideUrl?: string,
    overrideCookies?: string | null,
    overrideReferer?: string | null
  ) => {
    const clean = (overrideUrl ?? url).trim();
    if (!clean) return;
    const seq = ++probeSeqRef.current;
    const effectiveCookies =
      overrideCookies !== undefined
        ? overrideCookies
        : cookies.trim() || null;
    const effectiveReferer =
      overrideReferer !== undefined
        ? overrideReferer
        : referer.trim() || null;
    const sniffedSubs = interceptPayload?.sniffedSubtitles ?? null;

    setProbing(true);
    setInlineNotice(null);
    try {
      let result: MediaProbeResult;
      try {
        result = await tauriClient.probeMediaUrl(
          clean,
          effectiveCookies,
          effectiveReferer,
          sniffedSubs
        );
      } catch (primaryErr) {
        const fallbackRawStream = interceptPayload?.url?.trim();
        if (fallbackRawStream && fallbackRawStream !== clean) {
          setUrl(fallbackRawStream);
          result = await tauriClient.probeMediaUrl(
            fallbackRawStream,
            effectiveCookies,
            clean,
            sniffedSubs
          );
        } else {
          throw primaryErr;
        }
      }
      if (seq !== probeSeqRef.current) return;
      applyProbeDefaults(result);
    } catch (err) {
      if (seq !== probeSeqRef.current) return;
      reportError(formatIpcError(err, "Media stream probe failed"));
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
    const videoRule = currentSettings.categoryRules.find((r) => r.category === "video");
    setSaveDir(videoRule?.saveDir ?? currentSettings.defaultSaveDir);

    // Prefer user-edited initialUrl when it differs from the raw intercepted URL;
    // otherwise prefer pageUrl on watch pages so full RSC audio+subtitles load!
    const hasCustomInitialUrl =
      Boolean(initialUrl) && initialUrl !== interceptPayload?.url;
    const resolvedUrl = hasCustomInitialUrl
      ? initialUrl
      : interceptPayload?.pageUrl || initialUrl || interceptPayload?.url || "";
    const initialCookies = interceptPayload?.cookies ?? "";
    const initialReferer = interceptPayload?.referer ?? "";
    const initialUserAgent = interceptPayload?.userAgent ?? "";

    setUrl(resolvedUrl);
    setCookies(initialCookies);
    setReferer(initialReferer);
    setUserAgent(initialUserAgent);
    setProbe(null);
    setProbing(false);
    setInlineNotice(null);
    setSelectedFormatId("");
    setExportMode("muxed");
    setOutputContainer("mkv");
    setSelectedAudioIds([]);
    setSelectedSubtitleIds([]);
    setFormatTab("muxed");
    setToolStatus(null);

    void tauriClient
      .getBinaryToolsStatus()
      .then((status) => setToolStatus(status))
      .catch(() => {});

    if (resolvedUrl) {
      void handleAnalyze(
        resolvedUrl,
        initialCookies.trim() || null,
        initialReferer.trim() || null
      );
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [active, initialUrl, interceptPayload]);

  const handleInstallYtdlp = async () => {
    setInstallingYtdlp(true);
    try {
      const updated = await tauriClient.installYtdlp();
      setToolStatus(updated);
      reportSuccess(t.mediaModal.ytdlpInstalledToast);
    } catch (err) {
      reportError(formatIpcError(err, "Failed to install yt-dlp"));
    } finally {
      setInstallingYtdlp(false);
    }
  };

  const handleUpdateYtdlp = async () => {
    setUpdatingYtdlp(true);
    try {
      const updated = await tauriClient.updateYtdlp();
      setToolStatus(updated);
      reportSuccess(t.mediaModal.ytdlpUpdatedToast);
    } catch (err) {
      reportError(formatIpcError(err, "Failed to update yt-dlp"));
    } finally {
      setUpdatingYtdlp(false);
    }
  };

  const handleInstallFfmpeg = async () => {
    setInstallingFfmpeg(true);
    try {
      const updated = await tauriClient.installFfmpeg();
      setToolStatus(updated);
      reportSuccess(t.mediaModal.ffmpegInstalledToast);
    } catch (err) {
      reportError(formatIpcError(err, "Failed to install FFmpeg"));
    } finally {
      setInstallingFfmpeg(false);
    }
  };

  const handleDownloadSelectedPlaylist = async (enqueueOnly: boolean) => {
    if (!probe?.playlistEntries?.length || selectedPlaylistIds.length === 0 || submitting) return;
    const chosenEntries = probe.playlistEntries.filter((e) =>
      selectedPlaylistIds.includes(e.id)
    );
    if (chosenEntries.length === 0) return;

    setSubmitting(true);
    setInlineNotice(null);
    try {
      const isAudioOnly = exportMode === "audio_only";
      const ext = isAudioOnly ? "mp3" : "mp4";
      let firstCreated: DownloadTaskSnapshot | null = null;
      for (const entry of chosenEntries) {
        const safeTitle = (entry.title || `playlist_${entry.index}`)
          .replace(/[<>:"/\\|?*]+/g, "_")
          .slice(0, 110);
        const created = await tauriClient.addDownload({
          url: entry.url,
          fileName: `${String(entry.index).padStart(2, "0")} - ${safeTitle}.${ext}`,
          saveDir: saveDir.trim() || null,
          category: isAudioOnly ? "music" : "video",
          maxConnections: settings.defaultMaxConnections,
          startImmediately: !enqueueOnly,
          queueId: enqueueOnly ? queues[0]?.id ?? null : null,
          cookies: cookies.trim() || null,
          referer: referer.trim() || null,
          userAgent: userAgent.trim() || null,
          isMediaStream: true,
          mediaFormatId: selectedFormatId || null,
          audioOnly: isAudioOnly,
          embedSubtitles,
        });
        if (!firstCreated) firstCreated = created;
      }
      await refreshTasksAndQueues();
      if (firstCreated) {
        await onTaskCreated?.(firstCreated, enqueueOnly);
      }
    } catch (err) {
      reportError(formatIpcError(err, "Failed to enqueue playlist items"));
    } finally {
      setSubmitting(false);
    }
  };

  const handlePickSaveDir = async () => {
    try {
      const picked = await tauriClient.pickDirectory(
        saveDir,
        t.addModal.browseTitle
      );
      if (picked) {
        setSaveDir(picked);
      }
    } catch (err) {
      reportError(formatIpcError(err, "Failed to open folder picker"));
    }
  };

  const handlePaste = async () => {
    try {
      const clip = await navigator.clipboard.readText();
      if (clip && clip.trim()) {
        const clean = clip.trim();
        setUrl(clean);
        setProbe(null);
        void handleAnalyze(clean);
      }
    } catch {
      // ignore
    }
  };

  const handleSelectFormat = (fmt: MediaFormatOption) => {
    setSelectedFormatId(fmt.formatId);
    if (fmt.isAudioOnly) {
      setExportMode("audio_only");
      if (outputContainer === "mkv" || outputContainer === "mp4") {
        setOutputContainer("m4a");
      }
      if (fmt.formatId.startsWith("hls_aud_")) {
        const audId = fmt.formatId.replace(/^hls_aud_/, "");
        setSelectedAudioIds([audId]);
      }
    } else if (exportMode === "audio_only") {
      setExportMode("muxed");
      setOutputContainer(
        (probe?.subtitleTracks?.length ?? 0) > 0 || selectedAudioIds.length > 1
          ? "mkv"
          : "mp4"
      );
    }
  };

  const toggleAudioTrack = (id: string) => {
    setSelectedAudioIds((prev) =>
      prev.includes(id)
        ? prev.length > 1
          ? prev.filter((x) => x !== id)
          : prev
        : [...prev, id]
    );
  };

  const toggleSubtitleTrack = (id: string) => {
    setSelectedSubtitleIds((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]
    );
  };

  const handleQuickSaveSingleSubtitle = async (sub: MediaSubtitleTrackOption) => {
    if (!url.trim()) return;
    try {
      const safeTitle = (probe?.title || "subtitle")
        .replace(/[<>:"/\\|?*]+/g, "_")
        .slice(0, 110);
      const langSuffix = sub.language || sub.id;
      const created = await tauriClient.addDownload({
        url: url.trim(),
        fileName: `${safeTitle}.${langSuffix}.${sub.format || "srt"}`,
        saveDir: saveDir.trim() || null,
        category: "documents",
        startImmediately: true,
        cookies: cookies.trim() || null,
        referer: referer.trim() || null,
        userAgent: userAgent.trim() || null,
        isMediaStream: true,
        standaloneTrackMode: "subtitle_only",
        selectedSubtitleIds: [sub.id],
        outputContainer: "srt",
      });
      await refreshTasksAndQueues();
      selectTask(created.id);
      reportSuccess(`${t.mediaModal.downloadingSubToast} ${sub.label}`);
    } catch (err) {
      reportError(formatIpcError(err, "Failed to download subtitle"));
    }
  };

  const handleStartStreamDownload = async (enqueueOnly: boolean) => {
    if (!url.trim() || submitting) return;
    setSubmitting(true);
    setInlineNotice(null);
    try {
      const isNativeHls = probe?.engineType === "native_hls";
      const chosenFmt = probe?.formats.find((f) => f.formatId === selectedFormatId);
      const isAudioOnly = exportMode === "audio_only";
      const isSubOnly = exportMode === "subtitle_only";

      const nativeContainer: "mkv" | "mp4" | "m4a" | "mp3" | "srt" = isSubOnly
        ? "srt"
        : isAudioOnly
          ? outputContainer === "mp3"
            ? "mp3"
            : "m4a"
          : outputContainer === "mp4"
            ? "mp4"
            : "mkv";

      const ext = isNativeHls
        ? nativeContainer
        : isAudioOnly
          ? "mp3"
          : chosenFmt?.ext || "mp4";

      const safeTitle = (probe?.title || "media-stream")
        .replace(/[<>:"/\\|?*]+/g, "_")
        .slice(0, 120);

      const created = await tauriClient.addDownload({
        url: url.trim(),
        fileName: `${safeTitle}.${ext}`,
        saveDir: saveDir.trim() || null,
        category: isAudioOnly ? "music" : isSubOnly ? "documents" : "video",
        maxConnections: settings.defaultMaxConnections,
        startImmediately: !enqueueOnly,
        queueId: enqueueOnly ? queues[0]?.id ?? null : null,
        cookies: cookies.trim() || null,
        referer: referer.trim() || null,
        userAgent: userAgent.trim() || null,
        isMediaStream: true,
        mediaFormatId: selectedFormatId || null,
        audioOnly: isAudioOnly,
        embedSubtitles: isNativeHls ? selectedSubtitleIds.length > 0 : embedSubtitles,
        selectedAudioTrackIds: isNativeHls ? selectedAudioIds : null,
        selectedSubtitleIds: isNativeHls ? selectedSubtitleIds : null,
        standaloneTrackMode: isNativeHls ? exportMode : null,
        outputContainer: isNativeHls ? nativeContainer : null,
        embedChapters: isNativeHls ? embedChapters : null,
      });

      await onTaskCreated?.(created, enqueueOnly);
    } catch (err) {
      reportError(formatIpcError(err, "Failed to start media stream"));
    } finally {
      setSubmitting(false);
    }
  };

  const isNativeHls = probe?.engineType === "native_hls";
  const hasMultiTracks =
    (probe?.audioTracks?.length ?? 0) > 0 ||
    (probe?.subtitleTracks?.length ?? 0) > 0;
  const videoDownloadBlocked =
    probe?.streamDownloadable === false && exportMode !== "subtitle_only";

  const filteredFormats = (probe?.formats ?? []).filter((f) => {
    if (formatTab === "audio") return f.isAudioOnly;
    if (formatTab === "muxed") return !f.isAudioOnly;
    return true;
  });

  const formatTabs = [
    { id: "muxed" as const, label: t.mediaModal.tabMuxed, icon: null },
    {
      id: "audio" as const,
      label: t.mediaModal.tabAudio,
      icon: <Music className="w-3 h-3" />,
    },
    { id: "all" as const, label: t.mediaModal.tabAll, icon: null },
  ];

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

  return (
    <div className="flex flex-col h-full min-h-0">
      {/* Header */}
      <div
        data-tauri-drag-region={isWindow ? true : undefined}
        className={`${
          isWindow
            ? "px-4 py-2.5 glass-topbar aurora-top-beam aurora-top-beam-violet relative z-20"
            : "px-5 py-3.5 bg-elevated/45 border-b border-hairline"
        } flex flex-wrap items-center justify-between gap-2 shrink-0`}
      >
        <div
          data-tauri-drag-region={isWindow ? true : undefined}
          className="flex items-center gap-2.5 min-w-0"
        >
          <div className="w-8 h-8 rounded-lg violet-cta flex items-center justify-center shrink-0">
            <Film className="w-4 h-4" />
          </div>
          <div
            data-tauri-drag-region={isWindow ? true : undefined}
            className="min-w-0"
          >
            <div
              data-tauri-drag-region={isWindow ? true : undefined}
              className="flex items-center gap-2 flex-wrap"
            >
              <h2
                data-tauri-drag-region={isWindow ? true : undefined}
                className="text-sm font-bold tracking-tight text-fg truncate"
              >
                {t.mediaModal.title}
              </h2>
              {sourceLabel && (
                <span className="px-2 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-violet/15 text-violet border border-violet/35">
                  {sourceLabel}
                </span>
              )}
              {isNativeHls && (
                <span className="px-2 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-emerald/15 text-emerald border border-emerald/35 flex items-center gap-1">
                  <ShieldCheck className="w-3 h-3" />
                  {t.mediaModal.nativeHlsBadge}
                </span>
              )}
            </div>
            {!isWindow && (
              <p className="text-[11px] text-fg-muted">{t.mediaModal.subtitle}</p>
            )}
          </div>
        </div>

        <div className="flex items-center gap-1.5 font-mono text-[10.5px] shrink-0">
          {toolStatus === null ? (
            <span className="px-2.5 py-0.5 rounded-full glass-pill text-fg-muted flex items-center gap-1">
              <Loader2 className="w-3 h-3 animate-spin" />
              yt-dlp...
            </span>
          ) : toolStatus.ytdlpAvailable ? (
            <button
              type="button"
              disabled={updatingYtdlp}
              onClick={() => void handleUpdateYtdlp()}
              title={t.mediaModal.updateYtdlp}
              className="px-2.5 py-0.5 rounded-full bg-emerald/14 hover:bg-emerald/22 text-emerald border border-emerald/30 flex items-center gap-1 cursor-pointer disabled:opacity-60"
            >
              {updatingYtdlp ? (
                <Loader2 className="w-3 h-3 animate-spin" />
              ) : (
                <CheckCircle2 className="w-3 h-3" />
              )}
              <span>
                {updatingYtdlp ? t.mediaModal.updatingYtdlp : t.mediaModal.ytdlpReady}
              </span>
            </button>
          ) : (
            <button
              type="button"
              disabled={installingYtdlp}
              onClick={() => void handleInstallYtdlp()}
              className="px-2.5 py-1 rounded-lg bg-amber hover:bg-amber/90 text-white dark:text-slate-950 font-bold flex items-center gap-1 cursor-pointer"
            >
              {installingYtdlp ? (
                <Loader2 className="w-3 h-3 animate-spin" />
              ) : (
                <Wrench className="w-3 h-3" />
              )}
              <span>
                {installingYtdlp
                  ? t.mediaModal.installingYtdlp
                  : t.mediaModal.installYtdlp}
              </span>
            </button>
          )}

          {toolStatus === null ? (
            <span className="px-2.5 py-0.5 rounded-full glass-pill text-fg-muted">
              ffmpeg...
            </span>
          ) : toolStatus.ffmpegAvailable ? (
            <span className="px-2.5 py-0.5 rounded-full border bg-violet/15 text-violet border-violet/35">
              {t.mediaModal.ffmpegReady}
            </span>
          ) : (
            <button
              type="button"
              disabled={installingFfmpeg}
              onClick={() => void handleInstallFfmpeg()}
              className="px-2.5 py-1 rounded-lg bg-amber hover:bg-amber/90 text-white dark:text-slate-950 font-bold flex items-center gap-1 cursor-pointer disabled:opacity-60"
            >
              {installingFfmpeg ? (
                <Loader2 className="w-3 h-3 animate-spin" />
              ) : (
                <Wrench className="w-3 h-3" />
              )}
              <span>
                {installingFfmpeg
                  ? t.mediaModal.installingFfmpeg
                  : t.mediaModal.installFfmpeg}
              </span>
            </button>
          )}

          {isWindow && onSwitchToDirect && (
            <button
              type="button"
              onClick={() => onSwitchToDirect(url)}
              className="px-2 py-1 rounded-lg glass-card-interactive text-aurora-cyan font-sans text-[11px] font-semibold flex items-center gap-1 cursor-pointer"
            >
              <FileDown className="w-3 h-3" />
              <span>{t.captureDialog.switchToDirect}</span>
            </button>
          )}

          {isWindow ? (
            <WindowControls compact hideMaximize />
          ) : (
            <button
              type="button"
              onClick={onCancel}
              className="p-1.5 rounded-lg hover:bg-subtle/70 text-fg-muted hover:text-fg transition-colors cursor-pointer"
            >
              <X className="w-4 h-4" />
            </button>
          )}
        </div>
      </div>

      {/* Scrollable Body */}
      <div
        className={`flex-1 flex flex-col gap-4 overflow-y-auto min-h-0 ${
          isWindow ? "p-4" : "p-5 max-h-[74vh]"
        }`}
      >
        {inlineNotice && (
          <div
            className={`p-3 rounded-xl border text-xs flex items-start gap-2 ${
              inlineNotice.tone === "error"
                ? "bg-crimson/12 border-crimson/35 text-crimson"
                : "bg-emerald/12 border-emerald/35 text-emerald"
            }`}
          >
            {inlineNotice.tone === "error" ? (
              <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" />
            ) : (
              <CheckCircle2 className="w-4 h-4 shrink-0 mt-0.5" />
            )}
            <span className="font-mono text-[11px] break-words">
              {inlineNotice.text}
            </span>
          </div>
        )}

        {/* Stream URL Ingestion Bar */}
        <div className="flex flex-col sm:flex-row items-stretch gap-2">
          <div className="flex-1 flex items-center gap-2 glass-input glass-input-violet rounded-xl px-3 py-2 min-w-0">
            <Sparkles className="w-4 h-4 text-violet shrink-0" />
            <input
              type="url"
              value={url}
              onChange={(e) => {
                setUrl(e.target.value);
                setProbe(null);
                setSelectedFormatId("");
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  void handleAnalyze();
                }
              }}
              placeholder={t.mediaModal.urlPlaceholder}
              className="w-full bg-transparent font-mono text-xs text-fg focus:outline-none"
            />
            <button
              type="button"
              onClick={() => void handlePaste()}
              className="px-2.5 py-1 rounded-lg glass-card-interactive text-[11px] text-fg-secondary hover:text-fg flex items-center gap-1 shrink-0 cursor-pointer"
            >
              <ClipboardPaste className="w-3 h-3" />
              <span>{t.addModal.pasteBtn}</span>
            </button>
          </div>

          <button
            type="button"
            disabled={probing || !url.trim()}
            onClick={() => void handleAnalyze()}
            className="px-4 py-2 rounded-xl violet-cta disabled:opacity-50 text-xs font-semibold flex items-center justify-center gap-1.5 cursor-pointer shrink-0"
          >
            {probing ? (
              <Loader2 className="w-4 h-4 animate-spin" />
            ) : (
              <Film className="w-4 h-4" />
            )}
            <span>{probing ? t.mediaModal.analyzing : t.mediaModal.analyzeBtn}</span>
          </button>
        </div>

        {!probe ? (
          <div className="py-10 rounded-2xl glass-card border-dashed text-center px-6">
            <div className="w-12 h-12 rounded-2xl bg-violet/14 border border-violet/30 flex items-center justify-center mx-auto mb-3">
              {probing ? (
                <Loader2 className="w-6 h-6 text-violet animate-spin" />
              ) : (
                <Film className="w-6 h-6 text-violet" />
              )}
            </div>
            <p className="text-xs text-fg-muted max-w-md mx-auto">
              {probing ? t.mediaModal.analyzing : t.mediaModal.emptyHint}
            </p>
          </div>
        ) : (
          <div className="flex flex-col gap-3">
            {probe.streamWarning && (
              <div className="p-3 rounded-xl bg-amber/12 border border-amber/40 text-fg flex flex-col sm:flex-row sm:items-start justify-between gap-2.5">
                <div className="flex items-start gap-2.5 min-w-0">
                  <AlertTriangle className="w-4 h-4 text-amber shrink-0 mt-0.5" />
                  <div className="min-w-0 space-y-1">
                    <div className="text-xs font-bold text-amber">
                      {t.mediaModal.streamProtectedTitle}
                    </div>
                    <p className="text-[11.5px] text-fg-secondary leading-relaxed break-words">
                      {probe.streamWarning}
                    </p>
                  </div>
                </div>
                {(probe.subtitleTracks?.length ?? 0) > 0 &&
                  exportMode !== "subtitle_only" && (
                    <button
                      type="button"
                      onClick={() => setExportMode("subtitle_only")}
                      className="px-2.5 py-1.5 rounded-lg bg-cobalt/15 hover:bg-cobalt text-cobalt-hover hover:text-white border border-cobalt/35 text-[11px] font-semibold flex items-center gap-1.5 shrink-0 transition-colors cursor-pointer self-start"
                    >
                      <Subtitles className="w-3.5 h-3.5" />
                      <span>{t.mediaModal.switchSubtitleOnlyBtn}</span>
                    </button>
                  )}
              </div>
            )}

            <div className="grid grid-cols-1 lg:grid-cols-12 gap-4 items-start">
            {/* Left Metadata & Output Settings Card (5 cols) */}
            <div className="lg:col-span-5 rounded-2xl glass-card p-3.5 flex flex-col gap-3">
              <div className="relative aspect-video rounded-xl bg-[var(--bg-input)] border border-hairline overflow-hidden flex items-center justify-center">
                {probe.thumbnailUrl ? (
                  <img
                    src={probe.thumbnailUrl}
                    alt={probe.title}
                    className="w-full h-full object-cover"
                  />
                ) : (
                  <div className="flex flex-col items-center gap-1.5 text-violet">
                    <Film className="w-10 h-10 opacity-85" />
                    <span className="font-mono text-[10px] uppercase tracking-wider">
                      4K HDR STREAM READY
                    </span>
                  </div>
                )}
                {probe.durationSeconds !== null && (
                  <span className="absolute bottom-2 right-2 px-2 py-0.5 rounded-md bg-black/75 backdrop-blur-md border border-white/15 text-white font-mono text-[10px] tabular-nums">
                    {formatDuration(probe.durationSeconds)}
                  </span>
                )}
              </div>

              <div>
                <h3 className="text-xs font-bold text-fg line-clamp-2 leading-snug">
                  {probe.title}
                </h3>
                {probe.uploader && (
                  <p className="text-[11px] font-mono text-fg-muted mt-1">
                    {probe.uploader}
                  </p>
                )}
              </div>

              {(probe.chapters?.length ?? 0) > 1 ? (
                <div className="px-2.5 py-1.5 rounded-lg bg-violet/15 border border-violet/35 text-xs text-violet flex items-center justify-between gap-2 font-medium">
                  <div className="flex items-center gap-1.5">
                    <ListVideo className="w-4 h-4 shrink-0" />
                    <span>
                      {t.mediaModal.embedChapters}:{" "}
                      <strong>{probe.chapters?.length}</strong>{" "}
                      {t.mediaModal.episodesUnit}
                    </span>
                  </div>
                  <GlassSwitch
                    size="sm"
                    tone="violet"
                    checked={embedChapters}
                    onChange={setEmbedChapters}
                  />
                </div>
              ) : (
                probe.isPlaylist && (
                  <div className="px-2.5 py-1.5 rounded-lg bg-violet/15 border border-violet/35 text-xs text-violet flex items-center gap-1.5 font-medium">
                    <ListVideo className="w-4 h-4 shrink-0" />
                    <span>
                      {t.mediaModal.playlistDetected}{" "}
                      <strong>{probe.playlistCount ?? "?"}</strong>{" "}
                      {t.mediaModal.videosUnit}
                    </span>
                  </div>
                )
              )}

              {/* Export Mode & Container Controls */}
              <div className="flex flex-col gap-2.5 pt-2.5 border-t border-hairline text-xs">
                {hasMultiTracks ? (
                  <>
                    <div className="flex flex-col gap-1.5">
                      <span className="text-[11px] font-semibold text-fg-secondary">
                        {t.mediaModal.exportModeLabel}
                      </span>
                      <div className="grid grid-cols-1 gap-1.5">
                        {(
                          [
                            {
                              id: "muxed" as const,
                              label: t.mediaModal.modeMuxed,
                              icon: <Film className="w-3.5 h-3.5 text-violet" />,
                            },
                            {
                              id: "audio_only" as const,
                              label: t.mediaModal.modeAudioOnly,
                              icon: <Headphones className="w-3.5 h-3.5 text-emerald" />,
                            },
                            ...(probe.subtitleTracks && probe.subtitleTracks.length > 0
                              ? [
                                  {
                                    id: "subtitle_only" as const,
                                    label: t.mediaModal.modeSubtitleOnly,
                                    icon: <Subtitles className="w-3.5 h-3.5 text-cobalt" />,
                                  },
                                ]
                              : []),
                          ] as const
                        ).map((m) => {
                          const activeMode = exportMode === m.id;
                          return (
                            <button
                              key={m.id}
                              type="button"
                              onClick={() => {
                                setExportMode(m.id);
                                if (m.id === "audio_only") {
                                  setOutputContainer("m4a");
                                } else if (m.id === "muxed") {
                                  setOutputContainer(
                                    selectedAudioIds.length > 1 ||
                                      selectedSubtitleIds.length > 0
                                      ? "mkv"
                                      : "mp4"
                                  );
                                }
                              }}
                              className={`px-3 py-2 rounded-xl border text-left flex items-center gap-2 transition-all cursor-pointer ${
                                activeMode
                                  ? "bg-violet/15 border-violet/60 text-fg font-semibold shadow-xs"
                                  : "glass-card-interactive text-fg-secondary"
                              }`}
                            >
                              {m.icon}
                              <span className="truncate">{m.label}</span>
                            </button>
                          );
                        })}
                      </div>
                    </div>

                    {exportMode !== "subtitle_only" && (
                      <div className="flex items-center justify-between gap-2 pt-1">
                        <span className="text-[11px] text-fg-muted">
                          {t.mediaModal.containerLabel}
                        </span>
                        <div className="flex items-center gap-1 glass-pill p-0.5 rounded-lg font-mono text-[11px]">
                          {(exportMode === "audio_only"
                            ? (["m4a", "mp3"] as const)
                            : (["mkv", "mp4"] as const)
                          ).map((extOpt) => (
                            <button
                              key={extOpt}
                              type="button"
                              onClick={() => setOutputContainer(extOpt)}
                              className={`px-2.5 py-1 rounded-md uppercase font-bold cursor-pointer transition-colors ${
                                outputContainer === extOpt
                                  ? "bg-[var(--btn-violet-bg)] text-white"
                                  : "text-fg-muted hover:text-fg"
                              }`}
                            >
                              .{extOpt}
                            </button>
                          ))}
                        </div>
                      </div>
                    )}
                  </>
                ) : (
                  <>
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-fg-secondary">{t.mediaModal.embedSubs}</span>
                      <GlassSwitch
                        size="sm"
                        tone="violet"
                        checked={embedSubtitles}
                        onChange={setEmbedSubtitles}
                      />
                    </div>
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-fg-secondary">
                        {t.mediaModal.audioOnlyMode}
                      </span>
                      <GlassSwitch
                        size="sm"
                        tone="violet"
                        checked={exportMode === "audio_only"}
                        onChange={(v) => setExportMode(v ? "audio_only" : "muxed")}
                      />
                    </div>
                  </>
                )}

                <div className="flex flex-col gap-1 mt-1">
                  <span className="text-[11px] text-fg-muted">
                    {t.mediaModal.saveDirLabel}
                  </span>
                  <div className="flex items-center gap-1.5">
                    <input
                      type="text"
                      value={saveDir}
                      onChange={(e) => setSaveDir(e.target.value)}
                      className="flex-1 min-w-0 glass-input glass-input-violet rounded-lg px-2.5 py-1.5 font-mono text-[11px] text-fg focus:outline-none"
                    />
                    <button
                      type="button"
                      onClick={() => void handlePickSaveDir()}
                      title={t.addModal.browseTitle}
                      className="px-2.5 py-1.5 rounded-lg glass-card-interactive text-[11px] font-medium text-fg flex items-center gap-1 shrink-0 cursor-pointer"
                    >
                      <FolderOpen className="w-3.5 h-3.5 text-aurora-cyan" />
                      <span>{t.addModal.browseBtn}</span>
                    </button>
                  </div>
                </div>

                <input
                  type="text"
                  value={cookies}
                  onChange={(e) => setCookies(e.target.value)}
                  placeholder={t.mediaModal.cookiesPlaceholder}
                  className="glass-input glass-input-violet rounded-lg px-2.5 py-1.5 font-mono text-[11px] text-fg placeholder:text-fg-muted focus:outline-none"
                />
              </div>
            </div>

            {/* Right Multi-Track Matrix (7 cols) */}
            <div className="lg:col-span-7 flex flex-col gap-3">
              {/* 1. Video Quality Formats (hidden when subtitle_only) */}
              {exportMode !== "subtitle_only" && (
                <div className="rounded-2xl glass-card p-3.5 flex flex-col gap-2.5">
                  <div className="flex items-center gap-1 glass-pill p-0.5 rounded-xl w-fit text-xs">
                    {formatTabs.map((item) => {
                      const activeTab = formatTab === item.id;
                      return (
                        <button
                          key={item.id}
                          type="button"
                          onClick={() => setFormatTab(item.id)}
                          className={`relative px-3 py-1 rounded-lg font-medium flex items-center gap-1 transition-colors cursor-pointer ${
                            activeTab
                              ? "text-white font-semibold"
                              : "text-fg-muted hover:text-fg"
                          }`}
                        >
                          {activeTab && (
                            <motion.span
                              layoutId={`media-format-tab-${variant}`}
                              transition={{
                                type: "spring",
                                stiffness: 520,
                                damping: 35,
                              }}
                              className="absolute inset-0 rounded-lg violet-cta"
                            />
                          )}
                          {item.icon && <span className="relative z-10">{item.icon}</span>}
                          <span className="relative z-10">{item.label}</span>
                        </button>
                      );
                    })}
                  </div>

                  <div className="flex flex-col gap-1.5 max-h-44 overflow-y-auto pr-0.5">
                    {filteredFormats.map((fmt) => {
                      const selected = fmt.formatId === selectedFormatId;
                      return (
                        <div
                          key={fmt.formatId}
                          onClick={() => handleSelectFormat(fmt)}
                          className={`p-2.5 rounded-xl border flex items-center justify-between gap-3 cursor-pointer ${
                            selected
                              ? "bg-violet/14 border-violet/55 text-fg"
                              : "glass-card-interactive text-fg-secondary"
                          }`}
                        >
                          <div className="min-w-0">
                            <div className="flex items-center gap-2">
                              <span className="font-bold text-xs text-fg">
                                {fmt.label ||
                                  `${fmt.resolution} (${fmt.ext.toUpperCase()})`}
                              </span>
                              <span className="px-1.5 py-0.5 rounded-md text-[10px] font-mono uppercase bg-violet/15 border border-violet/30 text-violet font-semibold">
                                {isNativeHls && !fmt.isAudioOnly
                                  ? outputContainer
                                  : fmt.ext}
                              </span>
                              {fmt.fps && (
                                <span className="text-[10px] font-mono text-emerald font-semibold">
                                  {fmt.fps}fps
                                </span>
                              )}
                            </div>
                            <div className="text-[10.5px] font-mono text-fg-muted mt-0.5">
                              {fmt.vcodec ? `Video: ${fmt.vcodec}` : "Audio Stream"}
                              {fmt.acodec ? ` • ${fmt.acodec}` : ""}
                            </div>
                          </div>

                          <div className="text-right font-mono text-xs tabular-nums shrink-0">
                            <span className="font-bold text-fg">
                              {formatBytes(fmt.filesizeApprox)}
                            </span>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                </div>
              )}

              {/* 2. Multi-Select Voiceover / Audio Renditions Card */}
              {probe.audioTracks &&
                probe.audioTracks.length > 0 &&
                exportMode !== "subtitle_only" && (
                  <div className="rounded-2xl glass-card p-3.5 flex flex-col gap-2">
                    <div className="flex items-center justify-between gap-2">
                      <div className="flex items-center gap-1.5 text-xs font-bold text-fg">
                        <Headphones className="w-3.5 h-3.5 text-emerald" />
                        <span>{t.mediaModal.voiceoverTitle}</span>
                        <span className="px-1.5 py-0.5 rounded-full text-[10px] font-mono bg-emerald/15 text-emerald">
                          {selectedAudioIds.length}/{probe.audioTracks.length}
                        </span>
                      </div>
                      {probe.audioTracks.length > 1 && exportMode === "muxed" && (
                        <button
                          type="button"
                          onClick={() =>
                            setSelectedAudioIds(probe.audioTracks!.map((a) => a.id))
                          }
                          className="text-[11px] text-emerald hover:underline font-medium cursor-pointer"
                        >
                          {t.mediaModal.selectAllTracks}
                        </button>
                      )}
                    </div>

                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-1.5">
                      {probe.audioTracks.map((aud) => {
                        const checked = selectedAudioIds.includes(aud.id);
                        return (
                          <button
                            key={aud.id}
                            type="button"
                            onClick={() => {
                              if (exportMode === "audio_only") {
                                setSelectedAudioIds([aud.id]);
                              } else {
                                toggleAudioTrack(aud.id);
                              }
                            }}
                            className={`p-2 rounded-xl border text-left flex items-center justify-between gap-2 transition-all cursor-pointer ${
                              checked
                                ? "bg-emerald/14 border-emerald/55 text-fg"
                                : "glass-card-interactive text-fg-secondary"
                            }`}
                          >
                            <div className="flex items-center gap-2 min-w-0">
                              {checked ? (
                                <CheckSquare className="w-3.5 h-3.5 text-emerald shrink-0" />
                              ) : (
                                <Square className="w-3.5 h-3.5 text-fg-muted shrink-0" />
                              )}
                              <span className="text-xs font-semibold truncate">
                                {aud.label}
                              </span>
                            </div>
                            <div className="flex items-center gap-1 shrink-0">
                              {aud.isDefault && (
                                <span className="px-1.5 py-0.5 rounded text-[9.5px] font-mono bg-emerald/20 text-emerald">
                                  {t.mediaModal.defaultTrackBadge}
                                </span>
                              )}
                              {aud.language && (
                                <span className="px-1.5 py-0.5 rounded text-[9.5px] font-mono uppercase bg-subtle text-fg-muted">
                                  {aud.language}
                                </span>
                              )}
                            </div>
                          </button>
                        );
                      })}
                    </div>
                  </div>
                )}

              {/* 3. Multi-Select External Subtitles & Bilingual .SRT Card */}
              {probe.subtitleTracks &&
                probe.subtitleTracks.length > 0 &&
                exportMode !== "audio_only" && (
                  <div className="rounded-2xl glass-card p-3.5 flex flex-col gap-2">
                    <div className="flex items-center justify-between gap-2">
                      <div className="flex items-center gap-1.5 text-xs font-bold text-fg">
                        <Subtitles className="w-3.5 h-3.5 text-cobalt-hover" />
                        <span>{t.mediaModal.subtitlesTitle}</span>
                        <span className="px-1.5 py-0.5 rounded-full text-[10px] font-mono bg-cobalt/15 text-cobalt-hover">
                          {selectedSubtitleIds.length}/{probe.subtitleTracks.length}
                        </span>
                      </div>
                      <button
                        type="button"
                        onClick={() =>
                          setSelectedSubtitleIds(probe.subtitleTracks!.map((s) => s.id))
                        }
                        className="text-[11px] text-cobalt-hover hover:underline font-medium cursor-pointer"
                      >
                        {t.mediaModal.selectAllTracks}
                      </button>
                    </div>

                    <div className="flex flex-col gap-1.5">
                      {probe.subtitleTracks.map((sub) => {
                        const checked = selectedSubtitleIds.includes(sub.id);
                        return (
                          <div
                            key={sub.id}
                            className={`p-2 rounded-xl border flex items-center justify-between gap-2 transition-all ${
                              checked
                                ? "bg-cobalt/14 border-cobalt/55 text-fg"
                                : "glass-card-interactive text-fg-secondary"
                            }`}
                          >
                            <button
                              type="button"
                              onClick={() => toggleSubtitleTrack(sub.id)}
                              className="flex items-center gap-2 min-w-0 flex-1 text-left cursor-pointer"
                            >
                              {checked ? (
                                <CheckSquare className="w-3.5 h-3.5 text-cobalt shrink-0" />
                              ) : (
                                <Square className="w-3.5 h-3.5 text-fg-muted shrink-0" />
                              )}
                              <span className="text-xs font-semibold truncate">
                                {sub.label}
                              </span>
                              {sub.isGeneratedBilingual && (
                                <span className="px-1.5 py-0.5 rounded text-[9.5px] font-mono bg-violet/20 text-violet shrink-0">
                                  {t.mediaModal.bilingualAutoBadge}
                                </span>
                              )}
                            </button>

                            <div className="flex items-center gap-1.5 shrink-0">
                              <span className="px-1.5 py-0.5 rounded text-[9.5px] font-mono uppercase bg-subtle text-fg-muted">
                                .{sub.format}
                              </span>
                              <button
                                type="button"
                                onClick={() => void handleQuickSaveSingleSubtitle(sub)}
                                className="px-2 py-1 rounded-lg bg-cobalt/18 hover:bg-cobalt text-cobalt-hover hover:text-white text-[10.5px] font-semibold flex items-center gap-1 transition-colors cursor-pointer"
                              >
                                <Download className="w-3 h-3" />
                                <span>{t.mediaModal.quickDownloadSrt}</span>
                              </button>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                )}

              {/* 4. Interactive Playlist Selector (P1-01) */}
              {probe.isPlaylist &&
                probe.playlistEntries &&
                probe.playlistEntries.length > 0 && (
                  <div className="rounded-2xl glass-card p-3.5 flex flex-col gap-2.5">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex items-center gap-1.5 text-xs font-bold text-fg">
                        <ListVideo className="w-3.5 h-3.5 text-violet" />
                        <span>{t.mediaModal.playlistSelectTitle}</span>
                        <span className="px-1.5 py-0.5 rounded-full text-[10px] font-mono bg-violet/15 text-violet">
                          {selectedPlaylistIds.length}/{probe.playlistEntries.length}{" "}
                          {t.mediaModal.playlistSelectedCount}
                        </span>
                      </div>
                      <div className="flex items-center gap-2 text-[11px]">
                        <button
                          type="button"
                          onClick={() =>
                            setSelectedPlaylistIds(
                              probe.playlistEntries!.map((e) => e.id)
                            )
                          }
                          className="text-cobalt-hover hover:underline cursor-pointer"
                        >
                          {t.batchModal.selectAll}
                        </button>
                        <button
                          type="button"
                          onClick={() => setSelectedPlaylistIds([])}
                          className="text-fg-muted hover:text-fg hover:underline cursor-pointer"
                        >
                          {t.batchModal.deselectAll}
                        </button>
                      </div>
                    </div>

                    <input
                      type="text"
                      value={playlistFilter}
                      onChange={(e) => setPlaylistFilter(e.target.value)}
                      placeholder={t.mediaModal.playlistSearchPlaceholder}
                      className="glass-input rounded-lg px-2.5 py-1.5 text-xs text-fg focus:outline-none"
                    />

                    <div className="flex flex-col gap-1 max-h-48 overflow-y-auto pr-0.5">
                      {probe.playlistEntries
                        .filter(
                          (ent) =>
                            !playlistFilter.trim() ||
                            ent.title
                              .toLowerCase()
                              .includes(playlistFilter.trim().toLowerCase())
                        )
                        .map((ent) => {
                          const checked = selectedPlaylistIds.includes(ent.id);
                          return (
                            <button
                              key={ent.id}
                              type="button"
                              onClick={() =>
                                setSelectedPlaylistIds((prev) =>
                                  prev.includes(ent.id)
                                    ? prev.filter((x) => x !== ent.id)
                                    : [...prev, ent.id]
                                )
                              }
                              className={`p-2 rounded-lg border flex items-center justify-between gap-2 text-left transition-colors cursor-pointer ${
                                checked
                                  ? "bg-violet/14 border-violet/45 text-fg"
                                  : "glass-card-interactive text-fg-secondary"
                              }`}
                            >
                              <div className="flex items-center gap-2 min-w-0">
                                {checked ? (
                                  <CheckSquare className="w-3.5 h-3.5 text-violet shrink-0" />
                                ) : (
                                  <Square className="w-3.5 h-3.5 text-fg-muted shrink-0" />
                                )}
                                <span className="font-mono text-[10px] text-fg-muted shrink-0">
                                  #{ent.index}
                                </span>
                                <span className="text-xs truncate">{ent.title}</span>
                              </div>
                              {ent.durationSeconds != null && (
                                <span className="font-mono text-[10px] text-fg-muted shrink-0">
                                  {formatDuration(ent.durationSeconds)}
                                </span>
                              )}
                            </button>
                          );
                        })}
                    </div>

                    <div className="flex items-center justify-end gap-2 pt-1">
                      <button
                        type="button"
                        disabled={submitting || selectedPlaylistIds.length === 0}
                        onClick={() => void handleDownloadSelectedPlaylist(true)}
                        className="px-3 py-1.5 rounded-lg glass-card-interactive text-xs font-medium text-fg disabled:opacity-45 cursor-pointer"
                      >
                        {t.mediaModal.enqueueStream} ({selectedPlaylistIds.length})
                      </button>
                      <button
                        type="button"
                        disabled={submitting || selectedPlaylistIds.length === 0}
                        onClick={() => void handleDownloadSelectedPlaylist(false)}
                        className="px-3.5 py-1.5 rounded-lg violet-cta text-xs font-semibold disabled:opacity-45 cursor-pointer"
                      >
                        {t.mediaModal.playlistDownloadSelected} ({selectedPlaylistIds.length})
                      </button>
                    </div>
                  </div>
                )}
            </div>
          </div>
          </div>
        )}
      </div>

      {/* Pinned Footer Action Bar */}
      <div
        className={`${
          isWindow
            ? "px-4 py-2.5 glass-drawer relative z-20"
            : "px-5 py-3.5 bg-elevated/35 border-t border-hairline"
        } flex flex-wrap items-center justify-between gap-2 shrink-0`}
      >
        <button
          type="button"
          onClick={onCancel}
          className="px-3.5 py-1.5 rounded-lg glass-card-interactive text-xs text-fg-secondary hover:text-fg cursor-pointer"
        >
          {t.addModal.cancel}
        </button>

        <div className="flex items-center gap-2">
          <button
            type="button"
            disabled={submitting || !url.trim() || videoDownloadBlocked}
            title={
              videoDownloadBlocked ? t.mediaModal.streamUnavailableCtaHint : undefined
            }
            onClick={() => void handleStartStreamDownload(true)}
            className="px-3.5 py-1.5 rounded-lg glass-card-interactive text-xs font-medium text-fg cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
          >
            {t.mediaModal.enqueueStream}
          </button>
          <button
            type="button"
            disabled={submitting || !url.trim() || videoDownloadBlocked}
            title={
              videoDownloadBlocked ? t.mediaModal.streamUnavailableCtaHint : undefined
            }
            onClick={() => void handleStartStreamDownload(false)}
            className="px-4 py-1.5 rounded-lg violet-cta disabled:opacity-45 disabled:cursor-not-allowed text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
          >
            <Download className="w-3.5 h-3.5" />
            <span>{t.mediaModal.downloadStream}</span>
          </button>
        </div>
      </div>
    </div>
  );
};
