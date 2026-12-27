import { For, Show, createResource, createSignal, onCleanup } from "solid-js";
import { getPotli, lockPotli } from "../lib/api";
import { back } from "../lib/nav";
import { run } from "../lib/store";
import Icon from "../components/Icon";

const MIN = 8;

const RULES = [
  "Hidden from search and home totals",
  "No link previews are fetched",
  "Can't be shared or exported",
  "Read-only: turn the lock off to change it",
];

/** Turns the lock on: a recovery passphrase typed twice, then the fingerprint. */
export default function LockPotli(props: { potliId: number }) {
  const [potli] = createResource(() => props.potliId, getPotli);
  const [first, setFirst] = createSignal("");
  const [second, setSecond] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  let closed = false;
  onCleanup(() => {
    closed = true;
    // Do not leave the passphrase in a signal longer than the screen.
    setFirst("");
    setSecond("");
  });

  const problem = () => {
    if ([...first()].length < MIN) return `At least ${MIN} characters`;
    if (second() !== first()) return "The two don't match yet";
    return null;
  };

  const lock = async (e: SubmitEvent) => {
    e.preventDefault();
    if (busy() || problem()) return;
    setBusy(true);
    const done = await run(() => lockPotli(props.potliId, first()));
    setBusy(false);
    if (done && !closed) back();
  };

  return (
    <>
      <main class="screen with-bar">
        <header class="top-bar">
          <button type="button" class="icon-btn" aria-label="Back" onClick={() => back()}>
            <Icon name="back" />
          </button>
        </header>
        <h1 class="screen-heading">Lock {potli.error ? "" : (potli()?.name ?? "")}</h1>
        <p class="lock-lead">
          Every link, photo and note in this potli gets encrypted. Your fingerprint opens it.
        </p>

        <p class="field-label">While it's locked</p>
        <ul class="lock-rules">
          <For each={RULES}>
            {(rule) => (
              <li>
                <Icon name="check" size={20} /> {rule}
              </li>
            )}
          </For>
        </ul>

        <form id="lock-form" class="fields lock-form" onSubmit={lock}>
          <label class="field">
            <span>Recovery passphrase</span>
            <input
              type="password"
              autocomplete="new-password"
              maxlength={256}
              value={first()}
              onInput={(e) => setFirst(e.currentTarget.value)}
            />
          </label>
          <label class="field">
            <span>Type it again</span>
            <input
              type="password"
              autocomplete="new-password"
              maxlength={256}
              value={second()}
              onInput={(e) => setSecond(e.currentTarget.value)}
            />
          </label>
          <Show when={first() !== "" && problem()}>{(p) => <p class="field-hint">{p()}</p>}</Show>
          <p class="screen-sub">
            Write it down. If you change phones or add a new fingerprint, this passphrase is the only
            way in.
          </p>
        </form>
      </main>
      <nav class="action-bar fixed">
        <button type="button" class="action secondary" onClick={() => back()}>
          Cancel
        </button>
        <button type="submit" form="lock-form" class="action primary" disabled={busy() || problem() !== null}>
          {busy() ? "Locking…" : "Lock potli"}
        </button>
      </nav>
    </>
  );
}
