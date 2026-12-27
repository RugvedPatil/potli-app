import { For, Match, Show, Switch, createResource, createSignal, onCleanup, onMount } from "solid-js";
import {
  errorMessage,
  vaultDelete,
  vaultErase,
  vaultExport,
  vaultImport,
  vaultList,
  vaultLock,
  vaultPhoto,
  vaultSecure,
  vaultSetUp,
  vaultState,
  vaultUnlock,
} from "../lib/api";
import { back, pushBack } from "../lib/nav";
import { showError, showNotice } from "../lib/store";
import type { VaultImport, VaultItem, VaultState } from "../lib/types";
import ConfirmButton from "../components/ConfirmButton";
import Icon from "../components/Icon";

const LOCKED = "The vault is locked";
// Kotlin enforces the same idle limit; this one just moves the screen along.
const IDLE_MS = 2 * 60 * 1000;

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

export default function Vault() {
  const [state, setState] = createSignal<VaultState | null>(null);
  const [items, setItems] = createSignal<VaultItem[]>([]);
  const [busy, setBusy] = createSignal(false);
  const [viewing, setViewing] = createSignal<VaultItem | null>(null);

  // Object URLs for decrypted pictures: memory only, revoked on lock and exit.
  const urls = new Map<string, Promise<string>>();
  const photoUrl = (id: string, kind: "thumb" | "view") => {
    const key = `${kind}:${id}`;
    const hit = urls.get(key);
    if (hit) return hit;
    const url = vaultPhoto(id, kind).then((buf) => URL.createObjectURL(new Blob([buf])));
    url.catch(() => urls.delete(key));
    urls.set(key, url);
    return url;
  };
  const forget = () => {
    for (const url of urls.values()) url.then(URL.revokeObjectURL, () => undefined);
    urls.clear();
  };

  const locked = () => {
    forget();
    setItems([]);
    if (viewing()) back();
    setState((s) => (s ? { ...s, unlocked: false } : s));
  };

  /** Runs a vault call; a locked answer shows the PIN pad instead of an error. */
  async function attempt<T>(action: () => Promise<T>): Promise<T | undefined> {
    try {
      return await action();
    } catch (e) {
      const message = errorMessage(e);
      if (message === LOCKED) locked();
      else showError(message);
      return undefined;
    }
  }

  const refresh = async () => {
    const s = await attempt(vaultState);
    if (!s) return;
    setState(s);
    if (s.unlocked) {
      const list = await attempt(vaultList);
      if (list) setItems(list);
    } else {
      locked();
    }
  };

  const lockNow = async () => {
    await attempt(vaultLock);
    locked();
  };

  let idle: ReturnType<typeof setTimeout> | undefined;
  const nudge = () => {
    clearTimeout(idle);
    if (state()?.unlocked) idle = setTimeout(() => void lockNow(), IDLE_MS);
  };
  // Kotlin locks when the app is left; catch up when it comes back.
  const onVisible = () => {
    if (document.visibilityState === "visible") void refresh();
  };

  onMount(() => {
    void attempt(() => vaultSecure(true));
    void refresh();
    document.addEventListener("visibilitychange", onVisible);
    document.addEventListener("pointerdown", nudge);
  });
  onCleanup(() => {
    clearTimeout(idle);
    document.removeEventListener("visibilitychange", onVisible);
    document.removeEventListener("pointerdown", nudge);
    forget();
    void vaultLock().catch(() => undefined);
    void vaultSecure(false).catch(() => undefined);
  });

  const moveIn = async () => {
    if (busy()) return;
    setBusy(true);
    const r = await attempt(vaultImport);
    setBusy(false);
    if (!r) return;
    await refresh();
    nudge();
    const text = importText(r);
    if (text) showNotice(text);
  };

  const open = (item: VaultItem) => {
    setViewing(item);
    pushBack(() => setViewing(null));
  };

  const save = async (item: VaultItem) => {
    setBusy(true);
    const ok = await attempt(() => vaultExport(item.id).then(() => true));
    setBusy(false);
    if (ok) showNotice("Saved to Pictures/Potli");
  };

  const remove = async (item: VaultItem) => {
    const ok = await attempt(() => vaultDelete([item.id]).then(() => true));
    if (!ok) return;
    back();
    await refresh();
  };

  return (
    <main class="screen vault">
      <header class="top-bar">
        <button type="button" class="icon-btn" aria-label="Back" onClick={() => back()}>
          <Icon name="back" />
        </button>
        <Show when={state()?.unlocked}>
          <button type="button" class="icon-btn" aria-label="Lock" onClick={() => void lockNow()}>
            <Icon name="lock" />
          </button>
        </Show>
      </header>

      <h1 class="display">Photo vault</h1>
      <hr class="rule" />

      <Switch>
        <Match when={state() && !state()?.setUp}>
          <SetPin onDone={() => void refresh()} />
        </Match>
        <Match when={state()?.setUp && !state()?.unlocked}>
          <Unlock
            initialWait={state()?.waitSeconds ?? 0}
            onUnlocked={() => {
              void refresh().then(nudge);
            }}
            onErased={() => void refresh()}
          />
        </Match>
        <Match when={state()?.unlocked}>
          <Show
            when={items().length > 0}
            fallback={
              <p class="empty">
                No photos yet. Moved photos are encrypted here and deleted from your gallery.
              </p>
            }
          >
            <ul class="vault-grid">
              <For each={items()}>
                {(item) => (
                  <li>
                    <button type="button" class="vault-tile" onClick={() => open(item)}>
                      <VaultThumb load={() => photoUrl(item.id, "thumb")} />
                    </button>
                  </li>
                )}
              </For>
            </ul>
          </Show>
          <p class="footnote">
            Only this phone, with your PIN, can open these photos. They are not in backups. Cloud
            copies (Google Photos) and the gallery's recycle bin are not touched by Potli.
          </p>
          <div class="action-bar fixed">
            <button
              type="button"
              class="action primary"
              disabled={busy()}
              onClick={() => void moveIn()}
            >
              <Icon name="plus" /> {busy() ? "Encrypting…" : "Move photos in"}
            </button>
          </div>
        </Match>
      </Switch>

      <Show when={viewing()} keyed>
        {(item) => (
          <div class="vault-viewer" role="dialog" aria-label="Photo">
            <div class="vault-viewer-top">
              <button type="button" class="icon-btn" aria-label="Close" onClick={() => back()}>
                <Icon name="close" />
              </button>
            </div>
            <VaultThumb load={() => photoUrl(item.id, "view")} class="vault-photo" />
            <div class="chip-row vault-viewer-actions">
              <button type="button" class="chip" disabled={busy()} onClick={() => void save(item)}>
                <Icon name="download" /> Save to gallery
              </button>
              <ConfirmButton
                class="chip danger"
                confirm={<>Tap again to delete</>}
                onConfirm={() => void remove(item)}
              >
                <Icon name="trash" /> Delete
              </ConfirmButton>
            </div>
          </div>
        )}
      </Show>
    </main>
  );
}

function importText(r: VaultImport): string {
  if (r.added === 0) return r.failed > 0 ? "Those files could not be moved in" : "";
  const parts = [`Moved ${plural(r.added, "photo", "photos")} in`];
  if (r.kept > 0) parts.push(`${plural(r.kept, "original is", "originals are")} still on the phone`);
  if (r.failed > 0) parts.push(`${r.failed} could not be read`);
  return parts.join(". ");
}

function VaultThumb(props: { load: () => Promise<string>; class?: string }) {
  const [url] = createResource(props.load);
  return (
    <Show when={url()} fallback={<span class={`vault-placeholder ${props.class ?? ""}`} />}>
      {(src) => <img class={props.class} src={src()} alt="" draggable={false} />}
    </Show>
  );
}

function SetPin(props: { onDone: () => void }) {
  const [first, setFirst] = createSignal<string | null>(null);
  const [error, setError] = createSignal("");
  const [busy, setBusy] = createSignal(false);

  const submit = async (pin: string) => {
    const chosen = first();
    if (chosen === null) {
      setFirst(pin);
      setError("");
      return;
    }
    if (chosen !== pin) {
      setFirst(null);
      setError("The PINs did not match. Start again.");
      return;
    }
    setBusy(true);
    try {
      await vaultSetUp(pin);
      props.onDone();
    } catch (e) {
      setFirst(null);
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <p class="vault-note">
        Photos you move here are encrypted and deleted from your gallery. If you forget the PIN,
        nobody can open them again, not even you.
      </p>
      <PinPad
        title={first() === null ? "Choose a 4 to 8 digit PIN" : "Enter it again"}
        error={error()}
        disabled={busy()}
        onSubmit={(pin) => void submit(pin)}
      />
    </>
  );
}

function Unlock(props: { initialWait: number; onUnlocked: () => void; onErased: () => void }) {
  const [wait, setWait] = createSignal(props.initialWait);
  const [error, setError] = createSignal("");
  const [busy, setBusy] = createSignal(false);

  const tick = setInterval(() => setWait((w) => Math.max(0, w - 1)), 1000);
  onCleanup(() => clearInterval(tick));

  const submit = async (pin: string) => {
    setBusy(true);
    try {
      const r = await vaultUnlock(pin);
      if (r.ok) {
        props.onUnlocked();
        return;
      }
      setWait(r.waitSeconds);
      setError(
        r.waitSeconds > 0
          ? "Too many wrong PINs."
          : r.triesLeft > 0
            ? `Wrong PIN. ${plural(r.triesLeft, "try", "tries")} before a wait.`
            : "Wrong PIN.",
      );
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const erase = async () => {
    try {
      await vaultErase();
      showNotice("Vault erased");
      props.onErased();
    } catch (e) {
      showError(errorMessage(e));
    }
  };

  return (
    <>
      <PinPad
        title={wait() > 0 ? `Try again in ${wait()} s` : "Enter your PIN"}
        error={error()}
        disabled={busy() || wait() > 0}
        onSubmit={(pin) => void submit(pin)}
      />
      <ConfirmButton
        class="text-btn vault-erase"
        confirm={<>Tap again to delete every vault photo</>}
        onConfirm={() => void erase()}
      >
        Forgot the PIN? Erase the vault
      </ConfirmButton>
    </>
  );
}

// Own keypad rather than a text field: no keyboard app, autofill or
// suggestion strip ever sees the PIN.
function PinPad(props: {
  title: string;
  error: string;
  disabled: boolean;
  onSubmit: (pin: string) => void;
}) {
  const [pin, setPin] = createSignal("");
  const press = (d: string) => {
    if (!props.disabled && pin().length < 8) setPin((p) => p + d);
  };
  const submit = () => {
    if (props.disabled || pin().length < 4) return;
    const value = pin();
    setPin("");
    props.onSubmit(value);
  };
  return (
    <section class="pin">
      <h2 class="pin-title">{props.title}</h2>
      <div class="pin-dots" aria-label={`${pin().length} digits entered`}>
        <For each={Array.from({ length: Math.max(4, pin().length) })}>
          {(_, i) => <span class="pin-dot" classList={{ filled: i() < pin().length }} />}
        </For>
      </div>
      <p class="pin-error" role="alert">
        {props.error}
      </p>
      <div class="pin-keys">
        <For each={["1", "2", "3", "4", "5", "6", "7", "8", "9"]}>
          {(d) => (
            <button type="button" class="pin-key" disabled={props.disabled} onClick={() => press(d)}>
              {d}
            </button>
          )}
        </For>
        <button
          type="button"
          class="pin-key"
          aria-label="Delete digit"
          disabled={props.disabled || pin().length === 0}
          onClick={() => setPin((p) => p.slice(0, -1))}
        >
          <Icon name="backspace" />
        </button>
        <button type="button" class="pin-key" disabled={props.disabled} onClick={() => press("0")}>
          0
        </button>
        <button
          type="button"
          class="pin-key primary"
          aria-label="Done"
          disabled={props.disabled || pin().length < 4}
          onClick={submit}
        >
          <Icon name="check" />
        </button>
      </div>
    </section>
  );
}
