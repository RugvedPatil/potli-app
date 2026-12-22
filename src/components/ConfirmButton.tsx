import { createSignal, onCleanup, type JSX } from "solid-js";

// Two-tap confirm instead of window.confirm, which Android WebViews may
// not show. Resets after a few seconds so a stray tap cannot stay armed.
export default function ConfirmButton(props: {
  class?: string;
  children: JSX.Element;
  confirm: JSX.Element;
  onConfirm: () => void;
}) {
  const [armed, setArmed] = createSignal(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(timer));

  const tap = () => {
    clearTimeout(timer);
    if (armed()) {
      setArmed(false);
      props.onConfirm();
      return;
    }
    setArmed(true);
    timer = setTimeout(() => setArmed(false), 3000);
  };

  return (
    <button type="button" class={props.class} classList={{ armed: armed() }} onClick={tap}>
      {armed() ? props.confirm : props.children}
    </button>
  );
}
