import React, { useEffect, useRef, useState } from "react";
import { motion } from "motion/react";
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
  { value: "sha256", label: "SHA-256" },
  { value: "blake3", label: "BLAKE3" },
  { value: "md5", label: "MD5" },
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
    setComputedAlgo(task.computedChecksum ? task.checksumAlgo ?? "sha256" : null);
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
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2.5">
          <div className="w-8 h-8 rounded-lg bg-indigo-500/15 border border-indigo-400/35 text-aurora-cyan flex items-center justify-center">
            <Fingerprint className="w-4 h-4" />
          </div>
          <div>
            <h4 className="text-xs font-bold text-fg">{t.checksum.title}</h4>
            <p className="text-[11px] text-fg-muted">{t.checksum.subtitle}</p>
          </div>
        </div>

        {/* Verification Verdict Badge */}
        {displayedMatched === true && (
          <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-mono font-bold bg-emerald/16 text-emerald border border-emerald/40 shadow-[0_0_16px_rgba(16,185,129,0.2)]">
            <ShieldCheck className="w-4 h-4" />
            {t.checksum.badgeMatch}
          </span>
        )}
        {displayedMatched === false && (
          <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-mono font-bold bg-crimson/16 text-crimson border border-crimson/40 shadow-[0_0_16px_rgba(244,63,94,0.2)]">
            <ShieldAlert className="w-4 h-4" />
            {t.checksum.badgeMismatch}
          </span>
        )}
        {displayedMatched === null && localComputed && isSameAlgo && (
          <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-mono font-bold bg-indigo-500/16 text-aurora-cyan border border-indigo-400/40">
            {t.checksum.badgeComputed}
          </span>
        )}
      </div>

      {/* Controls Row */}
      <div className="flex flex-col md:flex-row items-stretch md:items-center gap-2">
        <div className="flex items-center glass-pill rounded-lg p-0.5 font-mono text-xs shrink-0">
          {ALGORITHMS.map((item) => {
            const active = algo === item.value;
            return (
              <button
                key={item.value}
                type="button"
                onClick={() => setAlgo(item.value)}
                className={`relative px-2.5 py-1 rounded-md transition-colors cursor-pointer ${
                  active ? "text-white font-bold" : "text-fg-muted hover:text-fg"
                }`}
              >
                {active && (
                  <motion.span
                    layoutId="checksum-algo-pill"
                    transition={{ type: "spring", stiffness: 520, damping: 34 }}
                    className="absolute inset-0 rounded-md bg-gradient-to-r from-indigo-500 to-sky-500 shadow-[0_0_12px_rgba(99,102,241,0.45)]"
                  />
                )}
                <span className="relative z-10">{item.label}</span>
              </button>
            );
          })}
        </div>

        <input
          type="text"
          value={expected}
          onChange={(e) => setExpected(e.target.value)}
          placeholder={t.checksum.expectedPlaceholder}
          className="flex-1 glass-input rounded-lg px-3 py-1.5 font-mono text-xs text-fg placeholder:text-fg-muted focus:outline-none"
        />

        <button
          type="button"
          onClick={() => void handleVerify()}
          disabled={!canVerify}
          className="px-3.5 py-1.5 rounded-lg aurora-cta disabled:opacity-50 text-xs font-semibold flex items-center justify-center gap-1.5 cursor-pointer disabled:cursor-not-allowed shrink-0"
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
      <div className="flex items-center justify-between gap-2 bg-[var(--bg-input)] border border-hairline rounded-lg px-3 py-2 font-mono text-xs">
        <div className="min-w-0 flex-1">
          <span className="text-[10px] text-fg-muted block">
            {t.checksum.computedLabel} ({(computedAlgo ?? algo).toUpperCase()})
          </span>
          {localComputed ? (
            <span
              className={`break-all select-all ${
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

        {localComputed && (
          <button
            type="button"
            onClick={() => void handleCopy()}
            className="px-2.5 py-1.5 rounded-lg glass-card-interactive text-fg text-[11px] flex items-center gap-1 shrink-0 cursor-pointer"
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
