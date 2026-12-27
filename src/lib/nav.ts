// Screen stack tied to browser history, so Android's back gesture (which
// steps the WebView back) closes the top sheet or screen instead of the app.
//
// Rule: every opened layer calls `pushBack` once; UI close buttons call
// `back()`, never the layer's close function directly. That keeps history
// and the stack in step.
import { createSignal } from "solid-js";

export type Screen =
  | { name: "home" }
  | { name: "potli"; id: number }
  | { name: "search" }
  | { name: "settings" }
  | { name: "previews" }
  | { name: "backup" }
  | { name: "vault" }
  /** New link form; `url` and `title` arrive from Share → Potli. */
  | { name: "new-link"; potliId: number; url?: string; title?: string }
  | { name: "rearrange"; potliId: number }
  | { name: "rearrange-potlis" };

const [stack, setStack] = createSignal<Screen[]>([{ name: "home" }]);
const handlers: (() => void)[] = [];
let afterBack: (() => void) | undefined;

history.replaceState({ depth: 0 }, "");

// Each history entry records how many layers were open. One popstate can
// cover several steps (history.go(-2)), so close layers down to that depth.
window.addEventListener("popstate", (e: PopStateEvent) => {
  const state: unknown = e.state;
  const depth =
    typeof state === "object" && state !== null && "depth" in state && typeof state.depth === "number"
      ? state.depth
      : 0;
  while (handlers.length > depth) handlers.pop()?.();
  const next = afterBack;
  afterBack = undefined;
  next?.();
});

/**
 * Close the top layer, then run `next` once history has settled. Swapping one
 * sheet for another this way keeps history and the stack in step.
 */
export function backThen(next: () => void) {
  afterBack = next;
  back();
}

export function pushBack(onBack: () => void) {
  handlers.push(onBack);
  history.pushState({ depth: handlers.length }, "");
}

/** Close the top `steps` layers (sheets or screens). */
export function back(steps = 1) {
  const n = Math.min(steps, handlers.length);
  if (n > 0) history.go(-n);
}

export const screen = () => {
  const s = stack();
  return s[s.length - 1];
};

export function go(next: Screen) {
  setStack((s) => [...s, next]);
  pushBack(() => setStack((s) => (s.length > 1 ? s.slice(0, -1) : s)));
}
