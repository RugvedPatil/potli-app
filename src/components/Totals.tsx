import { Show } from "solid-js";
import { money } from "../lib/format";
import { prefs } from "../lib/prefs";

/** Hidden when turned off in Settings or when nothing has a price. */
export default function Totals(props: { total: number; bought: number }) {
  return (
    <Show when={prefs().showTotals && props.total > 0}>
      <dl class="totals">
        <div>
          <dt>Total</dt>
          <dd>{money(props.total)}</dd>
        </div>
        <div>
          <dt>Bought</dt>
          <dd>{money(props.bought)}</dd>
        </div>
        <div>
          <dt>Left</dt>
          <dd>{money(props.total - props.bought)}</dd>
        </div>
      </dl>
    </Show>
  );
}
