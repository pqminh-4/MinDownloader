import React, { useState } from "react";
import { AlertTriangle, Trash2, X } from "lucide-react";
import { useI18n } from "../../hooks/useI18n";
import { tauriClient } from "../../services/tauriClient";
import { useStudioStore } from "../../stores/useStudioStore";
import { GlassModal } from "../ui/GlassModal";
import { GlassSwitch } from "../ui/GlassSwitch";

export const DeleteConfirmModal: React.FC = () => {
  const { t } = useI18n();
  const deleteModal = useStudioStore((s) => s.deleteModal);
  const closeDeleteModal = useStudioStore((s) => s.closeDeleteModal);
  const tasks = useStudioStore((s) => s.tasks);
  const setCheckedTasks = useStudioStore((s) => s.setCheckedTasks);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);

  const [deleteOnDisk, setDeleteOnDisk] = useState(false);
  const [busy, setBusy] = useState(false);

  const isOpen = deleteModal.open && deleteModal.taskIds.length > 0;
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
    <GlassModal
      open={isOpen}
      onClose={closeDeleteModal}
      maxWidthClass="max-w-md"
      accent="crimson"
    >
      <div className="px-5 py-3.5 bg-elevated/45 border-b border-hairline flex items-center justify-between">
        <div className="flex items-center gap-2.5 text-crimson font-bold text-sm">
          <div className="w-7 h-7 rounded-lg bg-crimson/15 border border-crimson/35 flex items-center justify-center">
            <Trash2 className="w-3.5 h-3.5" />
          </div>
          <span>{t.deleteModal.title}</span>
        </div>
        <button
          type="button"
          onClick={closeDeleteModal}
          className="p-1.5 rounded-lg text-fg-muted hover:text-fg hover:bg-subtle/70 transition-colors cursor-pointer"
        >
          <X className="w-4 h-4" />
        </button>
      </div>

      <div className="p-5 space-y-3.5 text-xs">
        <p className="text-fg-secondary leading-relaxed">
          {targetTasks.length <= 1 ? (
            <>
              {t.deleteModal.subtitleSingle}{" "}
              <strong className="text-fg font-mono">
                {targetTasks[0]?.fileName}
              </strong>
            </>
          ) : (
            <>
              <strong className="text-fg font-mono">{targetTasks.length}</strong>{" "}
              {t.deleteModal.subtitleMulti}
            </>
          )}
        </p>

        <div
          onClick={() => setDeleteOnDisk(!deleteOnDisk)}
          className="flex items-center justify-between gap-3 p-3 rounded-xl glass-card-interactive cursor-pointer"
        >
          <span className="font-medium text-fg">
            {t.deleteModal.deleteDiskCheckbox}
          </span>
          <GlassSwitch
            size="sm"
            tone="amber"
            checked={deleteOnDisk}
            onChange={setDeleteOnDisk}
          />
        </div>

        {deleteOnDisk && (
          <div className="p-3 rounded-xl bg-crimson/12 border border-crimson/35 text-crimson flex items-start gap-2">
            <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" />
            <span>{t.deleteModal.deleteDiskWarning}</span>
          </div>
        )}
      </div>

      <div className="px-5 py-3 bg-elevated/40 border-t border-hairline flex justify-end gap-2">
        <button
          type="button"
          onClick={closeDeleteModal}
          className="px-3.5 py-1.5 rounded-lg glass-card-interactive text-xs text-fg-secondary hover:text-fg cursor-pointer"
        >
          {t.deleteModal.cancel}
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => void handleConfirm()}
          className="px-4 py-1.5 rounded-lg bg-gradient-to-r from-rose-600 to-crimson hover:brightness-110 text-white text-xs font-semibold shadow-[0_6px_20px_-4px_rgba(244,63,94,0.55)] cursor-pointer disabled:opacity-50 transition-all"
        >
          {t.deleteModal.confirm}
        </button>
      </div>
    </GlassModal>
  );
};
