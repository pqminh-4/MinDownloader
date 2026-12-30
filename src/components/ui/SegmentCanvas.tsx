import React, { useEffect, useRef, useState } from "react";
import type { SegmentSnapshot, TaskStatus } from "../../types/ipc";
import { useI18n } from "../../hooks/useI18n";
import { useStudioStore } from "../../stores/useStudioStore";
import { formatBytes, formatSpeed } from "../../utils/formatters";
import {
  hitTestSegmentAtX,
  type SegmentHitResult,
} from "../../utils/telemetryDiff";

interface SegmentCanvasProps {
  segments: SegmentSnapshot[];
  totalBytes: number | null;
  status: TaskStatus;
  height?: number;
  interactive?: boolean;
  className?: string;
}

function drawRoundedRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number
) {
  const radius = Math.min(r, w / 2, h / 2);
  if (radius <= 0.25) {
    ctx.fillRect(x, y, w, h);
    return;
  }
  ctx.beginPath();
  ctx.moveTo(x + radius, y);
  ctx.arcTo(x + w, y, x + w, y + h, radius);
  ctx.arcTo(x + w, y + h, x, y + h, radius);
  ctx.arcTo(x, y + h, x, y, radius);
  ctx.arcTo(x, y, x + w, y, radius);
  ctx.closePath();
  ctx.fill();
}

/**
 * Retina DPR-aware HTML5 Canvas renderer for proportional HTTP Range byte segments.
 * Draws 1..64 segments in <0.2ms without mutating dozens of DOM nodes per 140ms tick.
 */
export const SegmentCanvas: React.FC<SegmentCanvasProps> = React.memo(
  ({
    segments,
    totalBytes,
    status,
    height = 8,
    interactive = true,
    className = "",
  }) => {
    const { t } = useI18n();
    const containerRef = useRef<HTMLDivElement>(null);
    const canvasRef = useRef<HTMLCanvasElement>(null);
    const theme = useStudioStore((s) => s.resolvedTheme);
    const [width, setWidth] = useState<number>(300);
    const [hovered, setHovered] = useState<SegmentHitResult | null>(null);

    useEffect(() => {
      const el = containerRef.current;
      if (!el) return;

      const updateSize = () => {
        const nextW = Math.max(1, Math.round(el.clientWidth));
        setWidth((prev) => (prev === nextW ? prev : nextW));
      };

      updateSize();

      if (typeof ResizeObserver !== "undefined") {
        const observer = new ResizeObserver(updateSize);
        observer.observe(el);
        return () => observer.disconnect();
      }
      window.addEventListener("resize", updateSize);
      return () => window.removeEventListener("resize", updateSize);
    }, []);

    useEffect(() => {
      const canvas = canvasRef.current;
      if (!canvas) return;
      const ctx = canvas.getContext("2d");
      if (!ctx) return;

      const rafId = window.requestAnimationFrame(() => {
        const dpr = Math.min(window.devicePixelRatio || 1, 2);
        const targetW = Math.max(1, Math.round(width * dpr));
        const targetH = Math.max(1, Math.round(height * dpr));

        if (canvas.width !== targetW || canvas.height !== targetH) {
          canvas.width = targetW;
          canvas.height = targetH;
        }

        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        ctx.clearRect(0, 0, width, height);

        const isDark = document.documentElement.classList.contains("dark");
        const trackBg = isDark
          ? "rgba(255, 255, 255, 0.055)"
          : "rgba(15, 23, 42, 0.075)";
        const radius = Math.min(3, height / 2);

        if (!segments || segments.length === 0) {
          ctx.fillStyle = trackBg;
          drawRoundedRect(ctx, 0, 0, width, height, radius);
          if (status === "completed") {
            ctx.fillStyle = "#10B981";
            drawRoundedRect(ctx, 0, 0, width, height, radius);
          }
          return;
        }

        const effectiveTotal =
          totalBytes && totalBytes > 0
            ? totalBytes
            : segments.reduce(
                (acc, s) => acc + Math.max(1, s.endByte - s.startByte + 1),
                0
              );

        const gap = segments.length > 24 ? 1 : 1.5;
        const totalGaps = Math.max(0, segments.length - 1) * gap;
        const usableWidth = Math.max(1, width - totalGaps);

        let cursorX = 0;
        for (let i = 0; i < segments.length; i++) {
          const seg = segments[i];
          const len = Math.max(1, seg.endByte - seg.startByte + 1);
          const segW = Math.max(
            2,
            effectiveTotal > 0 ? (len / effectiveTotal) * usableWidth : usableWidth / segments.length
          );
          const drawW =
            i === segments.length - 1 ? Math.max(1, width - cursorX) : segW;

          // Empty segment slot
          ctx.fillStyle = trackBg;
          drawRoundedRect(ctx, cursorX, 0, drawW, height, Math.min(2, radius));

          // Filled portion of segment
          const done =
            seg.state === "completed" || status === "completed"
              ? len
              : Math.max(0, Math.min(len, seg.currentByte - seg.startByte));
          const pct = Math.max(0, Math.min(1, done / len));

          if (pct > 0) {
            const fillW = Math.max(1.2, drawW * pct);
            if (seg.state === "failed") {
              ctx.fillStyle = "#F43F5E";
            } else if (seg.state === "completed" || status === "completed") {
              ctx.fillStyle = "#10B981";
            } else if (seg.wasSplit && seg.state === "downloading") {
              ctx.fillStyle = "#F59E0B";
            } else if (seg.state === "downloading") {
              const grad = ctx.createLinearGradient(cursorX, 0, cursorX + fillW, 0);
              grad.addColorStop(0, "#2563EB");
              grad.addColorStop(1, "#38BDF8");
              ctx.fillStyle = grad;
            } else if (status === "paused" || status === "queued") {
              ctx.fillStyle = isDark ? "#64748B" : "#94A3B8";
            } else {
              ctx.fillStyle = "#3B82F6";
            }
            drawRoundedRect(ctx, cursorX, 0, fillW, height, Math.min(2, radius));
          }

          // Subtle hover highlight ring
          if (hovered && hovered.segment.index === seg.index) {
            ctx.strokeStyle = isDark
              ? "rgba(255, 255, 255, 0.72)"
              : "rgba(15, 23, 42, 0.55)";
            ctx.lineWidth = 1;
            ctx.strokeRect(
              cursorX + 0.5,
              0.5,
              Math.max(1, drawW - 1),
              Math.max(1, height - 1)
            );
          }

          cursorX += drawW + gap;
        }
      });

      return () => window.cancelAnimationFrame(rafId);
    }, [segments, totalBytes, status, width, height, hovered, theme]);

    const handleMouseMove = (e: React.MouseEvent<HTMLDivElement>) => {
      if (!interactive || segments.length === 0) return;
      const rect = e.currentTarget.getBoundingClientRect();
      if (rect.width <= 0) return;
      const normX = (e.clientX - rect.left) / rect.width;
      setHovered(hitTestSegmentAtX(segments, totalBytes, normX));
    };

    return (
      <div
        ref={containerRef}
        onMouseMove={handleMouseMove}
        onMouseLeave={() => setHovered(null)}
        className={`relative w-full select-none ${interactive ? "cursor-crosshair" : ""} ${className}`}
        style={{ height }}
      >
        <canvas
          ref={canvasRef}
          className="block w-full h-full"
          style={{ width: "100%", height }}
        />

        {interactive && hovered && (
          <div
            className="pointer-events-none absolute -top-9 z-30 -translate-x-1/2 whitespace-nowrap rounded-lg surface-popover px-2 py-1 text-[10px] font-mono text-fg flex items-center gap-1.5"
            style={{ left: `${(hovered.centerXRatio * 100).toFixed(1)}%` }}
          >
            <span className="font-semibold text-cobalt-hover">
              #{(hovered.segment.index + 1).toString().padStart(2, "0")}
            </span>
            <span className="text-fg-muted">·</span>
            <span className="font-semibold">{hovered.percent.toFixed(0)}%</span>
            {hovered.segment.speedBps > 0 && (
              <>
                <span className="text-fg-muted">·</span>
                <span className="text-emerald font-semibold">
                  {formatSpeed(hovered.segment.speedBps)}
                </span>
              </>
            )}
            <span className="text-fg-muted hidden sm:inline">
              ({formatBytes(hovered.downloadedBytes)}/{formatBytes(hovered.lengthBytes)})
            </span>
            {hovered.segment.wasSplit && (
              <span className="px-1 py-0.2 rounded bg-amber/15 text-amber font-semibold">
                {t.table.splitBadge}
              </span>
            )}
          </div>
        )}
      </div>
    );
  }
);

SegmentCanvas.displayName = "SegmentCanvas";
