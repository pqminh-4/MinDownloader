import React, { useEffect, useState } from "react";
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
import type { BinaryToolStatus, MediaFormatOption, MediaProbeResult } from "../../types/ipc";
import { useI18n } from "../../hooks/useI18n";
import { tauriClient } from "../../services/tauriClient";
import { useStudioStore } from "../../stores/useStudioStore";
import { formatBytes, formatDuration } from "../../utils/formatters";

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

  useEffect(() => {
    if (!mediaModal.open) return;

    const videoRule = settings.categoryRules.find((r) => r.category === "video");
    setSaveDir(videoRule?.saveDir ?? settings.defaultSaveDir);
    setUrl(mediaModal.initialUrl || "");
    setProbe(null);

    void tauriClient
      .getBinaryToolsStatus()
      .then((status) => setToolStatus(status))
      .catch(() => {});

    if (mediaModal.initialUrl) {
      void handleAnalyze(mediaModal.initialUrl);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mediaModal.open, mediaModal.initialUrl]);

  const handleInstallYtdlp = async () => {
    setInstallingYtdlp(true);
    try {
      const updated = await tauriClient.installYtdlp();
      setToolStatus(updated);
      pushToast("success", "yt-dlp installed & activated!");
    } catch (err) {
      pushToast(
        "error",
        err instanceof Error ? err.message : "Failed to install yt-dlp"
      );
    } finally {
      setInstallingYtdlp(false);
    }
  };

  const handleAnalyze = async (overrideUrl?: string) => {
    const clean = (overrideUrl ?? url).trim();
    if (!clean) return;
    setProbing(true);
    try {
      const result = await tauriClient.probeMediaUrl(clean, cookies.trim() || null);
      setProbe(result);
      if (result.formats.length > 0) {
        setSelectedFormatId(result.formats[0].formatId);
        setAudioOnly(result.formats[0].isAudioOnly);
      }
    } catch (err) {
      pushToast(
        "error",
        err instanceof Error ? err.message : "Media stream probe failed"
      );
    } finally {
      setProbing(false);
    }
  };

  const handlePaste = async () => {
    try {
      const clip = await navigator.clipboard.readText();
      if (clip && clip.trim()) {
        setUrl(clip.trim());
        void handleAnalyze(clip.trim());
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
      const ext = audioOnly ? "m4a" : chosenFmt?.ext || "mp4";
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
        isMediaStream: true,
        mediaFormatId: selectedFormatId || null,
        audioOnly,
        embedSubtitles,
      });

      await refreshTasksAndQueues();
      selectTask(created.id);
      closeMediaModal();
    } catch (err) {
      pushToast(
        "error",
        err instanceof Error ? err.message : "Failed to start media stream"
      );
    } finally {
      setSubmitting(false);
    }
  };

  if (!mediaModal.open) return null;

  const filteredFormats = (probe?.formats ?? []).filter((f) => {
    if (formatTab === "audio") return f.isAudioOnly;
    if (formatTab === "muxed") return !f.isAudioOnly;
    return true;
  });

  return (
    <div
      className="fixed inset-0 z-50 bg-black/65 backdrop-blur-xs flex items-center justify-center p-4"
      onClick={closeMediaModal}
    >
      <div
        className="w-full max-w-4xl rounded-xl bg-surface border border-hairline shadow-2xl overflow-hidden flex flex-col max-h-[90vh]"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="px-4 py-3 bg-elevated border-b border-hairline flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2.5">
            <div className="w-8 h-8 rounded-lg bg-violet text-white flex items-center justify-center shadow-sm">
              <Film className="w-4 h-4" />
            </div>
            <div>
              <h2 className="text-sm font-bold text-fg">{t.mediaModal.title}</h2>
              <p className="text-[11px] text-fg-muted">{t.mediaModal.subtitle}</p>
            </div>
          </div>

          <div className="flex items-center gap-2 font-mono text-[10.5px]">
            {/* yt-dlp Status + 1-Click Install */}
            {toolStatus?.ytdlpAvailable !== false ? (
              <span className="px-2 py-0.5 rounded bg-emerald/15 text-emerald border border-emerald/30 flex items-center gap-1">
                <CheckCircle2 className="w-3 h-3" />
                {t.mediaModal.ytdlpReady}
              </span>
            ) : (
              <button
                type="button"
                disabled={installingYtdlp}
                onClick={() => void handleInstallYtdlp()}
                className="px-2.5 py-1 rounded bg-amber hover:bg-amber/90 text-slate-950 font-bold flex items-center gap-1 cursor-pointer"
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

            <span
              className={`px-2 py-0.5 rounded border ${
                toolStatus?.ffmpegAvailable !== false
                  ? "bg-violet/15 text-violet border-violet/30"
                  : "bg-amber/15 text-amber border-amber/30"
              }`}
            >
              {toolStatus?.ffmpegAvailable !== false
                ? t.mediaModal.ffmpegReady
                : t.mediaModal.ffmpegMissing}
            </span>

            <button
              type="button"
              onClick={closeMediaModal}
              className="p-1 rounded hover:bg-subtle text-fg-muted hover:text-fg transition-colors cursor-pointer"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>

        {/* Body */}
        <div className="p-4 flex flex-col gap-4 overflow-y-auto">
          {/* Stream URL Ingestion Bar */}
          <div className="flex flex-col sm:flex-row items-stretch gap-2">
            <div className="flex-1 flex items-center gap-2 bg-canvas border border-hairline focus-within:border-violet rounded-lg px-3 py-2">
              <Sparkles className="w-4 h-4 text-violet shrink-0" />
              <input
                type="url"
                value={url}
                onChange={(e) => setUrl(e.target.value)}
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
                className="px-2 py-1 rounded bg-elevated hover:bg-subtle border border-hairline text-[11px] text-fg-secondary hover:text-fg flex items-center gap-1 shrink-0 cursor-pointer"
              >
                <ClipboardPaste className="w-3 h-3" />
                <span>{t.addModal.pasteBtn}</span>
              </button>
            </div>

            <button
              type="button"
              disabled={probing || !url.trim()}
              onClick={() => void handleAnalyze()}
              className="px-4 py-2 rounded-lg bg-violet hover:bg-violet/90 disabled:opacity-50 text-white text-xs font-semibold flex items-center justify-center gap-1.5 shadow-sm transition-colors cursor-pointer shrink-0"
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
            <div className="py-10 rounded-xl bg-elevated/40 border border-dashed border-hairline text-center px-6">
              <Film className="w-8 h-8 text-violet mx-auto mb-2 opacity-80" />
              <p className="text-xs text-fg-muted">{t.mediaModal.emptyHint}</p>
            </div>
          ) : (
            <div className="grid grid-cols-1 lg:grid-cols-12 gap-4 items-start">
              {/* Left Metadata Preview Card (5 cols) */}
              <div className="lg:col-span-5 rounded-xl bg-elevated/60 border border-hairline p-3 flex flex-col gap-3">
                <div className="relative aspect-video rounded-lg bg-canvas border border-hairline overflow-hidden flex items-center justify-center">
                  {probe.thumbnailUrl ? (
                    <img
                      src={probe.thumbnailUrl}
                      alt={probe.title}
                      className="w-full h-full object-cover"
                    />
                  ) : (
                    <div className="flex flex-col items-center gap-1 text-violet">
                      <Film className="w-10 h-10 opacity-80" />
                      <span className="font-mono text-[10px] uppercase tracking-wider">
                        4K HDR STREAM READY
                      </span>
                    </div>
                  )}
                  {probe.durationSeconds !== null && (
                    <span className="absolute bottom-2 right-2 px-1.5 py-0.5 rounded bg-black/80 text-white font-mono text-[10px] tabular-nums">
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
                  <div className="px-2.5 py-1.5 rounded bg-violet/15 border border-violet/30 text-xs text-violet flex items-center gap-1.5 font-medium">
                    <ListVideo className="w-4 h-4 shrink-0" />
                    <span>
                      {t.mediaModal.playlistDetected}{" "}
                      <strong>{probe.playlistCount ?? "?"}</strong>{" "}
                      {t.mediaModal.videosUnit}
                    </span>
                  </div>
                )}

                {/* Pipeline Checkboxes & Destination */}
                <div className="flex flex-col gap-2 pt-2 border-t border-hairline text-xs">
                  <label className="flex items-center gap-2 cursor-pointer text-fg-secondary hover:text-fg">
                    <input
                      type="checkbox"
                      checked={embedSubtitles}
                      onChange={(e) => setEmbedSubtitles(e.target.checked)}
                      className="rounded accent-violet cursor-pointer"
                    />
                    <span>{t.mediaModal.embedSubs}</span>
                  </label>
                  <label className="flex items-center gap-2 cursor-pointer text-fg-secondary hover:text-fg">
                    <input
                      type="checkbox"
                      checked={audioOnly}
                      onChange={(e) => setAudioOnly(e.target.checked)}
                      className="rounded accent-violet cursor-pointer"
                    />
                    <span>{t.mediaModal.audioOnlyMode}</span>
                  </label>

                  <div className="flex flex-col gap-1 mt-1">
                    <span className="text-[11px] text-fg-muted">
                      {t.mediaModal.saveDirLabel}
                    </span>
                    <input
                      type="text"
                      value={saveDir}
                      onChange={(e) => setSaveDir(e.target.value)}
                      className="bg-canvas border border-hairline rounded px-2 py-1 font-mono text-[11px] text-fg focus:outline-none focus:border-violet"
                    />
                  </div>

                  <input
                    type="text"
                    value={cookies}
                    onChange={(e) => setCookies(e.target.value)}
                    placeholder={t.mediaModal.cookiesPlaceholder}
                    className="bg-canvas border border-hairline rounded px-2 py-1 font-mono text-[11px] text-fg placeholder:text-fg-muted focus:outline-none focus:border-violet"
                  />
                </div>
              </div>

              {/* Right Format Matrix (7 cols) */}
              <div className="lg:col-span-7 rounded-xl bg-elevated/60 border border-hairline p-3 flex flex-col gap-2.5">
                <div className="flex items-center gap-1 bg-canvas border border-hairline p-0.5 rounded-lg w-fit text-xs">
                  <button
                    type="button"
                    onClick={() => setFormatTab("muxed")}
                    className={`px-2.5 py-1 rounded font-medium cursor-pointer ${
                      formatTab === "muxed"
                        ? "bg-violet text-white"
                        : "text-fg-muted hover:text-fg"
                    }`}
                  >
                    {t.mediaModal.tabMuxed}
                  </button>
                  <button
                    type="button"
                    onClick={() => setFormatTab("audio")}
                    className={`px-2.5 py-1 rounded font-medium flex items-center gap-1 cursor-pointer ${
                      formatTab === "audio"
                        ? "bg-violet text-white"
                        : "text-fg-muted hover:text-fg"
                    }`}
                  >
                    <Music className="w-3 h-3" />
                    {t.mediaModal.tabAudio}
                  </button>
                  <button
                    type="button"
                    onClick={() => setFormatTab("all")}
                    className={`px-2.5 py-1 rounded font-medium cursor-pointer ${
                      formatTab === "all"
                        ? "bg-violet text-white"
                        : "text-fg-muted hover:text-fg"
                    }`}
                  >
                    {t.mediaModal.tabAll}
                  </button>
                </div>

                <div className="flex flex-col gap-1.5 max-h-72 overflow-y-auto pr-0.5">
                  {filteredFormats.map((fmt) => {
                    const selected = fmt.formatId === selectedFormatId;
                    return (
                      <div
                        key={fmt.formatId}
                        onClick={() => handleSelectFormat(fmt)}
                        className={`p-2.5 rounded-lg border flex items-center justify-between gap-3 cursor-pointer transition-colors ${
                          selected
                            ? "bg-violet/15 border-violet text-fg"
                            : "bg-canvas hover:bg-elevated border-hairline text-fg-secondary"
                        }`}
                      >
                        <div className="min-w-0">
                          <div className="flex items-center gap-2">
                            <span className="font-bold text-xs text-fg">
                              {fmt.label || `${fmt.resolution} (${fmt.ext.toUpperCase()})`}
                            </span>
                            <span className="px-1.5 py-0.2 rounded text-[10px] font-mono uppercase bg-elevated border border-hairline text-violet font-semibold">
                              {fmt.ext}
                            </span>
                            {fmt.fps && (
                              <span className="text-[10px] font-mono text-emerald">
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
          <div className="pt-2 border-t border-hairline flex flex-wrap items-center justify-between gap-2">
            <button
              type="button"
              onClick={closeMediaModal}
              className="px-3 py-1.5 rounded-lg bg-canvas hover:bg-elevated border border-hairline text-xs text-fg-secondary hover:text-fg cursor-pointer"
            >
              {t.addModal.cancel}
            </button>

            <div className="flex items-center gap-2">
              <button
                type="button"
                disabled={submitting || !url.trim()}
                onClick={() => void handleStartStreamDownload(true)}
                className="px-3.5 py-1.5 rounded-lg bg-elevated hover:bg-subtle border border-hairline text-xs font-medium text-fg cursor-pointer disabled:opacity-40"
              >
                {t.mediaModal.enqueueStream}
              </button>
              <button
                type="button"
                disabled={submitting || !url.trim()}
                onClick={() => void handleStartStreamDownload(false)}
                className="px-4 py-1.5 rounded-lg bg-violet hover:bg-violet/90 disabled:opacity-50 text-white text-xs font-semibold shadow-sm flex items-center gap-1.5 cursor-pointer"
              >
                <Download className="w-3.5 h-3.5" />
                <span>{t.mediaModal.downloadStream}</span>
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
