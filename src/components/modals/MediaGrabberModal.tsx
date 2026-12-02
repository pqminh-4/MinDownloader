import React, { useEffect, useRef, useState } from "react";
import { motion } from "motion/react";
import {
  CheckCircle2,
  ClipboardPaste,
  Download,
  Film,
  ListVideo,
  Loader2,
  Music,
  Sparkles,
  Wrench,
  X,
} from "lucide-react";
import type {
  BinaryToolStatus,
  MediaFormatOption,
  MediaProbeResult,
} from "../../types/ipc";
import { useI18n } from "../../hooks/useI18n";
import { tauriClient } from "../../services/tauriClient";
import { useStudioStore } from "../../stores/useStudioStore";
import {
  formatBytes,
  formatDuration,
  formatIpcError,
} from "../../utils/formatters";
import { GlassModal } from "../ui/GlassModal";
import { GlassSwitch } from "../ui/GlassSwitch";
import { handleSpotlightMove } from "../ui/spotlight";

export const MediaGrabberModal: React.FC = () => {
  const { t } = useI18n();

  const mediaModal = useStudioStore((s) => s.mediaModal);
  const closeMediaModal = useStudioStore((s) => s.closeMediaModal);
  const settings = useStudioStore((s) => s.settings);
  const queues = useStudioStore((s) => s.queues);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const selectTask = useStudioStore((s) => s.selectTask);
  const pushToast = useStudioStore((s) => s.pushToast);

  const [url, setUrl] = useState("");
  const [cookies, setCookies] = useState("");
  const [referer, setReferer] = useState("");
  const [userAgent, setUserAgent] = useState("");
  const [saveDir, setSaveDir] = useState(settings.defaultSaveDir);
  const [formatTab, setFormatTab] = useState<"muxed" | "audio" | "all">("muxed");
  const [selectedFormatId, setSelectedFormatId] = useState<string>("");
  const [embedSubtitles, setEmbedSubtitles] = useState(true);
  const [audioOnly, setAudioOnly] = useState(false);

  const [toolStatus, setToolStatus] = useState<BinaryToolStatus | null>(null);
  const [installingYtdlp, setInstallingYtdlp] = useState(false);
  const [probing, setProbing] = useState(false);
  const [probe, setProbe] = useState<MediaProbeResult | null>(null);
  const [submitting, setSubmitting] = useState(false);

  const probeSeqRef = useRef(0);

  const handleAnalyze = async (
    overrideUrl?: string,
    overrideCookies?: string | null
  ) => {
    const clean = (overrideUrl ?? url).trim();
    if (!clean) return;
    const seq = ++probeSeqRef.current;
    const effectiveCookies =
      overrideCookies !== undefined
        ? overrideCookies
        : cookies.trim() || null;

    setProbing(true);
    try {
      const result = await tauriClient.probeMediaUrl(clean, effectiveCookies);
      if (seq !== probeSeqRef.current) return;
      setProbe(result);
      if (result.formats.length > 0) {
        setSelectedFormatId(result.formats[0].formatId);
        setAudioOnly(result.formats[0].isAudioOnly);
      } else {
        setSelectedFormatId("");
      }
    } catch (err) {
      if (seq !== probeSeqRef.current) return;
      pushToast("error", formatIpcError(err, "Media stream probe failed"));
    } finally {
      if (seq === probeSeqRef.current) {
        setProbing(false);
      }
    }
  };

  useEffect(() => {
    if (!mediaModal.open) {
      probeSeqRef.current += 1;
      setProbing(false);
      return;
    }

    probeSeqRef.current += 1;
    const videoRule = settings.categoryRules.find((r) => r.category === "video");
    setSaveDir(videoRule?.saveDir ?? settings.defaultSaveDir);
    const initialUrl = mediaModal.initialUrl || "";
    const initialCookies = mediaModal.interceptPayload?.cookies ?? "";
    const initialReferer = mediaModal.interceptPayload?.referer ?? "";
    const initialUserAgent = mediaModal.interceptPayload?.userAgent ?? "";

    setUrl(initialUrl);
    setCookies(initialCookies);
    setReferer(initialReferer);
    setUserAgent(initialUserAgent);
    setProbe(null);
    setProbing(false);
    setSelectedFormatId("");
    setAudioOnly(false);
    setFormatTab("muxed");
    setToolStatus(null);

    void tauriClient
      .getBinaryToolsStatus()
      .then((status) => setToolStatus(status))
      .catch(() => {});

    if (initialUrl) {
      void handleAnalyze(initialUrl, initialCookies.trim() || null);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mediaModal.open, mediaModal.initialUrl, mediaModal.interceptPayload]);

  const handleInstallYtdlp = async () => {
    setInstallingYtdlp(true);
    try {
      const updated = await tauriClient.installYtdlp();
      setToolStatus(updated);
      pushToast("success", "yt-dlp installed & activated!");
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to install yt-dlp"));
    } finally {
      setInstallingYtdlp(false);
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
    setAudioOnly(fmt.isAudioOnly);
  };

  const handleStartStreamDownload = async (enqueueOnly: boolean) => {
    if (!url.trim()) return;
    setSubmitting(true);
    try {
      const chosenFmt = probe?.formats.find((f) => f.formatId === selectedFormatId);
      const ext = audioOnly ? "mp3" : chosenFmt?.ext || "mp4";
      const safeTitle = (probe?.title || "media-stream")
        .replace(/[<>:"/\\|?*]+/g, "_")
        .slice(0, 120);

      const created = await tauriClient.addDownload({
        url: url.trim(),
        fileName: `${safeTitle}.${ext}`,
        saveDir: saveDir.trim() || null,
        category: audioOnly ? "music" : "video",
        maxConnections: settings.defaultMaxConnections,
        startImmediately: !enqueueOnly,
        queueId: enqueueOnly ? queues[0]?.id ?? null : null,
        cookies: cookies.trim() || null,
        referer: referer.trim() || null,
        userAgent: userAgent.trim() || null,
        isMediaStream: true,
        mediaFormatId: selectedFormatId || null,
        audioOnly,
        embedSubtitles,
      });

      await refreshTasksAndQueues();
      selectTask(created.id);
      closeMediaModal();
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to start media stream"));
    } finally {
      setSubmitting(false);
    }
  };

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

  return (
    <GlassModal
      open={mediaModal.open}
      onClose={closeMediaModal}
      maxWidthClass="max-w-4xl"
      accent="violet"
    >
      {/* Header */}
      <div className="px-5 py-3.5 bg-elevated/45 border-b border-hairline flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2.5">
          <div className="w-8 h-8 rounded-lg bg-gradient-to-br from-violet-500 via-purple-500 to-fuchsia-500 text-white flex items-center justify-center shadow-[0_0_16px_rgba(168,85,247,0.5)] ring-1 ring-white/25">
            <Film className="w-4 h-4" />
          </div>
          <div>
            <h2 className="text-sm font-bold tracking-tight text-fg">
              {t.mediaModal.title}
            </h2>
            <p className="text-[11px] text-fg-muted">{t.mediaModal.subtitle}</p>
          </div>
        </div>

        <div className="flex items-center gap-2 font-mono text-[10.5px]">
          {toolStatus === null ? (
            <span className="px-2.5 py-0.5 rounded-full glass-pill text-fg-muted flex items-center gap-1">
              <Loader2 className="w-3 h-3 animate-spin" />
              yt-dlp...
            </span>
          ) : toolStatus.ytdlpAvailable ? (
            <span className="px-2.5 py-0.5 rounded-full bg-emerald/14 text-emerald border border-emerald/30 flex items-center gap-1">
              <CheckCircle2 className="w-3 h-3" />
              {t.mediaModal.ytdlpReady}
            </span>
          ) : (
            <button
              type="button"
              disabled={installingYtdlp}
              onClick={() => void handleInstallYtdlp()}
              className="px-2.5 py-1 rounded-lg bg-amber hover:bg-amber/90 text-slate-950 font-bold flex items-center gap-1 cursor-pointer"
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
          ) : (
            <span
              className={`px-2.5 py-0.5 rounded-full border ${
                toolStatus.ffmpegAvailable
                  ? "bg-violet/15 text-violet border-violet/35"
                  : "bg-amber/14 text-amber border-amber/30"
              }`}
            >
              {toolStatus.ffmpegAvailable
                ? t.mediaModal.ffmpegReady
                : t.mediaModal.ffmpegMissing}
            </span>
          )}

          <button
            type="button"
            onClick={closeMediaModal}
            className="p-1.5 rounded-lg hover:bg-subtle/70 text-fg-muted hover:text-fg transition-colors cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* Body */}
      <div className="p-5 flex flex-col gap-4 overflow-y-auto">
        {/* Stream URL Ingestion Bar */}
        <div className="flex flex-col sm:flex-row items-stretch gap-2">
          <div className="flex-1 flex items-center gap-2 glass-input glass-input-violet rounded-xl px-3 py-2">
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
            <div className="w-12 h-12 rounded-2xl bg-violet/15 border border-violet/30 flex items-center justify-center mx-auto mb-3 shadow-[0_0_24px_rgba(168,85,247,0.25)]">
              <Film className="w-6 h-6 text-violet" />
            </div>
            <p className="text-xs text-fg-muted max-w-md mx-auto">
              {t.mediaModal.emptyHint}
            </p>
          </div>
        ) : (
          <div className="grid grid-cols-1 lg:grid-cols-12 gap-4 items-start">
            {/* Left Metadata Preview Card (5 cols) */}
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

              {probe.isPlaylist && (
                <div className="px-2.5 py-1.5 rounded-lg bg-violet/15 border border-violet/35 text-xs text-violet flex items-center gap-1.5 font-medium">
                  <ListVideo className="w-4 h-4 shrink-0" />
                  <span>
                    {t.mediaModal.playlistDetected}{" "}
                    <strong>{probe.playlistCount ?? "?"}</strong>{" "}
                    {t.mediaModal.videosUnit}
                  </span>
                </div>
              )}

              {/* Pipeline Switches & Destination */}
              <div className="flex flex-col gap-2.5 pt-2.5 border-t border-hairline text-xs">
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
                    checked={audioOnly}
                    onChange={setAudioOnly}
                  />
                </div>

                <div className="flex flex-col gap-1 mt-1">
                  <span className="text-[11px] text-fg-muted">
                    {t.mediaModal.saveDirLabel}
                  </span>
                  <input
                    type="text"
                    value={saveDir}
                    onChange={(e) => setSaveDir(e.target.value)}
                    className="glass-input glass-input-violet rounded-lg px-2.5 py-1.5 font-mono text-[11px] text-fg focus:outline-none"
                  />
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

            {/* Right Format Matrix (7 cols) */}
            <div className="lg:col-span-7 rounded-2xl glass-card p-3.5 flex flex-col gap-3">
              <div className="flex items-center gap-1 glass-pill p-0.5 rounded-xl w-fit text-xs">
                {formatTabs.map((item) => {
                  const active = formatTab === item.id;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      onClick={() => setFormatTab(item.id)}
                      className={`relative px-3 py-1 rounded-lg font-medium flex items-center gap-1 transition-colors cursor-pointer ${
                        active ? "text-white font-semibold" : "text-fg-muted hover:text-fg"
                      }`}
                    >
                      {active && (
                        <motion.span
                          layoutId="media-format-tab"
                          transition={{ type: "spring", stiffness: 520, damping: 35 }}
                          className="absolute inset-0 rounded-lg bg-gradient-to-r from-violet-500 to-fuchsia-500 shadow-[0_0_12px_rgba(168,85,247,0.45)]"
                        />
                      )}
                      {item.icon && <span className="relative z-10">{item.icon}</span>}
                      <span className="relative z-10">{item.label}</span>
                    </button>
                  );
                })}
              </div>

              <div className="flex flex-col gap-1.5 max-h-72 overflow-y-auto pr-0.5">
                {filteredFormats.map((fmt) => {
                  const selected = fmt.formatId === selectedFormatId;
                  return (
                    <div
                      key={fmt.formatId}
                      onMouseMove={handleSpotlightMove}
                      onClick={() => handleSelectFormat(fmt)}
                      className={`p-2.5 rounded-xl glass-spotlight border flex items-center justify-between gap-3 cursor-pointer transition-all ${
                        selected
                          ? "bg-violet/16 border-violet/60 text-fg shadow-[0_0_18px_-4px_rgba(168,85,247,0.4)]"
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
                            {fmt.ext}
                          </span>
                          {fmt.fps && (
                            <span className="text-[10px] font-mono text-emerald font-semibold">
                              {fmt.fps}fps
                            </span>
                          )}
                        </div>
                        <div className="text-[10.5px] font-mono text-fg-muted mt-0.5">
                          {fmt.vcodec ? `Video: ${fmt.vcodec}` : "Audio Stream"}
                          {fmt.acodec ? ` • Audio: ${fmt.acodec}` : ""}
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
          </div>
        )}

        {/* Footer Action Bar */}
        <div className="pt-3 border-t border-hairline flex flex-wrap items-center justify-between gap-2">
          <button
            type="button"
            onClick={closeMediaModal}
            className="px-3.5 py-1.5 rounded-lg glass-card-interactive text-xs text-fg-secondary hover:text-fg cursor-pointer"
          >
            {t.addModal.cancel}
          </button>

          <div className="flex items-center gap-2">
            <button
              type="button"
              disabled={submitting || !url.trim()}
              onClick={() => void handleStartStreamDownload(true)}
              className="px-3.5 py-1.5 rounded-lg glass-card-interactive text-xs font-medium text-fg cursor-pointer disabled:opacity-40"
            >
              {t.mediaModal.enqueueStream}
            </button>
            <button
              type="button"
              disabled={submitting || !url.trim()}
              onClick={() => void handleStartStreamDownload(false)}
              className="px-4 py-1.5 rounded-lg violet-cta disabled:opacity-50 text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
            >
              <Download className="w-3.5 h-3.5" />
              <span>{t.mediaModal.downloadStream}</span>
            </button>
          </div>
        </div>
      </div>
    </GlassModal>
  );
};
