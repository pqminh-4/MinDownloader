import React, { useId } from "react";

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
  const uid = useId().replace(/:/g, "");
  const clipId = `sl-clip-${uid}`;
  const bgId = `sl-bg-${uid}`;
  const orbI = `sl-oi-${uid}`;
  const orbC = `sl-oc-${uid}`;
  const rimId = `sl-rim-${uid}`;
  const pL = `sl-pl-${uid}`;
  const pR = `sl-pr-${uid}`;
  const vG = `sl-vg-${uid}`;
  const dart = `sl-dt-${uid}`;
  const s1 = `sl-s1-${uid}`;
  const s2 = `sl-s2-${uid}`;
  const s3 = `sl-s3-${uid}`;

  return (
    <span
      {...(dragRegion ? { "data-tauri-drag-region": true } : {})}
      className={`inline-flex items-center justify-center shrink-0 select-none ${
        active
          ? "drop-shadow-[0_0_20px_rgba(56,189,248,0.52)]"
          : "drop-shadow-[0_6px_18px_rgba(79,70,229,0.42)]"
      }`}
      style={{ width: size, height: size }}
    >
      <svg
        {...(dragRegion ? { "data-tauri-drag-region": true } : {})}
        xmlns="http://www.w3.org/2000/svg"
        viewBox="0 0 512 512"
        width={size}
        height={size}
        fill="none"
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
          <radialGradient id={orbI} cx="132" cy="96" r="250" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#6366F1" stopOpacity="0.56" />
            <stop offset="100%" stopColor="#4F46E5" stopOpacity="0" />
          </radialGradient>
          <radialGradient id={orbC} cx="404" cy="116" r="225" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#38BDF8" stopOpacity="0.40" />
            <stop offset="100%" stopColor="#0EA5E9" stopOpacity="0" />
          </radialGradient>
          <linearGradient id={rimId} x1="24" y1="20" x2="488" y2="492" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#818CF8" />
            <stop offset="45%" stopColor="#38BDF8" />
            <stop offset="80%" stopColor="#A855F7" />
            <stop offset="100%" stopColor="#6366F1" />
          </linearGradient>
          <linearGradient id={pL} x1="104" y1="114" x2="162" y2="342" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#818CF8" />
            <stop offset="55%" stopColor="#4F46E5" />
            <stop offset="100%" stopColor="#3730A3" />
          </linearGradient>
          <linearGradient id={pR} x1="350" y1="114" x2="408" y2="342" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#7DD3FC" />
            <stop offset="55%" stopColor="#6366F1" />
            <stop offset="100%" stopColor="#6B21A8" />
          </linearGradient>
          <linearGradient id={vG} x1="114" y1="118" x2="398" y2="338" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#FFFFFF" />
            <stop offset="48%" stopColor="#E0F2FE" />
            <stop offset="100%" stopColor="#38BDF8" />
          </linearGradient>
          <linearGradient id={dart} x1="256" y1="96" x2="256" y2="220" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#34D399" />
            <stop offset="55%" stopColor="#38BDF8" />
            <stop offset="100%" stopColor="#818CF8" />
          </linearGradient>
          <linearGradient id={s1} x1="104" y1="392" x2="228" y2="392" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#10B981" />
            <stop offset="100%" stopColor="#34D399" />
          </linearGradient>
          <linearGradient id={s2} x1="242" y1="392" x2="338" y2="392" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#38BDF8" />
            <stop offset="100%" stopColor="#6366F1" />
          </linearGradient>
          <linearGradient id={s3} x1="352" y1="392" x2="408" y2="392" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#818CF8" />
            <stop offset="100%" stopColor="#C084FC" />
          </linearGradient>
        </defs>

        <g clipPath={`url(#${clipId})`}>
          <rect x="14" y="14" width="484" height="484" fill={`url(#${bgId})`} />
          <rect x="14" y="14" width="484" height="484" fill={`url(#${orbI})`} />
          <rect x="14" y="14" width="484" height="484" fill={`url(#${orbC})`} />
          <path d="M 14 14 H 498 V 188 C 392 232 120 232 14 188 Z" fill="#FFFFFF" fillOpacity="0.09" />
        </g>

        <rect x="18" y="18" width="476" height="476" rx="112" ry="112" stroke={`url(#${rimId})`} strokeWidth="14" />
        <rect x="104" y="114" width="58" height="228" rx="29" fill={`url(#${pL})`} />
        <rect x="350" y="114" width="58" height="228" rx="29" fill={`url(#${pR})`} />
        <path
          d="M 237 110 C 237 101 244 94 253 94 L 259 94 C 268 94 275 101 275 110 L 275 184 L 256 216 L 237 184 Z"
          fill={`url(#${dart})`}
          className={active ? "animate-pulse" : ""}
        />
        <path
          d="M 133 143 L 256 306 L 379 143"
          stroke={`url(#${vG})`}
          strokeWidth="58"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
        <g className={active ? "animate-pulse" : ""}>
          <rect x="104" y="374" width="122" height="36" rx="18" fill={`url(#${s1})`} />
          <rect x="240" y="374" width="96" height="36" rx="18" fill={`url(#${s2})`} />
          <rect x="350" y="374" width="58" height="36" rx="18" fill={`url(#${s3})`} />
        </g>
      </svg>
    </span>
  );
};
