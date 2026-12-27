import { Show, onCleanup } from "solid-js";
import { domain, itemLabel, priceText } from "../lib/format";
import type { Link } from "../lib/types";
import Icon from "./Icon";
import Thumb from "./Thumb";

const LONG_PRESS_MS = 450;
/** A finger that moves this far is scrolling, not pressing. */
const MOVE_SLOP = 10;

export default function LinkRow(props: {
  link: Link;
  /** Left column: list number, or nothing in search results. */
  index?: number;
  /** Extra context after the domain, e.g. the potli name in search. */
  context?: string;
  /** Set while selecting: true or false shows a check state. */
  selected?: boolean;
  onTap: () => void;
  onLongPress?: () => void;
}) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let startX = 0;
  let startY = 0;
  // The click that follows a long press must not also count as a tap.
  let fired = false;
  onCleanup(() => clearTimeout(timer));

  const down = (e: PointerEvent) => {
    if (!props.onLongPress) return;
    fired = false;
    startX = e.clientX;
    startY = e.clientY;
    clearTimeout(timer);
    timer = setTimeout(() => {
      fired = true;
      props.onLongPress?.();
    }, LONG_PRESS_MS);
  };
  const move = (e: PointerEvent) => {
    if (Math.abs(e.clientX - startX) > MOVE_SLOP || Math.abs(e.clientY - startY) > MOVE_SLOP) {
      clearTimeout(timer);
    }
  };
  const cancel = () => clearTimeout(timer);

  return (
    <li>
      <button
        type="button"
        class="link-row"
        classList={{ done: props.link.done, selected: props.selected === true }}
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={cancel}
        onPointerCancel={cancel}
        onPointerLeave={cancel}
        // WebView's own long-press menu would fight the selection.
        onContextMenu={(e) => props.onLongPress && e.preventDefault()}
        onClick={() => {
          if (fired) {
            fired = false;
            return;
          }
          props.onTap();
        }}
      >
        <Show when={props.index !== undefined}>
          <span class="link-index">{props.index}</span>
        </Show>
        <span class="thumb-wrap">
          <Thumb link={props.link} />
          <Show when={props.selected}>
            <span class="check-badge" aria-hidden="true">
              <Icon name="check" size={18} />
            </span>
          </Show>
        </span>
        <span class="link-text">
          <span class="link-title">{itemLabel(props.link)}</span>
          <span class="link-domain">
            {props.link.kind === "link" ? domain(props.link.url) : props.link.kind === "photo" ? "Photo" : "Note"}
            {props.context ? ` · ${props.context}` : ""}
          </span>
        </span>
        <Show when={props.link.price}>
          <span class="link-price">{priceText(props.link.price)}</span>
        </Show>
      </button>
    </li>
  );
}
