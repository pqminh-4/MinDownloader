import React from "react";
import { motion } from "motion/react";

interface GlassSwitchProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  tone?: "cobalt" | "amber" | "emerald" | "violet";
  size?: "sm" | "md";
  disabled?: boolean;
  ariaLabel?: string;
}

const TRACK_ACTIVE: Record<NonNullable<GlassSwitchProps["tone"]>, string> = {
  cobalt:
    "bg-gradient-to-r from-indigo-500 to-sky-500 border-indigo-300/40 shadow-[0_0_14px_rgba(99,102,241,0.45)]",
  amber:
    "bg-gradient-to-r from-amber-500 to-orange-400 border-amber-300/45 shadow-[0_0_14px_rgba(245,158,11,0.42)]",
  emerald:
    "bg-gradient-to-r from-emerald-500 to-teal-400 border-emerald-300/45 shadow-[0_0_14px_rgba(16,185,129,0.42)]",
  violet:
    "bg-gradient-to-r from-violet-500 to-fuchsia-500 border-violet-300/45 shadow-[0_0_14px_rgba(168,85,247,0.42)]",
};

export const GlassSwitch: React.FC<GlassSwitchProps> = ({
  checked,
  onChange,
  tone = "cobalt",
  size = "md",
  disabled = false,
  ariaLabel,
}) => {
  const isSm = size === "sm";
  return (
    <button
      type="button"
      role="switch"
      disabled={disabled}
      aria-checked={checked}
      aria-disabled={disabled}
      aria-label={ariaLabel}
      onClick={(e) => {
        e.stopPropagation();
        if (disabled) return;
        onChange(!checked);
      }}
      className={`relative inline-flex items-center rounded-full border p-0.5 transition-all duration-200 shrink-0 ${
        disabled ? "cursor-not-allowed opacity-50" : "cursor-pointer"
      } ${isSm ? "w-7 h-4" : "w-9 h-5"} ${
        checked
          ? TRACK_ACTIVE[tone]
          : "bg-subtle/80 border-hairline hover:border-strong"
      }`}
    >
      <motion.span
        layout
        transition={{ type: "spring", stiffness: 560, damping: 32 }}
        className={`rounded-full bg-white shadow-sm ${
          isSm ? "w-3 h-3" : "w-3.5 h-3.5"
        } ${checked ? "ml-auto" : "mr-auto"}`}
      />
    </button>
  );
};
