import React, { useEffect, useState } from "react";
import { Check, Copy, Fingerprint, RefreshCw, ShieldAlert, ShieldCheck } from "lucide-react";
import type { ChecksumAlgorithm, DownloadTaskSnapshot } from "../types/ipc";
import { useI18n } from "../hooks/useI18n";
import { tauriClient } from "../services/tauriClient";
import { useStudioStore } from "../stores/useStudioStore";

interface ChecksumPanelProps {
  task: DownloadTaskSnapshot;
}

const ALGORITHMS: { value: ChecksumAlgorithm; label: string }[] = [
  { value: "sha256", label: "SHA-256" },
  { value: "blake3", label: "BLAKE3" },
  { value: "md5", label: "MD5" },
];

export const ChecksumPanel: React.FC<ChecksumPanelProps> = ({ task }) => {
  const { t } = useI18n();
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const pushToast = useStudioStore((s) => s.pushToast);

  const [algo, setAlgo] = useState<ChecksumAlgorithm>(task.checksumAlgo ?? "sha256");
  const [expected, setExpected] = useState<string>(task.expectedChecksum ?? "");
  const [verifying, setVerifying] = useState(false);
  const [copied, setCopied] = useState(false);
  const [localComputed, setLocalComputed] = useState<string | null>(
    task.computedChecksum
  );
  const [localMatched, setLocalMatched] = useState<boolean | null>(
    task.checksumVerified
  );

  useEffect(() => {
    setAlgo(task.checksumAlgo ?? "sha256");
    setExpected(task.expectedChecksum ?? "");
    setLocalComputed(task.computedChecksum);
    setLocalMatched(task.checksumVerified);
  }, [
    task.id,
    task.checksumAlgo,
    task.expectedChecksum,
    task.computedChecksum,
    task.checksumVerified,
  ]);

  const handleVerify = async () => {
    setVerifying(true);
    try {
      const res = await tauriClient.verifyTaskChecksum(
        task.id,
        algo,
        expected.trim() || null
      );
      setLocalComputed(res.computedChecksum);
      setLocalMatched(res.matched);
      await refreshTasksAndQueues();
    } catch (err) {
      pushToast(
        "error",
        err instanceof Error ? err.message : "Checksum verification failed"
      );
    } finally {
      setVerifying(false);
    }
  };

  const handleCopy = async () => {
    if (!localComputed) return;
    try {
      await navigator.clipboard.writeText(localComputed);
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      // ignore clipboard errors
    }
  };

  return (
    <div className="rounded-lg bg-elevated/50 border border-hairline p-3 flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <div className="w-7 h-7 rounded bg-cobalt/15 text-cobalt flex items-center justify-center">
            <Fingerprint className="w-4 h-4" />
          </div>
          <div>
            <h4 className="text-xs font-bold text-fg">{t.checksum.title}</h4>
            <p className="text-[11px] text-fg-muted">{t.checksum.subtitle}</p>
          </div>
        </div>

        {/* Verification Verdict Badge */}
        {localMatched === true && (
          <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded text-xs font-mono font-bold bg-emerald/20 text-emerald border border-emerald/40">
            <ShieldCheck className="w-4 h-4" />
            {t.checksum.badgeMatch}
          </span>
        )}
        {localMatched === false && (
          <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded text-xs font-mono font-bold bg-crimson/20 text-crimson border border-crimson/40">
            <ShieldAlert className="w-4 h-4" />
            {t.checksum.badgeMismatch}
          </span>
        )}
        {localMatched === null && localComputed && (
          <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded text-xs font-mono font-bold bg-cobalt/20 text-cobalt border border-cobalt/40">
            {t.checksum.badgeComputed}
          </span>
        )}
      </div>

      {/* Controls Row */}
      <div className="flex flex-col md:flex-row items-stretch md:items-center gap-2">
        <div className="flex items-center bg-canvas border border-hairline rounded p-0.5 font-mono text-xs shrink-0">
          {ALGORITHMS.map((item) => (
            <button
              key={item.value}
              type="button"
              onClick={() => setAlgo(item.value)}
              className={`px-2.5 py-1 rounded transition-colors cursor-pointer ${
                algo === item.value
                  ? "bg-cobalt text-white font-bold"
                  : "text-fg-muted hover:text-fg"
              }`}
            >
              {item.label}
            </button>
          ))}
        </div>

        <input
          type="text"
          value={expected}
          onChange={(e) => setExpected(e.target.value)}
          placeholder={t.checksum.expectedPlaceholder}
          className="flex-1 bg-canvas border border-hairline rounded px-2.5 py-1.5 font-mono text-xs text-fg placeholder:text-fg-muted focus:outline-none focus:border-cobalt"
        />

        <button
          type="button"
          onClick={() => void handleVerify()}
          disabled={verifying}
          className="px-3.5 py-1.5 rounded bg-cobalt hover:bg-cobalt-hover disabled:opacity-50 text-white text-xs font-semibold flex items-center justify-center gap-1.5 transition-colors cursor-pointer shrink-0"
        >
          <RefreshCw className={`w-3.5 h-3.5 ${verifying ? "animate-spin" : ""}`} />
          <span>{verifying ? t.checksum.verifyingBtn : t.checksum.verifyBtn}</span>
        </button>
      </div>

      {/* Computed Hash Output */}
      <div className="flex items-center justify-between gap-2 bg-canvas border border-hairline rounded px-2.5 py-2 font-mono text-xs">
        <div className="min-w-0 flex-1">
          <span className="text-[10px] text-fg-muted block">
            {t.checksum.computedLabel} ({algo.toUpperCase()})
          </span>
          {localComputed ? (
            <span
              className={`break-all select-all ${
                localMatched === false ? "text-crimson" : "text-emerald"
              }`}
            >
              {localComputed}
            </span>
          ) : (
            <span className="text-fg-muted italic">{t.checksum.notComputedYet}</span>
          )}
        </div>

        {localComputed && (
          <button
            type="button"
            onClick={() => void handleCopy()}
            className="px-2.5 py-1 rounded bg-elevated hover:bg-subtle border border-hairline text-fg text-[11px] flex items-center gap-1 shrink-0 transition-colors cursor-pointer"
          >
            {copied ? (
              <>
                <Check className="w-3.5 h-3.5 text-emerald" />
                <span className="text-emerald">{t.checksum.copied}</span>
              </>
            ) : (
              <>
                <Copy className="w-3.5 h-3.5" />
                <span>{t.checksum.copyHash}</span>
              </>
            )}
          </button>
        )}
      </div>
    </div>
  );
};
