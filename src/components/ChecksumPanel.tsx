import React, { useEffect, useRef, useState } from "react";
import {
  Check,
  Copy,
  Fingerprint,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
} from "lucide-react";
import type { ChecksumAlgorithm, DownloadTaskSnapshot } from "../types/ipc";
import { useI18n } from "../hooks/useI18n";
import { tauriClient } from "../services/tauriClient";
import { useStudioStore } from "../stores/useStudioStore";
import { formatIpcError } from "../utils/formatters";

interface ChecksumPanelProps {
  task: DownloadTaskSnapshot;
}

const ALGORITHMS: { value: ChecksumAlgorithm; label: string }[] = [
  { value: "crc32", label: "CRC32" },
  { value: "md5", label: "MD5" },
  { value: "sha1", label: "SHA-1" },
  { value: "sha256", label: "SHA-256" },
  { value: "sha512", label: "SHA-512" },
  { value: "blake3", label: "BLAKE3" },
];

export const ChecksumPanel: React.FC<ChecksumPanelProps> = ({ task }) => {
  const { t } = useI18n();
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const pushToast = useStudioStore((s) => s.pushToast);

  const [algo, setAlgo] = useState<ChecksumAlgorithm>(
    task.checksumAlgo ?? "sha256"
  );
  const [computedAlgo, setComputedAlgo] = useState<ChecksumAlgorithm | null>(
    task.computedChecksum ? task.checksumAlgo ?? "sha256" : null
  );
  const [expected, setExpected] = useState<string>(task.expectedChecksum ?? "");
  const [verifying, setVerifying] = useState(false);
  const [copied, setCopied] = useState(false);
  const [localComputed, setLocalComputed] = useState<string | null>(
    task.computedChecksum
  );
  const [localMatched, setLocalMatched] = useState<boolean | null>(
    task.checksumVerified
  );

  const activeTaskIdRef = useRef(task.id);
  const verifySeqRef = useRef(0);

  useEffect(() => {
    activeTaskIdRef.current = task.id;
    verifySeqRef.current += 1;
    setVerifying(false);
    setAlgo(task.checksumAlgo ?? "sha256");
    setComputedAlgo(
      task.computedChecksum ? task.checksumAlgo ?? "sha256" : null
    );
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
    if (task.status !== "completed") return;
    const requestedTaskId = task.id;
    const requestedAlgo = algo;
    const seq = ++verifySeqRef.current;
    setVerifying(true);
    try {
      const res = await tauriClient.verifyTaskChecksum(
        requestedTaskId,
        requestedAlgo,
        expected.trim()
      );
      if (
        activeTaskIdRef.current !== requestedTaskId ||
        verifySeqRef.current !== seq
      ) {
        return;
      }
      setLocalComputed(res.computedChecksum);
      setComputedAlgo(res.algorithm);
      setLocalMatched(res.matched);
      await refreshTasksAndQueues();
    } catch (err) {
      if (
        activeTaskIdRef.current === requestedTaskId &&
        verifySeqRef.current === seq
      ) {
        pushToast(
          "error",
          formatIpcError(err, "Checksum verification failed")
        );
      }
    } finally {
      if (
        activeTaskIdRef.current === requestedTaskId &&
        verifySeqRef.current === seq
      ) {
        setVerifying(false);
      }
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

  const isSameAlgo = computedAlgo === null || computedAlgo === algo;
  const displayedMatched = isSameAlgo ? localMatched : null;
  const canVerify = task.status === "completed" && !verifying;

  return (
    <div className="rounded-xl glass-card p-3.5 flex flex-col gap-3">
      <div className="flex items-start justify-between gap-2">
        <div className="flex items-center gap-2.5 min-w-0">
          <div className="w-8 h-8 rounded-lg bg-[var(--accent-soft)] text-cobalt-hover flex items-center justify-center shrink-0">
            <Fingerprint className="w-4 h-4" />
          </div>
          <div className="min-w-0">
            <h4 className="text-xs font-semibold text-fg truncate">
              {t.checksum.title}
            </h4>
            <p className="text-[11px] text-fg-muted leading-snug">
              {t.checksum.subtitle}
            </p>
          </div>
        </div>
      </div>

      {/* Verdict Badge */}
      {displayedMatched === true && (
        <span className="inline-flex self-start items-center gap-1.5 px-2.5 py-1 rounded-lg text-[11px] font-mono font-semibold bg-emerald/12 text-emerald border border-emerald/30">
          <ShieldCheck className="w-3.5 h-3.5" />
          {t.checksum.badgeMatch}
        </span>
      )}
      {displayedMatched === false && (
        <span className="inline-flex self-start items-center gap-1.5 px-2.5 py-1 rounded-lg text-[11px] font-mono font-semibold bg-crimson/12 text-crimson border border-crimson/30">
          <ShieldAlert className="w-3.5 h-3.5" />
          {t.checksum.badgeMismatch}
        </span>
      )}
      {displayedMatched === null && localComputed && isSameAlgo && (
        <span className="inline-flex self-start items-center gap-1.5 px-2.5 py-1 rounded-lg text-[11px] font-mono font-semibold bg-[var(--accent-soft)] text-cobalt-hover border border-cobalt/25">
          {t.checksum.badgeComputed}
        </span>
      )}

      {/* Algorithm Segmented Picker */}
      <div className="grid grid-cols-3 gap-1 p-0.5 rounded-lg bg-[var(--bg-elevated)] border border-hairline font-mono text-[11px]">
        {ALGORITHMS.map((item) => {
          const active = algo === item.value;
          return (
            <button
              key={item.value}
              type="button"
              onClick={() => setAlgo(item.value)}
              className={`py-1 rounded-md transition-colors cursor-pointer ${
                active
                  ? "bg-[var(--bg-surface)] text-fg font-semibold shadow-xs"
                  : "text-fg-muted hover:text-fg"
              }`}
            >
              {item.label}
            </button>
          );
        })}
      </div>

      {/* Expected Hash + Verify Action */}
      <div className="flex flex-col gap-2">
        <input
          type="text"
          value={expected}
          onChange={(e) => setExpected(e.target.value)}
          placeholder={t.checksum.expectedPlaceholder}
          className="w-full glass-input rounded-lg px-3 py-1.5 font-mono text-xs text-fg placeholder:text-fg-muted focus:outline-none"
        />

        <button
          type="button"
          onClick={() => void handleVerify()}
          disabled={!canVerify}
          className="w-full px-3.5 py-1.5 rounded-lg aurora-cta disabled:opacity-45 text-xs font-medium flex items-center justify-center gap-1.5 cursor-pointer disabled:cursor-not-allowed"
        >
          <RefreshCw
            className={`w-3.5 h-3.5 ${verifying ? "animate-spin" : ""}`}
          />
          <span>
            {verifying ? t.checksum.verifyingBtn : t.checksum.verifyBtn}
          </span>
        </button>
      </div>

      {/* Computed Hash Output */}
      <div className="flex flex-col gap-2 bg-[var(--bg-input)] border border-hairline rounded-lg px-3 py-2.5 font-mono text-[11px]">
        <div className="flex items-center justify-between gap-2">
          <span className="text-[10px] text-fg-muted">
            {t.checksum.computedLabel} ({(computedAlgo ?? algo).toUpperCase()})
          </span>
          {localComputed && (
            <button
              type="button"
              onClick={() => void handleCopy()}
              className="px-2 py-0.5 rounded-md bg-[var(--bg-elevated)] hover:bg-[var(--bg-subtle)] text-fg text-[10px] flex items-center gap-1 shrink-0 cursor-pointer transition-colors"
            >
              {copied ? (
                <>
                  <Check className="w-3 h-3 text-emerald" />
                  <span className="text-emerald">{t.checksum.copied}</span>
                </>
              ) : (
                <>
                  <Copy className="w-3 h-3" />
                  <span>{t.checksum.copyHash}</span>
                </>
              )}
            </button>
          )}
        </div>

        {localComputed ? (
          <span
            className={`break-all select-all leading-relaxed ${
              !isSameAlgo
                ? "text-fg-muted"
                : displayedMatched === false
                  ? "text-crimson"
                  : "text-emerald"
            }`}
          >
            {localComputed}
          </span>
        ) : (
          <span className="text-fg-muted italic">
            {t.checksum.notComputedYet}
          </span>
        )}
      </div>
    </div>
  );
};
