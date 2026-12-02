import React, { useId } from "react";

interface BrandLogoProps {
  size?: number;
  active?: boolean;
  className?: string;
  dragRegion?: boolean;
}

/**
 * Min Downloader — Signature "Aurora Prism M-Arrow" Vector Brand Emblem.
 * Synchronized 1-to-1 with design/brand/min-logo-master.svg and all Tauri/Extension icons.
 */
export const BrandLogo: React.FC<BrandLogoProps> = ({
  size = 28,
  active = false,
  className = "",
  dragRegion = false,
}) => {
  const uid = useId().replace(/:/g, "");
  const clipId = `ml-clip-${uid}`;
  const bgId = `ml-bg-${uid}`;
  const orbIndigoId = `ml-orb-i-${uid}`;
  const orbCyanId = `ml-orb-c-${uid}`;
  const rimId = `ml-rim-${uid}`;
  const pillarLeftId = `ml-pl-${uid}`;
  const pillarRightId = `ml-pr-${uid}`;
  const vGradId = `ml-v-${uid}`;
  const dartId = `ml-dart-${uid}`;
  const seg1Id = `ml-s1-${uid}`;
  const seg2Id = `ml-s2-${uid}`;
  const seg3Id = `ml-s3-${uid}`;

  const isSmall = size <= 20;

  return (
    <span
      {...(dragRegion ? { "data-tauri-drag-region": true } : {})}
      className={`inline-flex items-center justify-center shrink-0 select-none transition-transform duration-200 ${
        active
          ? "drop-shadow-[0_0_12px_rgba(56,189,248,0.48)]"
          : "drop-shadow-[0_2px_8px_rgba(79,70,229,0.32)]"
      } ${className}`}
      style={{ width: size, height: size }}
    >
      <svg
        {...(dragRegion ? { "data-tauri-drag-region": true } : {})}
        xmlns="http://www.w3.org/2000/svg"
        viewBox="0 0 512 512"
        width={size}
        height={size}
        fill="none"
        aria-label="Min Downloader"
      >
        <defs>
          <clipPath id={clipId}>
            <rect x="14" y="14" width="484" height="484" rx="116" ry="116" />
          </clipPath>

          <linearGradient id={bgId} x1="40" y1="20" x2="472" y2="492" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#141F42" />
            <stop offset="48%" stopColor="#070B1A" />
            <stop offset="100%" stopColor="#0E122B" />
          </linearGradient>

          <radialGradient id={orbIndigoId} cx="132" cy="96" r="250" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#6366F1" stopOpacity="0.56" />
            <stop offset="100%" stopColor="#4F46E5" stopOpacity="0" />
          </radialGradient>

          <radialGradient id={orbCyanId} cx="404" cy="116" r="225" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#38BDF8" stopOpacity="0.40" />
            <stop offset="100%" stopColor="#0EA5E9" stopOpacity="0" />
          </radialGradient>

          <linearGradient id={rimId} x1="24" y1="20" x2="488" y2="492" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#818CF8" />
            <stop offset="45%" stopColor="#38BDF8" />
            <stop offset="80%" stopColor="#A855F7" />
            <stop offset="100%" stopColor="#6366F1" />
          </linearGradient>

          <linearGradient id={pillarLeftId} x1="104" y1="114" x2="162" y2="342" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#818CF8" />
            <stop offset="55%" stopColor="#4F46E5" />
            <stop offset="100%" stopColor="#3730A3" />
          </linearGradient>

          <linearGradient id={pillarRightId} x1="350" y1="114" x2="408" y2="342" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#7DD3FC" />
            <stop offset="55%" stopColor="#6366F1" />
            <stop offset="100%" stopColor="#6B21A8" />
          </linearGradient>

          <linearGradient id={vGradId} x1="114" y1="118" x2="398" y2="338" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#FFFFFF" />
            <stop offset="48%" stopColor="#E0F2FE" />
            <stop offset="100%" stopColor="#38BDF8" />
          </linearGradient>

          <linearGradient id={dartId} x1="256" y1="96" x2="256" y2="220" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#34D399" />
            <stop offset="55%" stopColor="#38BDF8" />
            <stop offset="100%" stopColor="#818CF8" />
          </linearGradient>

          <linearGradient id={seg1Id} x1="104" y1="392" x2="228" y2="392" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#10B981" />
            <stop offset="100%" stopColor="#34D399" />
          </linearGradient>

          <linearGradient id={seg2Id} x1="242" y1="392" x2="338" y2="392" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#38BDF8" />
            <stop offset="100%" stopColor="#6366F1" />
          </linearGradient>

          <linearGradient id={seg3Id} x1="352" y1="392" x2="408" y2="392" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#818CF8" />
            <stop offset="100%" stopColor="#C084FC" />
          </linearGradient>
        </defs>

        {/* Squircle Obsidian Glass Base */}
        <g clipPath={`url(#${clipId})`}>
          <rect x="14" y="14" width="484" height="484" fill={`url(#${bgId})`} />
          <rect x="14" y="14" width="484" height="484" fill={`url(#${orbIndigoId})`} />
          <rect x="14" y="14" width="484" height="484" fill={`url(#${orbCyanId})`} />
          {!isSmall && (
            <path
              d="M 14 14 H 498 V 188 C 392 232 120 232 14 188 Z"
              fill="#FFFFFF"
              fillOpacity="0.09"
            />
          )}
        </g>

        {/* Aurora Rim */}
        <rect
          x="18"
          y="18"
          width="476"
          height="476"
          rx="112"
          ry="112"
          stroke={`url(#${rimId})`}
          strokeWidth={isSmall ? 22 : 14}
        />

        {/* Sculptural M Outer Pillars */}
        <rect x="104" y="114" width="58" height="228" rx="29" fill={`url(#${pillarLeftId})`} />
        <rect x="350" y="114" width="58" height="228" rx="29" fill={`url(#${pillarRightId})`} />

        {/* Central Turbo Stream Dart */}
        {!isSmall && (
          <path
            d="M 237 110 C 237 101 244 94 253 94 L 259 94 C 268 94 275 101 275 110 L 275 184 L 256 216 L 237 184 Z"
            fill={`url(#${dartId})`}
            className={active ? "animate-pulse" : ""}
          />
        )}

        {/* Concentric Converging Prism V-Arrow Ribbon */}
        <path
          d="M 133 143 L 256 306 L 379 143"
          stroke={`url(#${vGradId})`}
          strokeWidth={isSmall ? 64 : 58}
          strokeLinecap="round"
          strokeLinejoin="round"
        />

        {/* Signature Multi-Segment Data Bar */}
        {isSmall ? (
          <>
            <rect x="100" y="380" width="194" height="42" rx="21" fill={`url(#${seg1Id})`} />
            <rect x="314" y="380" width="98" height="42" rx="21" fill={`url(#${seg2Id})`} />
          </>
        ) : (
          <g className={active ? "animate-pulse" : ""}>
            <rect x="104" y="374" width="122" height="36" rx="18" fill={`url(#${seg1Id})`} />
            <rect x="240" y="374" width="96" height="36" rx="18" fill={`url(#${seg2Id})`} />
            <rect x="350" y="374" width="58" height="36" rx="18" fill={`url(#${seg3Id})`} />
          </g>
        )}
      </svg>
    </span>
  );
};
