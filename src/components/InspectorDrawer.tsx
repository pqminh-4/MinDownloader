import React from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  ExternalLink,
  Fingerprint,
  FolderOpen,
  Grid,
  Terminal,
  X,
} from "lucide-react";
import { useI18n } from "../hooks/useI18n";
import { tauriClient } from "../services/tauriClient";
import { useStudioStore, type InspectorTab } from "../stores/useStudioStore";
import { extractDomain, formatIpcError } from "../utils/formatters";
import { ChecksumPanel } from "./ChecksumPanel";
import { ConnectionLog } from "./ConnectionLog";
import { SegmentMapBar } from "./SegmentMapBar";
import { HeroProgressCard } from "./ui/HeroProgressCard";

/**
 * Inner panel content: mounts ONLY when Inspector is open so telemetry updates
 * incur zero cost while collapsed.
 */
const InspectorPanelContent: React.FC<{ taskId: string }> = React.memo(
  ({ taskId }) => {
    const { t } = useI18n();
    const task = useStudioStore((s) => s.tasksById[taskId] ?? null);
    const logs = useStudioStore((s) => s.taskLogs[taskId] ?? EMPTY_LOGS);
    const inspectorTab = useStudioStore((s) => s.inspectorTab);
    const setInspectorTab = useStudioStore((s) => s.setInspectorTab);
    const closeInspector = useStudioStore((s) => s.closeInspector);
    const pushToast = useStudioStore((s) => s.pushToast);

    if (!task) {
      return (
        <div className="flex-1 flex flex-col items-center justify-center p-6 text-center text-xs text-fg-muted">
          {t.inspector.noTaskSelected}
        </div>
      );
    }

    const tabs: {
      id: InspectorTab;
      label: string;
      icon: React.ReactNode;
    }[] = [
      {
        id: "segments",
        label: t.inspector.shortTabSegments,
        icon: <Grid className="w-3.5 h-3.5" />,
      },
      {
        id: "logs",
        label: t.inspector.shortTabLogs,
        icon: <Terminal className="w-3.5 h-3.5" />,
      },
      {
        id: "checksum",
        label: t.inspector.shortTabChecksum,
        icon: <Fingerprint className="w-3.5 h-3.5" />,
      },
    ];

    const domain = extractDomain(task.url);

    return (
      <div className="flex flex-col h-full min-h-0">
        {/* Panel Header */}
        <div className="px-4 py-3 border-b border-hairline flex items-start justify-between gap-2 shrink-0">
          <div className="min-w-0">
            <h2
              className="text-[13px] font-semibold text-fg truncate leading-snug"
              title={task.fileName}
            >
              {task.fileName}
            </h2>
            <p
              className="text-[11px] font-mono text-fg-muted truncate mt-0.5"
              title={task.url}
            >
              {domain}
            </p>
          </div>

          <div className="flex items-center gap-0.5 shrink-0">
            <button
              type="button"
              onClick={() => {
                void tauriClient.openTaskFolder(task.id).catch((err) => {
                  pushToast("error", formatIpcError(err, "Failed to open folder"));
                });
              }}
              title={t.table.actionOpenFolder}
              className="w-7 h-7 icon-btn-ghost cursor-pointer"
            >
              <FolderOpen className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={() => {
                void tauriClient.openTransferWindow(task.id).catch((err) => {
                  pushToast(
                    "error",
                    formatIpcError(err, "Failed to open transfer popup")
                  );
                });
              }}
              title={t.table.actionTransferPopup}
              className="w-7 h-7 icon-btn-ghost cursor-pointer"
            >
              <ExternalLink className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onClick={closeInspector}
              title={t.inspector.collapse}
              aria-label="Close inspector"
              className="w-7 h-7 icon-btn-ghost cursor-pointer"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        {/* Hero Progress + Segmented Tabs */}
        <div className="px-4 pt-3.5 pb-2.5 space-y-3 shrink-0 border-b border-hairline">
          <HeroProgressCard task={task} compact />

          <div className="grid grid-cols-3 gap-1 p-0.5 rounded-lg bg-[var(--bg-elevated)] border border-hairline">
            {tabs.map((tab) => {
              const active = inspectorTab === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => setInspectorTab(tab.id)}
                  className={`py-1.5 px-2 rounded-md text-[11px] font-medium flex items-center justify-center gap-1.5 transition-colors cursor-pointer ${
                    active
                      ? "bg-[var(--bg-surface)] text-fg shadow-xs"
                      : "text-fg-muted hover:text-fg"
                  }`}
                >
                  <span className={active ? "text-cobalt-hover" : ""}>
                    {tab.icon}
                  </span>
                  <span className="truncate">{tab.label}</span>
                </button>
              );
            })}
          </div>
        </div>

        {/* Tab Body */}
        <div className="flex-1 min-h-0 overflow-y-auto p-4">
          {inspectorTab === "segments" ? (
            <SegmentMapBar task={task} hideRibbon />
          ) : inspectorTab === "logs" ? (
            <ConnectionLog task={task} logs={logs} layout="stacked" />
          ) : (
            <ChecksumPanel task={task} />
          )}
        </div>
      </div>
    );
  }
);

InspectorPanelContent.displayName = "InspectorPanelContent";

const EMPTY_LOGS: never[] = [];

/**
 * Right Slide-Over Inspector Panel (collapsed by default).
 * Unmounts inner telemetry subscriptions completely while hidden.
 */
export const InspectorDrawer: React.FC = () => {
  const inspectorOpen = useStudioStore((s) => s.inspectorOpen);
  const selectedTaskId = useStudioStore((s) => s.selectedTaskId);
  const isVisible = inspectorOpen && Boolean(selectedTaskId);

  return (
    <AnimatePresence initial={false}>
      {isVisible && selectedTaskId && (
        <motion.aside
          key="right-inspector-panel"
          initial={{ x: 24, opacity: 0 }}
          animate={{ x: 0, opacity: 1 }}
          exit={{ x: 24, opacity: 0 }}
          transition={{ duration: 0.16, ease: [0.22, 1, 0.36, 1] }}
          className="w-[356px] 2xl:w-[392px] shrink-0 h-full glass-drawer border-l border-hairline flex flex-col min-h-0 overflow-hidden"
        >
          <InspectorPanelContent taskId={selectedTaskId} />
        </motion.aside>
      )}
    </AnimatePresence>
  );
};
