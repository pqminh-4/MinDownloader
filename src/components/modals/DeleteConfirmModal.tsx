import React, { useState } from "react";
import { AlertTriangle, Trash2, X } from "lucide-react";
import { useI18n } from "../../hooks/useI18n";
import { tauriClient } from "../../services/tauriClient";
import { useStudioStore } from "../../stores/useStudioStore";

export const DeleteConfirmModal: React.FC = () => {
  const { t } = useI18n();
  const deleteModal = useStudioStore((s) => s.deleteModal);
  const closeDeleteModal = useStudioStore((s) => s.closeDeleteModal);
  const tasks = useStudioStore((s) => s.tasks);
  const setCheckedTasks = useStudioStore((s) => s.setCheckedTasks);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);

  const [deleteOnDisk, setDeleteOnDisk] = useState(false);
  const [busy, setBusy] = useState(false);

  if (!deleteModal.open || deleteModal.taskIds.length === 0) return null;

  const targetTasks = tasks.filter((x) => deleteModal.taskIds.includes(x.id));

  const handleConfirm = async () => {
    setBusy(true);
    try {
      for (const id of deleteModal.taskIds) {
        await tauriClient.deleteDownload(id, deleteOnDisk);
      }
      setCheckedTasks([]);
      await refreshTasksAndQueues();
      setDeleteOnDisk(false);
      closeDeleteModal();
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 bg-black/65 backdrop-blur-xs flex items-center justify-center p-4">
      <div className="w-full max-w-md bg-surface border border-hairline rounded-xl shadow-2xl overflow-hidden">
        <div className="px-5 py-3.5 bg-elevated/80 border-b border-hairline flex items-center justify-between">
          <div className="flex items-center gap-2 text-crimson font-semibold text-sm">
            <Trash2 className="w-4 h-4" />
            <span>{t.deleteModal.title}</span>
          </div>
          <button
            type="button"
            onClick={closeDeleteModal}
            className="p-1 rounded text-fg-muted hover:text-fg cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5 space-y-3.5 text-xs">
          <p className="text-fg-secondary">
            {targetTasks.length <= 1 ? (
              <>
                {t.deleteModal.subtitleSingle}{" "}
                <strong className="text-fg font-mono">{targetTasks[0]?.fileName}</strong>
              </>
            ) : (
              <>
                <strong className="text-fg font-mono">{targetTasks.length}</strong>{" "}
                {t.deleteModal.subtitleMulti}
              </>
            )}
          </p>

          <label className="flex items-start gap-2.5 p-3 rounded-lg bg-canvas border border-hairline cursor-pointer">
            <input
              type="checkbox"
              checked={deleteOnDisk}
              onChange={(e) => setDeleteOnDisk(e.target.checked)}
              className="accent-red-600 mt-0.5"
            />
            <span className="font-medium text-fg">{t.deleteModal.deleteDiskCheckbox}</span>
          </label>

          {deleteOnDisk && (
            <div className="p-2.5 rounded-lg bg-crimson/10 border border-crimson/30 text-crimson flex items-start gap-2">
              <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" />
              <span>{t.deleteModal.deleteDiskWarning}</span>
            </div>
          )}
        </div>

        <div className="px-5 py-3 bg-elevated/70 border-t border-hairline flex justify-end gap-2">
          <button
            type="button"
            onClick={closeDeleteModal}
            className="px-3.5 py-1.5 rounded-lg border border-hairline text-xs text-fg-secondary hover:text-fg cursor-pointer"
          >
            {t.deleteModal.cancel}
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={handleConfirm}
            className="px-4 py-1.5 rounded-lg bg-crimson hover:opacity-90 text-white text-xs font-semibold cursor-pointer disabled:opacity-50"
          >
            {t.deleteModal.confirm}
          </button>
        </div>
      </div>
    </div>
  );
};
