import React from "react";

interface GlassSwitchProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  tone?: "cobalt" | "amber" | "emerald" | "violet";
  size?: "sm" | "md";
  disabled?: boolean;
  ariaLabel?: string;
}

const TRACK_ACTIVE: Record<NonNullable<GlassSwitchProps["tone"]>, string> = {
  cobalt: "bg-cobalt border-cobalt",
  amber: "bg-amber border-amber",
  emerald: "bg-emerald border-emerald",
  violet: "bg-violet border-violet",
};

/**
 * Pure CSS GPU-composited toggle switch (zero layout measurement overhead).
 */
export const GlassSwitch: React.FC<GlassSwitchProps> = React.memo(
  ({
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
        className={`relative inline-flex items-center rounded-full border p-0.5 transition-colors duration-150 shrink-0 ${
          disabled ? "cursor-not-allowed opacity-50" : "cursor-pointer"
        } ${isSm ? "w-7 h-4" : "w-9 h-5"} ${
          checked
            ? TRACK_ACTIVE[tone]
            : "bg-[var(--bg-subtle)] border-hairline hover:border-strong"
        }`}
      >
        <span
          className={`rounded-full bg-white shadow-xs transition-transform duration-150 ease-out will-change-transform ${
            isSm ? "w-3 h-3" : "w-3.5 h-3.5"
          } ${
            checked
              ? isSm
                ? "translate-x-3"
                : "translate-x-4"
              : "translate-x-0"
          }`}
        />
      </button>
    );
  }
);

GlassSwitch.displayName = "GlassSwitch";
