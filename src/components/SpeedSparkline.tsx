import React, { useEffect, useRef, useState } from "react";
import { useStudioStore } from "../stores/useStudioStore";
import { formatSpeed } from "../utils/formatters";

interface SpeedSparklineProps {
  samples: number[];
  height?: number;
  accent?: "emerald" | "cobalt";
  showGrid?: boolean;
  className?: string;
}

interface Point {
  x: number;
  y: number;
}

/**
 * Retina DPR-aware HTML5 Canvas sparkline renderer.
 * Replaces SVG <feGaussianBlur> filters and DOM path churn with crisp 60-120 FPS
 * monotone-clamped cubic Bezier rendering.
 */
export const SpeedSparkline: React.FC<SpeedSparklineProps> = React.memo(
  ({
    samples,
    height = 44,
    accent = "emerald",
    showGrid = false,
    className = "",
  }) => {
    const containerRef = useRef<HTMLDivElement>(null);
    const canvasRef = useRef<HTMLCanvasElement>(null);
    const theme = useStudioStore((s) => s.resolvedTheme);
    const [width, setWidth] = useState<number>(220);

    const clean = samples.length >= 2 ? samples : [0, 0];
    const peak = Math.max(1024 * 1024, ...clean);
    const topHeadroom = peak * 1.22;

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
        const topPad = 6;
        const bottomY = height - 4;
        const usableH = Math.max(1, bottomY - topPad);
        const rightPad = 4;
        const plotW = Math.max(1, width - rightPad);

        // Optional clean dashed grid lines
        if (showGrid) {
          ctx.save();
          ctx.strokeStyle = isDark
            ? "rgba(255, 255, 255, 0.06)"
            : "rgba(15, 23, 42, 0.07)";
          ctx.lineWidth = 1;
          ctx.setLineDash([3, 3]);
          const midY = Math.round(topPad + usableH * 0.5) + 0.5;
          ctx.beginPath();
          ctx.moveTo(0, midY);
          ctx.lineTo(width, midY);
          ctx.stroke();
          ctx.restore();
        }

        const points: Point[] = clean.map((val, idx) => {
          const x = (idx / (clean.length - 1)) * plotW;
          const clamped = Math.max(0, val);
          const y = bottomY - (clamped / topHeadroom) * usableH;
          return { x, y };
        });

        const clampY = (v: number) => Math.max(topPad, Math.min(bottomY, v));
        const traceCurve = () => {
          ctx.beginPath();
          ctx.moveTo(points[0].x, points[0].y);
          for (let i = 0; i < points.length - 1; i++) {
            const p0 = points[Math.max(0, i - 1)];
            const p1 = points[i];
            const p2 = points[i + 1];
            const p3 = points[Math.min(points.length - 1, i + 2)];

            const cp1x = p1.x + (p2.x - p0.x) / 6;
            const cp1y = clampY(p1.y + (p2.y - p0.y) / 6);
            const cp2x = p2.x - (p3.x - p1.x) / 6;
            const cp2y = clampY(p2.y - (p3.y - p1.y) / 6);

            ctx.bezierCurveTo(cp1x, cp1y, cp2x, cp2y, p2.x, p2.y);
          }
        };

        const strokeStart = accent === "emerald" ? "#38BDF8" : "#3B82F6";
        const strokeEnd = accent === "emerald" ? "#10B981" : "#38BDF8";
        const areaTopRgba =
          accent === "emerald"
            ? isDark
              ? "rgba(16, 185, 129, 0.22)"
              : "rgba(16, 185, 129, 0.16)"
            : isDark
              ? "rgba(59, 130, 246, 0.22)"
              : "rgba(37, 99, 235, 0.14)";

        // Soft vertical gradient fill under curve
        traceCurve();
        ctx.lineTo(points[points.length - 1].x, height);
        ctx.lineTo(0, height);
        ctx.closePath();

        const areaGrad = ctx.createLinearGradient(0, topPad, 0, height);
        areaGrad.addColorStop(0, areaTopRgba);
        areaGrad.addColorStop(1, "rgba(16, 185, 129, 0)");
        ctx.fillStyle = areaGrad;
        ctx.fill();

        // Crisp 1.75px stroke
        traceCurve();
        const strokeGrad = ctx.createLinearGradient(0, 0, plotW, 0);
        strokeGrad.addColorStop(0, strokeStart);
        strokeGrad.addColorStop(1, strokeEnd);
        ctx.strokeStyle = strokeGrad;
        ctx.lineWidth = 1.75;
        ctx.lineCap = "round";
        ctx.lineJoin = "round";
        ctx.stroke();

        // Subtle live dot at rightmost point when active
        const latest = clean[clean.length - 1] ?? 0;
        if (latest > 0) {
          const tip = points[points.length - 1];
          ctx.beginPath();
          ctx.arc(tip.x, tip.y, 4.5, 0, Math.PI * 2);
          ctx.fillStyle =
            accent === "emerald"
              ? "rgba(16, 185, 129, 0.22)"
              : "rgba(59, 130, 246, 0.22)";
          ctx.fill();

          ctx.beginPath();
          ctx.arc(tip.x, tip.y, 2.5, 0, Math.PI * 2);
          ctx.fillStyle = strokeEnd;
          ctx.fill();
        }
      });

      return () => window.cancelAnimationFrame(rafId);
    }, [clean, topHeadroom, width, height, accent, showGrid, theme]);

    return (
      <div
        ref={containerRef}
        className={`relative w-full overflow-hidden rounded-lg bg-[var(--bg-input)] border border-hairline ${className}`}
        style={{ height }}
      >
        {showGrid && (
          <div className="pointer-events-none absolute inset-0 z-10 flex flex-col justify-between px-2 py-1 text-[9px] font-mono text-fg-muted/80">
            <span>{formatSpeed(topHeadroom)}</span>
            <span>{formatSpeed(topHeadroom * 0.5)}</span>
            <span>0 B/s</span>
          </div>
        )}
        <canvas
          ref={canvasRef}
          className="block w-full h-full"
          style={{ width: "100%", height }}
        />
      </div>
    );
  }
);

SpeedSparkline.displayName = "SpeedSparkline";
