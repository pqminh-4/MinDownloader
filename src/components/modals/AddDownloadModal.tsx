import React from "react";
import { tauriClient } from "../../services/tauriClient";
import { useStudioStore } from "../../stores/useStudioStore";
import { AddDownloadFormContent } from "../download/AddDownloadFormContent";
import { GlassModal } from "../ui/GlassModal";

export const AddDownloadModal: React.FC = () => {
  const addModal = useStudioStore((s) => s.addModal);
  const closeAddModal = useStudioStore((s) => s.closeAddModal);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const selectTask = useStudioStore((s) => s.selectTask);

  const isRefreshMode = Boolean(addModal.refreshTask);

  return (
    <GlassModal
      open={addModal.open}
      onClose={closeAddModal}
      maxWidthClass="max-w-2xl"
      accent={isRefreshMode ? "amber" : "aurora"}
    >
      <AddDownloadFormContent
        active={addModal.open}
        variant="modal"
        initialUrl={addModal.initialUrl}
        interceptPayload={addModal.interceptPayload}
        refreshTask={addModal.refreshTask}
        onCancel={closeAddModal}
        onRefreshDone={async () => {
          await refreshTasksAndQueues();
          closeAddModal();
        }}
        onTaskCreated={async (created, mode) => {
          await refreshTasksAndQueues();
          selectTask(created.id);
          closeAddModal();
          if (
            mode === "now" &&
            useStudioStore.getState().settings.autoOpenTransferWindowManual
          ) {
            void tauriClient.openTransferWindow(created.id);
          }
        }}
      />
    </GlassModal>
  );
};
