import React from "react";
import minDownloaderLogo from "../assets/mindownloader-logo.png";

interface BrandLogoProps {
  size?: number;
  active?: boolean;
  dragRegion?: boolean;
}

export const BrandLogo: React.FC<BrandLogoProps> = ({
  size = 28,
  active = false,
  dragRegion = false,
}) => {
  return (
    <span
      {...(dragRegion ? { "data-tauri-drag-region": true } : {})}
      className={`inline-flex items-center justify-center shrink-0 select-none rounded-[22%] overflow-hidden ${
        active ? "ring-1 ring-[var(--border-strong)]" : ""
      }`}
      style={{ width: size, height: size }}
    >
      <img
        {...(dragRegion ? { "data-tauri-drag-region": true } : {})}
        src={minDownloaderLogo}
        alt="Min Downloader"
        width={size}
        height={size}
        draggable={false}
        className="w-full h-full object-contain"
      />
    </span>
  );
};
