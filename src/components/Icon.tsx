import type { JSX } from "solid-js";

// Inline strokes instead of an icon package: ten icons do not need a dependency.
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
