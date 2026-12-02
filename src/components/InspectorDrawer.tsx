import React from "react";
import { AnimatePresence, motion } from "motion/react";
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

  const tabs: {
    id: InspectorTab;
    label: string;
    icon: React.ReactNode;
    badge?: string;
  }[] = [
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
    <section className="shrink-0 glass-drawer aurora-top-beam flex flex-col">
      {/* Inspector Tab Header Bar */}
      <div className="px-3.5 py-2 border-b border-hairline/75 flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-1 p-0.5 rounded-xl glass-pill">
          {tabs.map((tab) => {
            const active = inspectorOpen && inspectorTab === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                onClick={() => setInspectorTab(tab.id)}
                className={`relative px-2.5 py-1 rounded-lg text-xs font-medium flex items-center gap-1.5 transition-colors cursor-pointer ${
                  active ? "text-fg font-semibold" : "text-fg-muted hover:text-fg"
                }`}
              >
                {active && (
                  <motion.span
                    layoutId="inspector-active-tab"
                    transition={{ type: "spring", stiffness: 500, damping: 35 }}
                    className="absolute inset-0 rounded-lg bg-indigo-500/18 border border-indigo-400/35 shadow-[inset_0_1px_0_rgba(255,255,255,0.14)]"
                  />
                )}
                <span className={`relative z-10 ${active ? "text-aurora-cyan" : ""}`}>
                  {tab.icon}
                </span>
                <span className="relative z-10">{tab.label}</span>
                {tab.badge && (
                  <span className="relative z-10 px-1.5 py-0.5 rounded-md text-[10px] font-mono bg-indigo-500/18 text-aurora-cyan border border-indigo-400/25 tabular-nums">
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
              <span className="px-2.5 py-0.5 rounded-lg glass-pill text-fg font-semibold truncate max-w-[260px]">
                {selectedTask.fileName}
              </span>
            </div>
          )}
          <button
            type="button"
            onClick={() => setInspectorOpen(!inspectorOpen)}
            title={inspectorOpen ? t.inspector.collapse : t.inspector.expand}
            className="p-1.5 rounded-lg glass-card-interactive text-fg-secondary hover:text-fg cursor-pointer"
          >
            {inspectorOpen ? (
              <ChevronDown className="w-3.5 h-3.5" />
            ) : (
              <ChevronUp className="w-3.5 h-3.5" />
            )}
          </button>
        </div>
      </div>

      {/* Smooth Spring Collapsible Body */}
      <AnimatePresence initial={false}>
        {inspectorOpen && (
          <motion.div
            key="inspector-body"
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ type: "spring", stiffness: 420, damping: 36 }}
            className="overflow-hidden"
          >
            <div className="p-3.5 max-h-[268px] overflow-y-auto">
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
          </motion.div>
        )}
      </AnimatePresence>
    </section>
  );
};
