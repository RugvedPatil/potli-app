// Inline copy of ui-renders/potli-icon.svg so it renders with no extra request
// and stays crisp at any size. Keep in step with that file.
export default function Logo(props: { size?: number }) {
  return (
    <svg
      class="logo"
      width={props.size ?? 32}
      height={props.size ?? 32}
      viewBox="0 0 512 512"
      aria-hidden="true"
    >
      <rect width="512" height="512" fill="#0F0F10" />
      <path
        d="M222 188C214 162 198 146 180 128C200 104 234 104 256 122C278 104 312 104 332 128C314 146 298 162 290 188H222Z"
        fill="#FFF1DF"
      />
      <path
        d="M301 200H211C204.925 200 200 204.925 200 211C200 217.075 204.925 222 211 222H301C307.075 222 312 217.075 312 211C312 204.925 307.075 200 301 200Z"
        fill="#FF7A50"
      />
      <path
        d="M218 234C176 260 134 302 134 348C134 394 176 408 256 408C336 408 378 394 378 348C378 302 336 260 294 234H218Z"
        fill="#FFF1DF"
      />
    </svg>
  );
}
