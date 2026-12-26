import type React from "react";

/**
 * Updates CSS custom properties (--spot-x / --spot-y) directly on the DOM node
 * for Linear / Raycast pointer-tracking radial spotlight sheen without React re-renders.
 */
export function handleSpotlightMove(e: React.MouseEvent<HTMLElement>): void {
  const rect = e.currentTarget.getBoundingClientRect();
  e.currentTarget.style.setProperty("--spot-x", `${e.clientX - rect.left}px`);
  e.currentTarget.style.setProperty("--spot-y", `${e.clientY - rect.top}px`);
}
