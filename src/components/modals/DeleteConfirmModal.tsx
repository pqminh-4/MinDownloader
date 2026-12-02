import React, { useEffect, useState } from "react";
import { AlertTriangle, Trash2, X } from "lucide-react";
import { useI18n } from "../../hooks/useI18n";
import { tauriClient } from "../../services/tauriClient";
import { useStudioStore } from "../../stores/useStudioStore";
import { formatIpcError } from "../../utils/formatters";
import { GlassModal } from "../ui/GlassModal";
import { GlassSwitch } from "../ui/GlassSwitch";

export const DeleteConfirmModal: React.FC = () => {
  const { t } = useI18n();
  const deleteModal = useStudioStore((s) => s.deleteModal);
  const closeDeleteModal = useStudioStore((s) => s.closeDeleteModal);
  const tasks = useStudioStore((s) => s.tasks);
  const checkedTaskIds = useStudioStore((s) => s.checkedTaskIds);
  const setCheckedTasks = useStudioStore((s) => s.setCheckedTasks);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const pushToast = useStudioStore((s) => s.pushToast);

  const [deleteOnDisk, setDeleteOnDisk] = useState(false);
  const [busy, setBusy] = useState(false);

  // Always default destructive disk deletion toggle back to false when opening/closing
  useEffect(() => {
    setDeleteOnDisk(false);
  }, [deleteModal.open, deleteModal.taskIds]);

  const isOpen = deleteModal.open && deleteModal.taskIds.length > 0;
  const targetTasks = tasks.filter((x) => deleteModal.taskIds.includes(x.id));

  const handleClose = () => {
    setDeleteOnDisk(false);
    closeDeleteModal();
  };

  const handleConfirm = async () => {
    setBusy(true);
    try {
      const deletedIds = new Set<string>();
      const failures: string[] = [];
      for (const id of deleteModal.taskIds) {
        try {
          await tauriClient.deleteDownload(id, deleteOnDisk);
          deletedIds.add(id);
        } catch (err) {
          failures.push(formatIpcError(err, "Failed to delete download"));
        }
      }
      if (deletedIds.size > 0) {
        setCheckedTasks(checkedTaskIds.filter((id) => !deletedIds.has(id)));
      }
      await refreshTasksAndQueues();
      if (failures.length > 0) {
        pushToast("error", failures[0]);
      } else {
        setDeleteOnDisk(false);
        closeDeleteModal();
      }
    } catch (err) {
      pushToast("error", formatIpcError(err, "Failed to delete download"));
    } finally {
      setBusy(false);
    }
  };

  return (
    <GlassModal
      open={isOpen}
      onClose={handleClose}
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
          onClick={handleClose}
          className="p-1.5 rounded-lg text-fg-muted hover:text-fg hover:bg-subtle/70 transition-colors cursor-pointer"
        >
          <X className="w-4 h-4" />
        </button>
      </div>

      <div className="p-5 space-y-3.5 text-xs">
        <div className="text-fg-secondary leading-relaxed space-y-1.5">
          {targetTasks.length <= 1 ? (
            <>
              <p>{t.deleteModal.subtitleSingle}</p>
              {targetTasks[0]?.fileName && (
                <div className="px-2.5 py-1.5 rounded-lg bg-subtle/60 border border-hairline font-mono text-[11px] text-fg break-all">
                  {targetTasks[0].fileName}
                </div>
              )}
            </>
          ) : (
            <p>
              <strong className="text-fg font-mono">{targetTasks.length}</strong>{" "}
              {t.deleteModal.subtitleMulti}
            </p>
          )}
        </div>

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
          onClick={handleClose}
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
