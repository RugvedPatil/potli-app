import { Show } from "solid-js";
import { domain, priceText } from "../lib/format";
import type { Link } from "../lib/types";
import Thumb from "./Thumb";

export default function LinkRow(props: {
  link: Link;
  /** Left column: list number, or nothing in search results. */
  index?: number;
  /** Extra context after the domain, e.g. the potli name in search. */
  context?: string;
  onTap: () => void;
}) {
  return (
    <li>
      <button
        type="button"
        class="link-row"
        classList={{ done: props.link.done }}
        onClick={() => props.onTap()}
      >
        <Show when={props.index !== undefined}>
          <span class="link-index">{props.index}</span>
        </Show>
        <Thumb link={props.link} />
        <span class="link-text">
          <span class="link-title">{props.link.title ?? domain(props.link.url)}</span>
          <span class="link-domain">
            {domain(props.link.url)}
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
