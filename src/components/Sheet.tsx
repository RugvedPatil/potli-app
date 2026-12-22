import { onMount, type JSX } from "solid-js";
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
}) {
  onMount(() => pushBack(() => props.onClose()));

  return (
    <div class="sheet-layer">
      <div class="backdrop" onClick={() => back()} />
      <section class="sheet" role="dialog" aria-modal="true" aria-label={props.label}>
        <div class="handle" aria-hidden="true" />
        <div class="sheet-body">{props.children}</div>
        {props.footer}
      </section>
    </div>
  );
}
