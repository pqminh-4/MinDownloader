import React, { useEffect } from "react";
import { AnimatePresence, motion } from "motion/react";

export type GlassModalAccent = "aurora" | "violet" | "amber" | "crimson";

interface GlassModalProps {
  open: boolean;
  onClose: () => void;
  maxWidthClass?: string;
  accent?: GlassModalAccent;
  children: React.ReactNode;
  alignTop?: boolean;
}

const BEAM_CLASS_MAP: Record<GlassModalAccent, string> = {
  aurora: "aurora-top-beam",
  violet: "aurora-top-beam aurora-top-beam-violet",
  amber: "aurora-top-beam aurora-top-beam-amber",
  crimson: "aurora-top-beam aurora-top-beam-crimson",
};

export const GlassModal: React.FC<GlassModalProps> = ({
  open,
  onClose,
  maxWidthClass = "max-w-2xl",
  accent = "aurora",
  children,
  alignTop = false,
}) => {
  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          key="glass-modal-backdrop"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.16, ease: "easeOut" }}
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) {
              onClose();
            }
          }}
          className={`fixed inset-0 z-50 bg-slate-950/60 dark:bg-[#03050b]/72 backdrop-blur-md flex justify-center p-4 ${
            alignTop ? "items-start pt-[11vh]" : "items-center"
          }`}
        >
          <motion.div
            key="glass-modal-panel"
            role="dialog"
            aria-modal="true"
            initial={{ opacity: 0, scale: 0.96, y: 10 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.97, y: 8 }}
            transition={{ type: "spring", stiffness: 460, damping: 34, mass: 0.85 }}
            onMouseDown={(e) => e.stopPropagation()}
            className={`w-full ${maxWidthClass} rounded-2xl glass-modal aurora-border-subtle ${BEAM_CLASS_MAP[accent]} overflow-hidden flex flex-col max-h-[90vh]`}
          >
            {children}
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
