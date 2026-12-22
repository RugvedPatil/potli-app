import { createSignal, onCleanup, type JSX } from "solid-js";

/** How long a delete waits before it commits. Tapping again in that window cancels. */
export const DELETE_DELAY_MS = 1000;

// One tap deletes, after a short grace window that doubles as undo. Leaving
// the screen during the window cancels, so a delete never fires on a view
// that is no longer there.
export default function DeleteButton(props: {
  class?: string;
  children: JSX.Element;
  onDelete: () => void;
}) {
  const [pending, setPending] = createSignal(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(timer));

  const tap = () => {
    clearTimeout(timer);
    if (pending()) {
      setPending(false);
      return;
    }
    setPending(true);
    timer = setTimeout(() => {
      setPending(false);
      props.onDelete();
    }, DELETE_DELAY_MS);
  };

  return (
    <button
      type="button"
      class={props.class}
      classList={{ pending: pending() }}
      aria-live="polite"
      onClick={tap}
    >
      {pending() ? "Deleting… tap to undo" : props.children}
    </button>
  );
}
