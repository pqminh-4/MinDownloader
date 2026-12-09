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

/**
 * Crisp single-layer modal container (zero double-stacked backdrop-filter blur).
 */
export const GlassModal: React.FC<GlassModalProps> = ({
  open,
  onClose,
  maxWidthClass = "max-w-2xl",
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
          transition={{ duration: 0.14, ease: "easeOut" }}
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) {
              onClose();
            }
          }}
          className={`fixed inset-0 z-50 bg-slate-950/45 dark:bg-black/62 backdrop-blur-[4px] flex justify-center p-4 ${
            alignTop ? "items-start pt-[11vh]" : "items-center"
          }`}
        >
          <motion.div
            key="glass-modal-panel"
            role="dialog"
            aria-modal="true"
            initial={{ opacity: 0, scale: 0.97, y: 6 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.98, y: 4 }}
            transition={{ duration: 0.15, ease: [0.22, 1, 0.36, 1] }}
            onMouseDown={(e) => e.stopPropagation()}
            className={`w-full ${maxWidthClass} rounded-2xl glass-modal overflow-hidden flex flex-col max-h-[90vh]`}
          >
            {children}
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
