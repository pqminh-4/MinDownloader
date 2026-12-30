import React, { useEffect, useState } from "react";
import {
  AlertTriangle,
  FolderOpen,
  Save,
  Sliders,
  X,
} from "lucide-react";
import type {
  ChecksumAlgorithm,
  DownloadCategory,
  TaskPostAction,
} from "../../types/ipc";
import { useI18n } from "../../hooks/useI18n";
import { tauriClient } from "../../services/tauriClient";
import { useStudioStore } from "../../stores/useStudioStore";
import {
  bpsToMbpsString,
  formatIpcError,
  parseMbpsToBps,
} from "../../utils/formatters";
import { GlassModal } from "../ui/GlassModal";

const CHECKSUM_OPTIONS: { value: ChecksumAlgorithm; label: string }[] = [
  { value: "crc32", label: "CRC32" },
  { value: "md5", label: "MD5" },
  { value: "sha1", label: "SHA-1" },
  { value: "sha256", label: "SHA-256" },
  { value: "sha512", label: "SHA-512" },
  { value: "blake3", label: "BLAKE3" },
];

export const TaskPropertiesModal: React.FC = () => {
  const { t } = useI18n();
  const propertiesModal = useStudioStore((s) => s.propertiesModal);
  const closePropertiesModal = useStudioStore((s) => s.closePropertiesModal);
  const task = useStudioStore((s) =>
    s.propertiesModal.taskId
      ? s.tasksById[s.propertiesModal.taskId] ?? null
      : null
  );
  const queues = useStudioStore((s) => s.queues);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const pushToast = useStudioStore((s) => s.pushToast);

  const [url, setUrl] = useState("");
  const [fileName, setFileName] = useState("");
  const [saveDir, setSaveDir] = useState("");
  const [category, setCategory] = useState<DownloadCategory>("other");
  const [queueId, setQueueId] = useState<string>("");
  const [maxConnections, setMaxConnections] = useState<number>(16);
  const [speedLimitMbps, setSpeedLimitMbps] = useState<string>("");
  const [referer, setReferer] = useState("");
  const [userAgent, setUserAgent] = useState("");
  const [checksumAlgo, setChecksumAlgo] = useState<ChecksumAlgorithm>("sha256");
  const [expectedChecksum, setExpectedChecksum] = useState("");
  const [postAction, setPostAction] = useState<TaskPostAction>("none");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!propertiesModal.open || !task) return;
    setUrl(task.url);
    setFileName(task.fileName);
    setSaveDir(task.saveDir);
    setCategory(task.category);
    setQueueId(task.queueId ?? "");
    setMaxConnections(task.maxConnections || 16);
    setSpeedLimitMbps(bpsToMbpsString(task.speedLimitBps));
    setReferer(task.referer ?? "");
    setUserAgent(task.userAgent ?? "");
    setChecksumAlgo(task.checksumAlgo ?? "sha256");
    setExpectedChecksum(task.expectedChecksum ?? "");
    setPostAction(task.postAction ?? "none");
  }, [propertiesModal.open, task]);

  const isActive = Boolean(
    task &&
      (task.status === "downloading" ||
        task.status === "probing" ||
        task.status === "merging_media" ||
        task.status === "verifying_checksum")
  );

  const handleBrowse = async () => {
    try {
      const picked = await tauriClient.pickDirectory(
        saveDir,
        t.addModal.browseTitle
      );
      if (picked) setSaveDir(picked);
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to open folder picker"));
    }
  };

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!task || isActive || saving) return;
    setSaving(true);
    try {
      const parsedBps = speedLimitMbps.trim()
        ? parseMbpsToBps(speedLimitMbps) ?? 0
        : 0;
      await tauriClient.updateTaskProperties({
        taskId: task.id,
        url: url.trim() || null,
        fileName: task.status === "completed" ? null : fileName.trim() || null,
        saveDir: task.status === "completed" ? null : saveDir.trim() || null,
        category,
        maxConnections,
        speedLimitBps: parsedBps,
        referer: referer.trim(),
        userAgent: userAgent.trim(),
        checksumAlgo: expectedChecksum.trim() ? checksumAlgo : null,
        expectedChecksum: expectedChecksum.trim(),
        postAction,
      });

      const nextQueue = queueId.trim() || null;
      if (nextQueue !== (task.queueId ?? null)) {
        await tauriClient.assignTaskToQueue(task.id, nextQueue);
      }

      await refreshTasksAndQueues();
      pushToast("success", t.propertiesModal.savedToast);
      closePropertiesModal();
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to update task properties"));
    } finally {
      setSaving(false);
    }
  };

  return (
    <GlassModal
      open={propertiesModal.open && Boolean(task)}
      onClose={closePropertiesModal}
      maxWidthClass="max-w-xl"
      accent="aurora"
    >
      <form
        onSubmit={(e) => void handleSave(e)}
        className="flex flex-col max-h-[88vh] min-h-0"
      >
        <div className="px-5 py-3.5 bg-elevated/45 border-b border-hairline flex items-center justify-between gap-2">
          <div className="flex items-center gap-2.5 min-w-0">
            <div className="w-8 h-8 rounded-lg bg-[var(--accent-soft)] border border-[var(--accent-border)] flex items-center justify-center text-cobalt-hover shrink-0">
              <Sliders className="w-4 h-4" />
            </div>
            <div className="min-w-0">
              <h2 className="text-sm font-bold tracking-tight text-fg truncate">
                {t.propertiesModal.title}
              </h2>
              <p className="text-[11px] text-fg-muted truncate">
                {t.propertiesModal.subtitle}
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={closePropertiesModal}
            aria-label={t.windowControls.close}
            className="p-1.5 rounded-lg text-fg-muted hover:text-fg hover:bg-subtle/70 cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5 overflow-y-auto space-y-3.5 text-xs flex-1">
          {isActive && (
            <div className="p-3 rounded-xl bg-amber/12 border border-amber/35 text-amber flex items-center gap-2">
              <AlertTriangle className="w-4 h-4 shrink-0" />
              <span>{t.propertiesModal.activeWarning}</span>
            </div>
          )}

          <div>
            <label className="block font-medium text-fg-secondary mb-1">
              {t.addModal.urlLabel}
            </label>
            <input
              type="url"
              disabled={isActive}
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              className="w-full px-3 py-2 rounded-xl glass-input font-mono text-xs text-fg disabled:opacity-50 focus:outline-none"
            />
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label className="block font-medium text-fg-secondary mb-1">
                {t.addModal.fileNameLabel}
              </label>
              <input
                type="text"
                disabled={isActive || task?.status === "completed"}
                value={fileName}
                onChange={(e) => setFileName(e.target.value)}
                className="w-full px-3 py-2 rounded-xl glass-input font-mono text-xs text-fg disabled:opacity-50 focus:outline-none"
              />
            </div>

            <div>
              <label className="block font-medium text-fg-secondary mb-1">
                {t.addModal.categoryLabel}
              </label>
              <select
                disabled={isActive}
                value={category}
                onChange={(e) => setCategory(e.target.value as DownloadCategory)}
                className="w-full px-3 py-2 rounded-xl glass-input text-xs text-fg disabled:opacity-50 focus:outline-none cursor-pointer"
              >
                <option value="compressed">{t.sidebar.catCompressed}</option>
                <option value="programs">{t.sidebar.catPrograms}</option>
                <option value="video">{t.sidebar.catVideo}</option>
                <option value="music">{t.sidebar.catMusic}</option>
                <option value="documents">{t.sidebar.catDocuments}</option>
                <option value="other">{t.sidebar.catOther}</option>
              </select>
            </div>
          </div>

          <div>
            <label className="block font-medium text-fg-secondary mb-1">
              {t.addModal.saveDirLabel}
            </label>
            <div className="flex items-center gap-2">
              <input
                type="text"
                disabled={isActive || task?.status === "completed"}
                value={saveDir}
                onChange={(e) => setSaveDir(e.target.value)}
                className="flex-1 min-w-0 px-3 py-2 rounded-xl glass-input font-mono text-xs text-fg disabled:opacity-50 focus:outline-none"
              />
              <button
                type="button"
                disabled={isActive || task?.status === "completed"}
                onClick={() => void handleBrowse()}
                className="px-3 py-2 rounded-xl glass-card-interactive text-xs font-medium text-fg flex items-center gap-1.5 shrink-0 cursor-pointer disabled:opacity-45"
              >
                <FolderOpen className="w-3.5 h-3.5 text-cobalt-hover" />
                <span>{t.addModal.browseBtn}</span>
              </button>
            </div>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
            <div>
              <label className="block font-medium text-fg-secondary mb-1">
                {t.addModal.queueLabel}
              </label>
              <select
                disabled={isActive}
                value={queueId}
                onChange={(e) => setQueueId(e.target.value)}
                className="w-full px-3 py-2 rounded-xl glass-input text-xs text-fg disabled:opacity-50 focus:outline-none cursor-pointer"
              >
                <option value="">{t.addModal.noQueue}</option>
                {queues.map((q) => (
                  <option key={q.id} value={q.id}>
                    {q.name}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label className="block font-medium text-fg-secondary mb-1">
                {t.addModal.connectionsLabel} ({maxConnections})
              </label>
              <input
                type="range"
                min={1}
                max={32}
                disabled={isActive}
                value={maxConnections}
                onChange={(e) => setMaxConnections(Number(e.target.value))}
                className="w-full mt-2 glass-range cursor-pointer disabled:opacity-50"
              />
            </div>

            <div>
              <label className="block font-medium text-fg-secondary mb-1">
                {t.addModal.speedLimitLabel}
              </label>
              <input
                type="number"
                min={0}
                step={0.5}
                disabled={isActive}
                value={speedLimitMbps}
                onChange={(e) => setSpeedLimitMbps(e.target.value)}
                placeholder={t.addModal.speedLimitPlaceholder}
                className="w-full px-3 py-2 rounded-xl glass-input font-mono text-xs text-fg disabled:opacity-50 focus:outline-none"
              />
            </div>
          </div>

          <div>
            <label className="block font-medium text-fg-secondary mb-1">
              {t.addModal.postActionLabel}
            </label>
            <select
              disabled={isActive}
              value={postAction}
              onChange={(e) => setPostAction(e.target.value as TaskPostAction)}
              className="w-full px-3 py-2 rounded-xl glass-input text-xs text-fg disabled:opacity-50 focus:outline-none cursor-pointer"
            >
              <option value="none">{t.addModal.postActionNone}</option>
              <option value="auto_extract">{t.addModal.postActionExtract}</option>
              <option value="defender_scan">{t.addModal.postActionDefender}</option>
              <option value="auto_extract_and_scan">
                {t.addModal.postActionBoth}
              </option>
            </select>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label className="block font-medium text-fg-secondary mb-1">
                {t.addModal.refererLabel}
              </label>
              <input
                type="text"
                disabled={isActive}
                value={referer}
                onChange={(e) => setReferer(e.target.value)}
                className="w-full px-3 py-2 rounded-xl glass-input font-mono text-xs text-fg disabled:opacity-50 focus:outline-none"
              />
            </div>
            <div>
              <label className="block font-medium text-fg-secondary mb-1">
                {t.addModal.userAgentLabel}
              </label>
              <input
                type="text"
                disabled={isActive}
                value={userAgent}
                onChange={(e) => setUserAgent(e.target.value)}
                className="w-full px-3 py-2 rounded-xl glass-input font-mono text-xs text-fg disabled:opacity-50 focus:outline-none"
              />
            </div>
          </div>

          <div>
            <label className="block font-medium text-fg-secondary mb-1">
              {t.addModal.expectedHashLabel}
            </label>
            <div className="flex items-center gap-2">
              <select
                disabled={isActive}
                value={checksumAlgo}
                onChange={(e) =>
                  setChecksumAlgo(e.target.value as ChecksumAlgorithm)
                }
                className="px-2.5 py-2 rounded-xl glass-input font-mono text-xs text-fg disabled:opacity-50 focus:outline-none cursor-pointer"
              >
                {CHECKSUM_OPTIONS.map((opt) => (
                  <option key={opt.value} value={opt.value}>
                    {opt.label}
                  </option>
                ))}
              </select>
              <input
                type="text"
                disabled={isActive}
                value={expectedChecksum}
                onChange={(e) => setExpectedChecksum(e.target.value)}
                placeholder="e3b0c44298fc1c149afbf4c8996fb924..."
                className="flex-1 min-w-0 px-3 py-2 rounded-xl glass-input font-mono text-xs text-fg disabled:opacity-50 focus:outline-none"
              />
            </div>
          </div>
        </div>

        <div className="px-5 py-3.5 bg-elevated/40 border-t border-hairline flex items-center justify-end gap-2">
          <button
            type="button"
            onClick={closePropertiesModal}
            className="px-3.5 py-2 rounded-lg glass-card-interactive text-xs font-medium text-fg-secondary hover:text-fg cursor-pointer"
          >
            {t.addModal.cancel}
          </button>
          <button
            type="submit"
            disabled={saving || isActive}
            className="px-4 py-2 rounded-lg aurora-cta disabled:opacity-45 text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
          >
            <Save className="w-3.5 h-3.5" />
            <span>{t.propertiesModal.saveBtn}</span>
          </button>
        </div>
      </form>
    </GlassModal>
  );
};
