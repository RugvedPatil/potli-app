import { Show, createSignal } from "solid-js";
import { unlockPotli, unlockPotliPassphrase } from "../lib/api";
import { run } from "../lib/store";
import Icon from "./Icon";

/** What a locked potli shows until it is opened. */
export default function LockedPotli(props: {
  potliId: number;
  name: string;
  fingerprint: boolean;
  onOpen: () => void;
}) {
  const [asking, setAsking] = createSignal(!props.fingerprint);
  const [passphrase, setPassphrase] = createSignal("");
  const [busy, setBusy] = createSignal(false);

  const fingerprint = async () => {
    if (busy()) return;
    setBusy(true);
    const result = await run(() => unlockPotli(props.potliId));
    setBusy(false);
    if (result === "open") props.onOpen();
    else if (result === "passphrase") setAsking(true);
  };

  const withPassphrase = async (e: SubmitEvent) => {
    e.preventDefault();
    if (busy() || passphrase() === "") return;
    setBusy(true);
    const ok = await run(async () => {
      await unlockPotliPassphrase(props.potliId, passphrase());
      return true;
    });
    setBusy(false);
    setPassphrase("");
    if (ok) props.onOpen();
  };

  return (
    <section class="locked">
      <span class="locked-badge" aria-hidden="true">
        <Icon name="lock" size={32} />
      </span>
      <h2 class="locked-name">{props.name}</h2>
      <p class="locked-sub">This potli is locked</p>

      <Show when={props.fingerprint}>
        <button type="button" class="block-btn primary" disabled={busy()} onClick={() => void fingerprint()}>
          <Icon name="fingerprint" size={20} /> Unlock with fingerprint
        </button>
      </Show>
      <Show
        when={asking()}
        fallback={
          <button type="button" class="block-btn" onClick={() => setAsking(true)}>
            Use passphrase
          </button>
        }
      >
        <form class="fields locked-form" onSubmit={withPassphrase}>
          <label class="field">
            <span>Recovery passphrase</span>
            <input
              type="password"
              autocomplete="current-password"
              maxlength={256}
              value={passphrase()}
              onInput={(e) => setPassphrase(e.currentTarget.value)}
              ref={(el) => queueMicrotask(() => el.focus())}
            />
          </label>
          <button type="submit" class="block-btn" disabled={busy() || passphrase() === ""}>
            {busy() ? "Opening…" : "Unlock"}
          </button>
        </form>
      </Show>
      <Show when={!props.fingerprint}>
        <p class="screen-sub">
          The fingerprint can't open it on this phone right now. After the passphrase, Potli asks for
          your fingerprint again.
        </p>
      </Show>
    </section>
  );
}
