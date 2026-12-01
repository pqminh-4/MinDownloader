import React from "react";
import { ChevronDown, ChevronUp, Fingerprint, Grid, Terminal } from "lucide-react";
import { useI18n } from "../hooks/useI18n";
import { useStudioStore, type InspectorTab } from "../stores/useStudioStore";
import { ChecksumPanel } from "./ChecksumPanel";
import { ConnectionLog } from "./ConnectionLog";
import { SegmentMapBar } from "./SegmentMapBar";

export const InspectorDrawer: React.FC = () => {
  const { t } = useI18n();

  const tasks = useStudioStore((s) => s.tasks);
  const selectedTaskId = useStudioStore((s) => s.selectedTaskId);
  const taskLogs = useStudioStore((s) => s.taskLogs);
  const inspectorOpen = useStudioStore((s) => s.inspectorOpen);
  const inspectorTab = useStudioStore((s) => s.inspectorTab);
  const setInspectorOpen = useStudioStore((s) => s.setInspectorOpen);
  const setInspectorTab = useStudioStore((s) => s.setInspectorTab);

  const selectedTask = tasks.find((x) => x.id === selectedTaskId) ?? null;

  const tabs: { id: InspectorTab; label: string; icon: React.ReactNode; badge?: string }[] =
    [
      {
        id: "segments",
        label: t.inspector.tabSegments,
        icon: <Grid className="w-3.5 h-3.5" />,
        badge: selectedTask
          ? `${selectedTask.activeConnections}/${selectedTask.maxConnections}`
          : undefined,
      },
      {
        id: "logs",
        label: t.inspector.tabLogs,
        icon: <Terminal className="w-3.5 h-3.5" />,
      },
      {
        id: "checksum",
        label: t.inspector.tabChecksum,
        icon: <Fingerprint className="w-3.5 h-3.5" />,
        badge: selectedTask?.checksumAlgo
          ? selectedTask.checksumAlgo.toUpperCase()
          : undefined,
      },
    ];

  return (
    <section className="shrink-0 bg-surface border-t border-hairline flex flex-col">
      {/* Inspector Tab Header Bar */}
      <div className="px-3 py-1.5 bg-elevated/70 border-b border-hairline flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-1">
          {tabs.map((tab) => {
            const active = inspectorOpen && inspectorTab === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                onClick={() => setInspectorTab(tab.id)}
                className={`px-2.5 py-1 rounded text-xs font-medium flex items-center gap-1.5 transition-colors cursor-pointer ${
                  active
                    ? "bg-surface text-cobalt font-semibold border border-hairline shadow-2xs"
                    : "text-fg-muted hover:text-fg"
                }`}
              >
                {tab.icon}
                <span>{tab.label}</span>
                {tab.badge && (
                  <span className="px-1.5 py-0.2 rounded text-[10px] font-mono bg-cobalt/15 text-cobalt tabular-nums">
                    {tab.badge}
                  </span>
                )}
              </button>
            );
          })}
        </div>

        <div className="flex items-center gap-2 text-[11px] font-mono">
          {selectedTask && (
            <div className="hidden sm:flex items-center gap-1.5 text-fg-muted">
              <span>{t.inspector.selectedTask}</span>
              <span className="px-2 py-0.5 rounded bg-surface border border-hairline text-fg font-semibold truncate max-w-[260px]">
                {selectedTask.fileName}
              </span>
            </div>
          )}
          <button
            type="button"
            onClick={() => setInspectorOpen(!inspectorOpen)}
            title={inspectorOpen ? t.inspector.collapse : t.inspector.expand}
            className="p-1 rounded bg-surface hover:bg-subtle border border-hairline text-fg-secondary hover:text-fg transition-colors cursor-pointer"
          >
            {inspectorOpen ? (
              <ChevronDown className="w-3.5 h-3.5" />
            ) : (
              <ChevronUp className="w-3.5 h-3.5" />
            )}
          </button>
        </div>
      </div>

      {/* Collapsible Content Body */}
      {inspectorOpen && (
        <div className="p-3 bg-surface max-h-[260px] overflow-y-auto">
          {!selectedTask ? (
            <div className="py-6 text-center text-xs text-fg-muted">
              {t.inspector.noTaskSelected}
            </div>
          ) : inspectorTab === "segments" ? (
            <SegmentMapBar task={selectedTask} />
          ) : inspectorTab === "logs" ? (
            <ConnectionLog
              task={selectedTask}
              logs={taskLogs[selectedTask.id] ?? []}
            />
          ) : (
            <ChecksumPanel task={selectedTask} />
          )}
        </div>
      )}
    </section>
  );
};
