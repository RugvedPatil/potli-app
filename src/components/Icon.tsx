import type { JSX } from "solid-js";

// Inline strokes instead of an icon package: a few dozen icons do not need a dependency.
const paths = {
  back: () => <path d="M20 12H4m7-7-7 7 7 7" />,
  sliders: () => (
    <>
      <path d="M4 8h9m4 0h3M4 16h3m4 0h9" />
      <circle cx="15" cy="8" r="2" />
      <circle cx="9" cy="16" r="2" />
    </>
  ),
  search: () => (
    <>
      <circle cx="11" cy="11" r="6.5" />
      <path d="m20 20-4.4-4.4" />
    </>
  ),
  plus: () => <path d="M12 5v14M5 12h14" />,
  note: () => <path d="M5 7h14M5 12h14M5 17h9" />,
  link: () => <path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1" />,
  lock: () => (
    <>
      <rect x="5" y="11" width="14" height="9" rx="1.5" />
      <path d="M8 11V8a4 4 0 0 1 8 0v3" />
    </>
  ),
  fingerprint: () => (
    <path d="M7.5 5.5A8 8 0 0 1 20 12v1M4 12a8 8 0 0 1 1.2-4.2M8 12a4 4 0 0 1 8 0v1.5a9 9 0 0 1-1.5 5M12 12v2a12 12 0 0 1-2.5 7M4.5 16a12 12 0 0 0 .5-4M17.5 18.5a13 13 0 0 0 .5-2.5" />
  ),
  download: () => <path d="M12 4v11m-5-5 5 5 5-5M5 20h14" />,
  more: () => (
    <g fill="currentColor" stroke="none">
      <circle cx="12" cy="5" r="1.6" />
      <circle cx="12" cy="12" r="1.6" />
      <circle cx="12" cy="19" r="1.6" />
    </g>
  ),
  open: () => <path d="M14 4h6v6m0-6-9 9m7 1v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5" />,
  trash: () => <path d="M4 7h16M9 7V4h6v3m-9 0 1 13h10l1-13m-7 4v5m4-5v5" />,
  chevron: () => <path d="m9 6 6 6-6 6" />,
  close: () => <path d="M6 6l12 12M18 6 6 18" />,
  refresh: () => <path d="M20 12a8 8 0 1 1-2.4-5.7M20 4v5h-5" />,
  down: () => <path d="m6 9 6 6 6-6" />,
  up: () => <path d="m6 15 6-6 6 6" />,
  paste: () => (
    <>
      <rect x="5" y="4" width="14" height="17" rx="1.5" />
      <path d="M9 4V3h6v1M9 10h6M9 14h6M9 18h3" />
    </>
  ),
  image: () => (
    <>
      <rect x="3" y="5" width="18" height="14" rx="1.5" />
      <path d="m3 16 5-5 5 5 3-3 5 5" />
    </>
  ),
  camera: () => (
    <>
      <path d="M4 8h3l2-3h6l2 3h3v11H4z" />
      <circle cx="12" cy="13" r="3.5" />
    </>
  ),
  copy: () => (
    <>
      <rect x="8" y="8" width="12" height="12" rx="1.5" />
      <path d="M16 8V4H4v12h4" />
    </>
  ),
  share: () => <path d="M12 15V3m-5 5 5-5 5 5M5 13v7h14v-7" />,
  edit: () => <path d="M4 20h4L19 9l-4-4L4 16zM13 7l4 4" />,
  sort: () => <path d="M8 4v16m-4-4 4 4 4-4M16 20V4m-4 4 4-4 4 4" />,
  grip: () => <path d="M6 9h12M6 15h12" />,
  check: () => <path d="m5 12 5 5 9-10" />,
} satisfies Record<string, () => JSX.Element>;

export type IconName = keyof typeof paths;

export default function Icon(props: { name: IconName; size?: number }) {
  return (
    <svg
      class="icon"
      width={props.size ?? 24}
      height={props.size ?? 24}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
    >
      {paths[props.name]()}
    </svg>
  );
}
