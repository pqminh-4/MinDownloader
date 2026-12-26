import React from "react";
import { tauriClient } from "../../services/tauriClient";
import { useStudioStore } from "../../stores/useStudioStore";
import { MediaGrabberContent } from "../download/MediaGrabberContent";
import { GlassModal } from "../ui/GlassModal";

export const MediaGrabberModal: React.FC = () => {
  const mediaModal = useStudioStore((s) => s.mediaModal);
  const closeMediaModal = useStudioStore((s) => s.closeMediaModal);
  const refreshTasksAndQueues = useStudioStore((s) => s.refreshTasksAndQueues);
  const selectTask = useStudioStore((s) => s.selectTask);

  return (
    <GlassModal
      open={mediaModal.open}
      onClose={closeMediaModal}
      maxWidthClass="max-w-5xl"
      accent="violet"
    >
      <MediaGrabberContent
        active={mediaModal.open}
        variant="modal"
        initialUrl={mediaModal.initialUrl}
        interceptPayload={mediaModal.interceptPayload}
        onCancel={closeMediaModal}
        onTaskCreated={async (created, enqueueOnly) => {
          await refreshTasksAndQueues();
          selectTask(created.id);
          closeMediaModal();
          if (
            !enqueueOnly &&
            useStudioStore.getState().settings.autoOpenTransferWindowManual
          ) {
            void tauriClient.openTransferWindow(created.id);
          }
        }}
      />
    </GlassModal>
  );
};
