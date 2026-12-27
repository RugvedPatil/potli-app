import { Show, onMount, type JSX } from "solid-js";
import { back, pushBack } from "../lib/nav";

/**
 * Bottom sheet. Mount it only while open: it registers with the back stack
 * on mount, and every close (backdrop, button, Android back) goes through
 * history so the two never drift apart.
 */
export default function Sheet(props: {
  label: string;
  onClose: () => void;
  children: JSX.Element;
  footer?: JSX.Element;
  /** No handle or padding: content such as a picture runs to the edges. */
  flush?: boolean;
}) {
  onMount(() => pushBack(() => props.onClose()));

  return (
    <div class="sheet-layer">
      <div class="backdrop" onClick={() => back()} />
      <section
        class="sheet"
        classList={{ flush: props.flush }}
        role="dialog"
        aria-modal="true"
        aria-label={props.label}
      >
        <Show when={!props.flush}>
          <div class="handle" aria-hidden="true" />
        </Show>
        <div class="sheet-body">{props.children}</div>
        {props.footer}
      </section>
    </div>
  );
}
