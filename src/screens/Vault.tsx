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

  /** Runs a vault call; a locked answer shows the unlock button instead of an error. */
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

  // Prompt straight away the first time the screen finds the vault locked.
  let prompted = false;

  const refresh = async () => {
    const s = await attempt(vaultState);
    if (!s) return;
    setState(s);
    if (s.supported && s.setUp && !s.unlocked && !prompted) {
      prompted = true;
      void unlock();
    }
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

  /** Runs the system prompt; `action` resolves false when it was cancelled. */
  const prompt = async (action: () => Promise<boolean>) => {
    if (busy()) return;
    setBusy(true);
    const ok = await attempt(action);
    setBusy(false);
    if (ok) {
      await refresh();
      nudge();
    }
  };
  const setUp = () => prompt(vaultSetUp);
  const unlock = () => prompt(vaultUnlock);

  const erase = async () => {
    const ok = await attempt(() => vaultErase().then(() => true));
    if (!ok) return;
    showNotice("Vault erased");
    await refresh();
  };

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
        <Match when={state() && !state()?.supported}>
          <p class="vault-note">The photo vault needs Android 11 or newer.</p>
        </Match>
        <Match when={state() && !state()?.deviceSecure}>
          <p class="vault-note">
            Set a screen lock (fingerprint, PIN or pattern) in your phone's settings first. The
            vault opens with it.
          </p>
        </Match>
        <Match when={state() && !state()?.setUp}>
          <p class="vault-note">
            Photos you move here are encrypted and deleted from your gallery. They open only with
            your fingerprint or this phone's screen lock.
          </p>
          <p class="vault-note warn">
            If you ever turn off the phone's screen lock, Android destroys the vault key and these
            photos are gone for good.
          </p>
          <button type="button" class="vault-unlock" disabled={busy()} onClick={() => void setUp()}>
            <Icon name="fingerprint" /> Turn on the vault
          </button>
        </Match>
        <Match when={state()?.setUp && !state()?.unlocked}>
          <button type="button" class="vault-unlock" disabled={busy()} onClick={() => void unlock()}>
            <Icon name="fingerprint" /> Unlock
          </button>
          <ConfirmButton
            class="text-btn vault-erase"
            confirm={<>Tap again to delete every vault photo</>}
            onConfirm={() => void erase()}
          >
            Can't unlock? Erase the vault
          </ConfirmButton>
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
            Only this phone, with your fingerprint or screen lock, can open these photos. They are not in backups. Cloud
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
  // Reading an errored resource throws into the app's error screen; a photo
  // that will not open should only leave a blank tile.
  const ready = () => (url.state === "ready" ? url() : undefined);
  return (
    <Show when={ready()} fallback={<span class={`vault-placeholder ${props.class ?? ""}`} />}>
      {(src) => <img class={props.class} src={src()} alt="" draggable={false} />}
    </Show>
  );
}
