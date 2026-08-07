/**
 * Hand-written SVG icons. All stroke `currentColor` — no icon in this app
 * carries a hue of its own.
 */

type P = { size?: number };

const base = (size: number) => ({
  width: size,
  height: size,
  viewBox: "0 0 16 16",
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 1.25,
  strokeLinecap: "round" as const,
  strokeLinejoin: "round" as const,
});

export const IconFiles = ({ size = 16 }: P) => (
  <svg {...base(size)}>
    <path d="M2.5 3.5h4l1 1.5h6v7a1 1 0 0 1-1 1h-10a1 1 0 0 1-1-1z" />
  </svg>
);

export const IconTimeline = ({ size = 16 }: P) => (
  <svg {...base(size)}>
    <path d="M1.5 8h13" />
    <circle cx="4" cy="8" r="1.6" />
    <circle cx="8" cy="8" r="1.6" />
    <circle cx="12" cy="8" r="1.6" />
  </svg>
);

export const IconGraph = ({ size = 16 }: P) => (
  <svg {...base(size)}>
    <circle cx="3.5" cy="4" r="1.8" />
    <circle cx="12" cy="3.5" r="1.5" />
    <circle cx="8" cy="11.5" r="1.8" />
    <path d="M5 5.2 6.9 9.9M10.9 4.8 9.2 10M5.2 3.7 10.5 3.5" />
  </svg>
);

export const IconCompare = ({ size = 16 }: P) => (
  <svg {...base(size)}>
    <rect x="1.5" y="2.5" width="5" height="11" rx="1" />
    <rect x="9.5" y="2.5" width="5" height="11" rx="1" />
  </svg>
);

export const IconSettings = ({ size = 16 }: P) => (
  <svg {...base(size)}>
    <circle cx="8" cy="8" r="2" />
    <path d="M8 1.5v1.8M8 12.7v1.8M14.5 8h-1.8M3.3 8H1.5M12.6 3.4l-1.3 1.3M4.7 11.3l-1.3 1.3M12.6 12.6l-1.3-1.3M4.7 4.7 3.4 3.4" />
  </svg>
);

export const IconSearch = ({ size = 16 }: P) => (
  <svg {...base(size)}>
    <circle cx="7" cy="7" r="4.5" />
    <path d="m14 14-3.7-3.7" />
  </svg>
);

export const IconFolder = ({ size = 16 }: P) => (
  <svg {...base(size)}>
    <path d="M1.5 4.5h4.5l1.2 1.5h7.3v6.5a1 1 0 0 1-1 1H2.5a1 1 0 0 1-1-1z" />
  </svg>
);

export const IconInbox = ({ size = 16 }: P) => (
  <svg {...base(size)}>
    <path d="M1.5 9.5h3l1 2h5l1-2h3" />
    <path d="M2.6 3.2h10.8l1.1 6.3v3a1 1 0 0 1-1 1H2.5a1 1 0 0 1-1-1v-3z" />
  </svg>
);

export const IconClose = ({ size = 16 }: P) => (
  <svg {...base(size)}>
    <path d="m4 4 8 8M12 4l-8 8" />
  </svg>
);
