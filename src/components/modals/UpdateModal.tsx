import React from "react";
import {
  AlertTriangle,
  ArrowRight,
  Calendar,
  CheckCircle2,
  Download,
  ExternalLink,
  Loader2,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  X,
} from "lucide-react";
import { useI18n } from "../../hooks/useI18n";
import { tauriClient } from "../../services/tauriClient";
import { useStudioStore } from "../../stores/useStudioStore";
import { FALLBACK_APP_VERSION } from "../../utils/appVersion";
import { formatBytes, formatIpcError, formatSpeed } from "../../utils/formatters";
import { BrandLogo } from "../ui/BrandLogo";
import { GlassModal } from "../ui/GlassModal";
import { LiquidProgressBar } from "../ui/LiquidProgressBar";

function renderInlineCode(text: string): React.ReactNode {
  const parts = text.split(/(`[^`]+`)/g);
  return parts.map((part, idx) => {
    if (part.startsWith("`") && part.endsWith("`") && part.length > 2) {
      return (
        <code
          key={idx}
          className="px-1.5 py-0.5 rounded bg-[var(--bg-input)] border border-hairline font-mono text-[11px] text-aurora-cyan"
        >
          {part.slice(1, -1)}
        </code>
      );
    }
    return <React.Fragment key={idx}>{part}</React.Fragment>;
  });
}

function ReleaseNotesView({ notes, fallback }: { notes: string | null; fallback: string }) {
  const raw = (notes && notes.trim()) || fallback;
  const lines = raw.split(/\r?\n/);

  return (
    <div className="space-y-1.5 text-xs text-fg-secondary leading-relaxed">
      {lines.map((line, idx) => {
        const trimmed = line.trim();
        if (!trimmed) return null;
        if (trimmed.startsWith("### ") || trimmed.startsWith("## ") || trimmed.startsWith("# ")) {
          const heading = trimmed.replace(/^#{1,3}\s+/, "");
          return (
            <h4
              key={idx}
              className="text-xs font-bold text-fg pt-1 first:pt-0 tracking-tight"
            >
              {heading}
            </h4>
          );
        }
        if (trimmed.startsWith("- ") || trimmed.startsWith("* ")) {
          const item = trimmed.slice(2).trim();
          return (
            <div key={idx} className="flex items-start gap-2 pl-0.5">
              <span className="w-1.5 h-1.5 rounded-full bg-aurora-cyan mt-1.5 shrink-0" />
              <span className="flex-1">{renderInlineCode(item)}</span>
            </div>
          );
        }
        return <p key={idx}>{renderInlineCode(trimmed)}</p>;
      })}
    </div>
  );
}

export const UpdateModal: React.FC = () => {
  const { t } = useI18n();

  const open = useStudioStore((s) => s.updateModalOpen);
  const closeUpdateModal = useStudioStore((s) => s.closeUpdateModal);
  const updateInfo = useStudioStore((s) => s.updateInfo);
  const updateProgress = useStudioStore((s) => s.updateProgress);
  const activeTaskCount = useStudioStore((s) => s.activeTaskCount);
  const installAvailableUpdate = useStudioStore((s) => s.installAvailableUpdate);
  const skipAvailableUpdate = useStudioStore((s) => s.skipAvailableUpdate);
  const pushToast = useStudioStore((s) => s.pushToast);

  const stage = updateProgress?.stage ?? "idle";
  const isBusy =
    stage === "checking" ||
    stage === "downloading" ||
    stage === "verifying" ||
    stage === "pausing_tasks" ||
    stage === "installing";
  const isError = stage === "error";

  const currentVersion = updateInfo?.currentVersion ?? FALLBACK_APP_VERSION;
  const latestVersion = updateInfo?.latestVersion ?? "—";
  const releaseUrl =
    updateInfo?.releaseUrl ??
    "https://github.com/pqminh-4/MinDownloader/releases/latest";

  const stageText =
    stage === "checking"
      ? t.updater.stageChecking
      : stage === "downloading"
        ? t.updater.stageDownloading
        : stage === "verifying"
          ? t.updater.stageVerifying
          : stage === "pausing_tasks"
            ? t.updater.stagePausing
            : stage === "installing"
              ? t.updater.stageInstalling
              : "";

  const activeStepIndex =
    stage === "downloading" || stage === "checking"
      ? 0
      : stage === "verifying"
        ? 1
        : stage === "pausing_tasks" || stage === "installing"
          ? 2
          : -1;

  const pct = Math.max(0, Math.min(100, updateProgress?.percent ?? 0));

  const handleSkip = async () => {
    if (!updateInfo?.latestVersion) return;
    await skipAvailableUpdate(updateInfo.latestVersion);
    pushToast("info", `${t.updater.skippedToast} v${updateInfo.latestVersion}`);
  };

  return (
    <GlassModal
      open={open && Boolean(updateInfo)}
      onClose={closeUpdateModal}
      maxWidthClass="max-w-lg"
      accent={isError ? "crimson" : "aurora"}
    >
      {/* Header */}
      <div className="px-5 py-4 border-b border-hairline flex items-center justify-between gap-3">
        <div className="flex items-center gap-3 min-w-0">
          <BrandLogo size={36} active={isBusy || Boolean(updateInfo?.available)} />
          <div className="min-w-0">
            <h2 className="text-sm font-bold text-fg tracking-tight flex items-center gap-2">
              <span>{t.updater.modalTitle}</span>
              <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-mono font-semibold bg-emerald/15 text-emerald border border-emerald/35">
                <ShieldCheck className="w-3 h-3" />
                Ed25519
              </span>
            </h2>
            <p className="text-[11px] text-fg-muted mt-0.5 leading-snug">
              {t.updater.modalSubtitle}
            </p>
          </div>
        </div>
        {!isBusy && (
          <button
            type="button"
            onClick={closeUpdateModal}
            className="p-1.5 rounded-lg text-fg-muted hover:text-fg hover:bg-subtle/70 transition-colors cursor-pointer shrink-0"
            aria-label="Close"
          >
            <X className="w-4 h-4" />
          </button>
        )}
      </div>

      {/* Body */}
      <div className="p-5 space-y-4">
        {/* Version Transition Bar */}
        <div className="p-3.5 rounded-xl glass-card flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2.5 font-mono">
            <div className="flex flex-col">
              <span className="text-[10px] uppercase tracking-wider text-fg-muted">
                {t.updater.currentVer}
              </span>
              <span className="text-xs font-semibold text-fg-secondary">
                v{currentVersion}
              </span>
            </div>

            <ArrowRight className="w-4 h-4 text-aurora-cyan shrink-0" />

            <div className="flex flex-col">
              <span className="text-[10px] uppercase tracking-wider text-emerald">
                {t.updater.newVer}
              </span>
              <span className="text-sm font-bold text-fg">
                v{latestVersion}
              </span>
            </div>
          </div>

          {updateInfo?.publishedAt && (
            <div className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-lg glass-pill text-[11px] font-mono text-fg-muted">
              <Calendar className="w-3 h-3 text-aurora-cyan" />
              <span>
                {t.updater.publishedOn}: {updateInfo.publishedAt}
              </span>
            </div>
          )}
        </div>

        {/* Live Download / Verification / Install Progress */}
        {isBusy && (
          <div className="p-4 rounded-xl glass-card aurora-border-subtle space-y-3">
            <div className="flex items-center justify-between gap-2 text-xs">
              <div className="flex items-center gap-2 min-w-0 font-semibold text-fg">
                <Loader2 className="w-4 h-4 text-aurora-cyan animate-spin shrink-0" />
                <span className="truncate">{stageText}</span>
              </div>
              <span className="font-mono font-bold text-aurora-cyan tabular-nums shrink-0">
                {pct.toFixed(0)}%
              </span>
            </div>

            {/* Smooth GPU Liquid Progress Bar */}
            <LiquidProgressBar
              ratio={pct / 100}
              status={
                stage === "verifying" || stage === "installing"
                  ? "verifying_checksum"
                  : "downloading"
              }
              indeterminate={
                stage === "checking" ||
                stage === "verifying" ||
                stage === "pausing_tasks" ||
                stage === "installing"
              }
              size="md"
            />

            {/* Transfer stats */}
            <div className="flex items-center justify-between text-[11px] font-mono text-fg-muted tabular-nums">
              <span>
                {updateProgress?.downloadedBytes
                  ? `${formatBytes(updateProgress.downloadedBytes)}${
                      updateProgress.totalBytes
                        ? ` / ${formatBytes(updateProgress.totalBytes)}`
                        : ""
                    }`
                  : "—"}
              </span>
              <span>
                {updateProgress?.speedBps && updateProgress.speedBps > 0
                  ? formatSpeed(updateProgress.speedBps)
                  : stage === "verifying"
                    ? "Ed25519 OK"
                    : ""}
              </span>
            </div>

            {/* 3-Step Pipeline Indicator */}
            <div className="grid grid-cols-3 gap-2 pt-1">
              {[
                t.updater.stepDownload,
                t.updater.stepVerify,
                t.updater.stepInstall,
              ].map((stepLabel, idx) => {
                const done = activeStepIndex > idx;
                const current = activeStepIndex === idx;
                return (
                  <div
                    key={stepLabel}
                    className={`px-2.5 py-1.5 rounded-lg border text-[11px] font-medium flex items-center gap-1.5 transition-colors ${
                      done
                        ? "bg-emerald/12 border-emerald/35 text-emerald"
                        : current
                          ? "bg-[var(--accent-soft)] border-[var(--accent-border)] text-fg"
                          : "bg-subtle/30 border-hairline text-fg-muted"
                    }`}
                  >
                    {done ? (
                      <CheckCircle2 className="w-3.5 h-3.5 shrink-0" />
                    ) : current ? (
                      <Loader2 className="w-3.5 h-3.5 animate-spin text-aurora-cyan shrink-0" />
                    ) : (
                      <span className="w-2 h-2 rounded-full bg-fg-muted/40 shrink-0 ml-0.5" />
                    )}
                    <span className="truncate">{stepLabel}</span>
                  </div>
                );
              })}
            </div>
          </div>
        )}

        {/* Error Recovery Card */}
        {isError && (
          <div className="p-3.5 rounded-xl bg-crimson/10 border border-crimson/35 space-y-2 text-xs">
            <div className="flex items-center gap-2 font-semibold text-crimson">
              <AlertTriangle className="w-4 h-4 shrink-0" />
              <span>{t.updater.errorTitle}</span>
            </div>
            {updateProgress?.message && (
              <p className="text-fg-secondary font-mono text-[11px] break-words">
                {updateProgress.message}
              </p>
            )}
          </div>
        )}

        {/* Active Downloads Safety Notice */}
        {!isBusy && activeTaskCount > 0 && (
          <div className="p-3 rounded-xl bg-amber/10 border border-amber/30 flex items-start gap-2.5 text-xs text-amber">
            <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" />
            <span className="leading-relaxed">
              <strong>{activeTaskCount}</strong> {t.updater.activeTasksWarning}
            </span>
          </div>
        )}

        {/* Release Notes */}
        <div className="space-y-1.5">
          <div className="flex items-center justify-between">
            <span className="text-[11px] font-semibold uppercase tracking-wider text-fg-muted flex items-center gap-1.5">
              <Sparkles className="w-3.5 h-3.5 text-aurora-cyan" />
              {t.updater.releaseNotesTitle}
            </span>
            <button
              type="button"
              onClick={() =>
                void tauriClient.openReleasePage(releaseUrl).catch((err) => {
                  pushToast(
                    "error",
                    formatIpcError(err, "Failed to open release page")
                  );
                })
              }
              className="text-[11px] text-aurora-cyan hover:underline flex items-center gap-1 cursor-pointer"
            >
              <span>GitHub</span>
              <ExternalLink className="w-3 h-3" />
            </button>
          </div>
          <div className="p-3.5 rounded-xl glass-card max-h-44 overflow-y-auto">
            <ReleaseNotesView
              notes={updateInfo?.releaseNotes ?? null}
              fallback={t.updater.releaseNotesEmpty}
            />
          </div>
        </div>
      </div>

      {/* Footer Actions */}
      <div className="px-5 py-3.5 bg-elevated/40 border-t border-hairline flex flex-wrap items-center justify-between gap-2">
        {!isBusy ? (
          <>
            <button
              type="button"
              onClick={() => void handleSkip()}
              className="px-3 py-1.5 rounded-lg text-xs text-fg-muted hover:text-fg hover:bg-subtle/60 transition-colors cursor-pointer"
            >
              {t.updater.skipBtn}
            </button>

            <div className="flex items-center gap-2">
              {isError ? (
                <button
                  type="button"
                  onClick={() =>
                    void tauriClient.openReleasePage(releaseUrl).catch((err) => {
                      pushToast(
                        "error",
                        formatIpcError(err, "Failed to open release page")
                      );
                    })
                  }
                  className="px-3.5 py-2 rounded-lg glass-card-interactive text-xs font-medium text-fg-secondary hover:text-fg flex items-center gap-1.5 cursor-pointer"
                >
                  <ExternalLink className="w-3.5 h-3.5" />
                  <span>{t.updater.openGitHubBtn}</span>
                </button>
              ) : (
                <button
                  type="button"
                  onClick={closeUpdateModal}
                  className="px-3.5 py-2 rounded-lg glass-card-interactive text-xs font-medium text-fg-secondary hover:text-fg cursor-pointer"
                >
                  {t.updater.laterBtn}
                </button>
              )}

              <button
                type="button"
                onClick={() => void installAvailableUpdate()}
                className="px-4 py-2 rounded-lg aurora-cta text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
              >
                {isError ? (
                  <RefreshCw className="w-3.5 h-3.5" />
                ) : (
                  <Download className="w-3.5 h-3.5" />
                )}
                <span>{isError ? t.updater.retryBtn : t.updater.updateNowBtn}</span>
              </button>
            </div>
          </>
        ) : (
          <div className="w-full flex items-center justify-between text-[11px] text-fg-muted">
            <span className="flex items-center gap-1.5">
              <ShieldCheck className="w-3.5 h-3.5 text-emerald" />
              <span>Min Downloader Auto-Updater · Ed25519 Verified</span>
            </span>
            <span className="font-mono text-aurora-cyan">{pct.toFixed(0)}%</span>
          </div>
        )}
      </div>
    </GlassModal>
  );
};
