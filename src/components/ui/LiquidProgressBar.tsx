import React from "react";
import type { TaskStatus } from "../../types/ipc";

export interface LiquidProgressBarProps {
  /** Normalized progress ratio 0..1 */
  ratio: number;
  status?: TaskStatus;
  indeterminate?: boolean;
  isMediaStream?: boolean;
  hasDynamicSplit?: boolean;
  size?: "xs" | "sm" | "md" | "lg";
  className?: string;
}

const HEIGHT_CLASS: Record<NonNullable<LiquidProgressBarProps["size"]>, string> = {
  xs: "h-[3px]",
  sm: "h-[6px]",
  md: "h-2",
  lg: "h-2.5",
};

function resolveFillClass(
  status: TaskStatus,
  isMediaStream: boolean
): string {
  if (status === "completed") return "progress-fill-completed";
  if (status === "failed") return "progress-fill-failed";
  if (status === "paused" || status === "queued") return "progress-fill-paused";
  if (isMediaStream || status === "merging_media") return "progress-fill-media";
  return "progress-fill-downloading";
}

/**
 * GPU-composited Liquid Progress Bar.
 * Uses transform: scaleX(...) + single GPU translateX specular sheen so 140ms telemetry
 * updates never trigger layout recalculation or multi-node repaint storms.
 */
export const LiquidProgressBar: React.FC<LiquidProgressBarProps> = React.memo(
  ({
    ratio,
    status = "downloading",
    indeterminate = false,
    isMediaStream = false,
    hasDynamicSplit = false,
    size = "sm",
    className = "",
  }) => {
    const clamped = Number.isFinite(ratio)
      ? Math.max(0, Math.min(1, ratio))
      : 0;
    const isActivelyFlowing =
      status === "downloading" && !indeterminate && clamped > 0.005 && clamped < 1;
    const fillClass = resolveFillClass(status, isMediaStream);

    return (
      <div
        role="progressbar"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={indeterminate ? undefined : Math.round(clamped * 100)}
        className={`progress-track w-full ${HEIGHT_CLASS[size]} ${className}`}
      >
        {indeterminate ? (
          <div className={`progress-indeterminate-bar ${fillClass}`} />
        ) : (
          <div
            className={`progress-fill-gpu ${fillClass}`}
            style={
              {
                "--progress-scale": String(clamped),
              } as React.CSSProperties
            }
          >
            {isActivelyFlowing && <span className="progress-sheen" />}
          </div>
        )}

        {/* Subtle leading-edge split indicator beacon when dynamic splitting is active */}
        {!indeterminate &&
          hasDynamicSplit &&
          status === "downloading" &&
          clamped > 0.02 &&
          clamped < 0.99 && (
            <span
              className="pointer-events-none absolute top-0 bottom-0 w-1.5 rounded-full bg-amber-300 shadow-[0_0_6px_rgba(245,158,11,0.85)]"
              style={{
                left: `calc(${(clamped * 100).toFixed(2)}% - 3px)`,
                transition: "left 180ms cubic-bezier(0.22, 1, 0.36, 1)",
              }}
            />
          )}
      </div>
    );
  }
);

LiquidProgressBar.displayName = "LiquidProgressBar";
