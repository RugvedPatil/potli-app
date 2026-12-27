// Drag by handle with pointer events: no library, works with touch and mouse.
// The caller owns the list; this only reports which row the finger is over.

const EDGE = 80;
const SCROLL_STEP = 14;

export function dragRows(
  e: PointerEvent,
  opts: {
    /** Rows in display order, each marked with `data-row`. */
    container: HTMLElement;
    onOver: (index: number) => void;
    onEnd: () => void;
  },
) {
  const handle = e.currentTarget;
  if (!(handle instanceof HTMLElement)) return;
  e.preventDefault();
  handle.setPointerCapture(e.pointerId);

  const move = (ev: PointerEvent) => {
    const rows = [...opts.container.querySelectorAll<HTMLElement>("[data-row]")];
    if (rows.length === 0) return;
    const y = ev.clientY;
    let index = rows.findIndex((r) => {
      const b = r.getBoundingClientRect();
      return y >= b.top && y < b.bottom;
    });
    if (index < 0) {
      const first = rows[0];
      index = first && y < first.getBoundingClientRect().top ? 0 : rows.length - 1;
    }
    opts.onOver(index);
    // Lists longer than the screen scroll while the finger rests near an edge.
    if (y < EDGE) window.scrollBy(0, -SCROLL_STEP);
    else if (y > window.innerHeight - EDGE) window.scrollBy(0, SCROLL_STEP);
  };
  const end = () => {
    handle.removeEventListener("pointermove", move);
    handle.removeEventListener("pointerup", end);
    handle.removeEventListener("pointercancel", end);
    opts.onEnd();
  };
  handle.addEventListener("pointermove", move);
  handle.addEventListener("pointerup", end);
  handle.addEventListener("pointercancel", end);
}

/** Copy of `list` with the item at `from` moved to `to`. */
export function moved<T>(list: T[], from: number, to: number): T[] {
  const next = [...list];
  const [item] = next.splice(from, 1);
  if (item !== undefined) next.splice(to, 0, item);
  return next;
}
