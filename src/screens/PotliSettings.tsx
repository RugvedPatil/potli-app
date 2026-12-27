import { Show, createResource, createSignal } from "solid-js";
import {
  INBOX_ID,
  deletePotli,
  getPotli,
  listGroups,
  removePotliLock,
  renamePotli,
  setPotliShowTotals,
} from "../lib/api";
import { back, go } from "../lib/nav";
import { revision, run } from "../lib/store";
import Icon from "../components/Icon";
import Sheet from "../components/Sheet";
import Toggle from "../components/Toggle";

/** Name, groups, totals and delete for one potli. */
export default function PotliSettings(props: { potliId: number }) {
  const key = () => ({ id: props.potliId, rev: revision() });
  const [potli] = createResource(key, (k) => getPotli(k.id));
  const [groups] = createResource(key, (k) => listGroups(k.id));
  const [confirming, setConfirming] = createSignal(false);
  const [unlocking, setUnlocking] = createSignal(false);
  const p = () => (potli.error ? undefined : potli());
  const groupNames = () => (groups.error ? [] : (groups() ?? [])).map((g) => g.name);

  // Saved when the field is left; a blank name puts the old one back.
  const rename = async (input: HTMLInputElement) => {
    const current = p();
    const name = input.value.trim();
    if (!current || name === current.name) return;
    if (name === "" || (await run(() => renamePotli(props.potliId, name))) === undefined) {
      input.value = current.name;
    }
  };

  const items = (n: number) => (n === 1 ? "1 item" : `${n} items`);

  return (
    <>
      <main class="screen">
        <header class="top-bar">
          <button type="button" class="icon-btn" aria-label="Back" onClick={() => back()}>
            <Icon name="back" />
          </button>
        </header>
        <h1 class="screen-heading">Potli settings</h1>

        <Show when={p()}>
          {(current) => (
            <>
              <label class="field">
                <span>Name</span>
                <input
                  maxlength={100}
                  value={current().name}
                  onChange={(e) => void rename(e.currentTarget)}
                  onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
                />
              </label>

              <ul class="settings">
                <Show when={props.potliId !== INBOX_ID}>
                  <li>
                    <button
                      type="button"
                      class="setting"
                      onClick={() =>
                        current().locked
                          ? setUnlocking(true)
                          : go({ name: "lock-potli", potliId: props.potliId })
                      }
                    >
                      <span>
                        <span class="setting-title">Lock this potli</span>
                        <span class="setting-sub">Encrypted, opens with your fingerprint</span>
                      </span>
                      <span class="setting-value">
                        {current().locked ? "On" : "Off"} <Icon name="chevron" />
                      </span>
                    </button>
                  </li>
                </Show>
                {/* A locked potli is read-only: groups and totals wait for the lock to go. */}
                <Show when={!current().locked}>
                <li>
                  <button
                    type="button"
                    class="setting"
                    onClick={() => go({ name: "groups", potliId: props.potliId })}
                  >
                    <span>
                      <span class="setting-title">Groups</span>
                      <span class="setting-sub">{groupNames().join(", ") || "None yet"}</span>
                    </span>
                    <span class="setting-value">
                      {groupNames().length} <Icon name="chevron" />
                    </span>
                  </button>
                </li>
                <li class="setting">
                  <div>
                    <span class="setting-title">Show totals</span>
                    <span class="setting-sub">Spending at the top of this potli</span>
                  </div>
                  <Toggle
                    label="Show totals"
                    checked={current().showTotals}
                    onChange={(v) => void run(() => setPotliShowTotals(props.potliId, v))}
                  />
                </li>
                </Show>
                <Show when={props.potliId !== INBOX_ID}>
                  <li>
                    <button type="button" class="setting danger-row" onClick={() => setConfirming(true)}>
                      <span>
                        <span class="setting-title">Delete potli</span>
                        <span class="setting-sub">Deletes all {items(current().linkCount)}</span>
                      </span>
                    </button>
                  </li>
                </Show>
              </ul>
            </>
          )}
        </Show>
      </main>

      <Show when={unlocking() && p()}>
        {(current) => (
          <UnlockSheet id={current().id} name={current().name} onClose={() => setUnlocking(false)} />
        )}
      </Show>

      <Show when={confirming() && p()}>
        {(current) => (
          <DeleteSheet
            id={current().id}
            name={current().name}
            count={current().linkCount}
            onClose={() => setConfirming(false)}
          />
        )}
      </Show>
    </>
  );
}

/** Turning the lock off decrypts everything back in place. */
function UnlockSheet(props: { id: number; name: string; onClose: () => void }) {
  const [busy, setBusy] = createSignal(false);
  const turnOff = async () => {
    if (busy()) return;
    setBusy(true);
    const ok = await run(() => removePotliLock(props.id));
    setBusy(false);
    if (ok) back();
  };
  return (
    <Sheet
      label="Turn the lock off?"
      onClose={() => props.onClose()}
      footer={
        <div class="action-bar">
          <button type="button" class="action secondary" onClick={() => back()}>
            Keep locked
          </button>
          <button type="button" class="action primary" disabled={busy()} onClick={() => void turnOff()}>
            {busy() ? "Decrypting…" : "Turn lock off"}
          </button>
        </div>
      }
    >
      <h2 class="sheet-title">Turn the lock off?</h2>
      <p class="sheet-text">
        Everything in {props.name} is decrypted and kept on this phone as usual. Its passphrase and
        fingerprint key are deleted. You can lock it again any time.
      </p>
    </Sheet>
  );
}

function DeleteSheet(props: { id: number; name: string; count: number; onClose: () => void }) {
  const [busy, setBusy] = createSignal(false);
  const remove = async () => {
    if (busy()) return;
    setBusy(true);
    const ok = await run(async () => {
      await deletePotli(props.id);
      return true;
    });
    setBusy(false);
    // This sheet, Potli settings and the potli's gallery all close: back home.
    if (ok) back(3);
  };
  const what = () => (props.count === 0 ? "Nothing is in it yet." : props.count === 1
    ? "Its 1 item gets deleted from this phone. You can only get it back from a backup file."
    : `All ${props.count} items get deleted from this phone. You can only get them back from a backup file.`);

  return (
    <Sheet
      label={`Delete ${props.name}?`}
      onClose={() => props.onClose()}
      footer={
        <div class="action-bar">
          <button type="button" class="action secondary" onClick={() => back()}>
            Keep potli
          </button>
          <button type="button" class="action danger" disabled={busy()} onClick={() => void remove()}>
            Delete potli
          </button>
        </div>
      }
    >
      <h2 class="sheet-title">Delete {props.name}?</h2>
      <p class="sheet-text">{what()}</p>
    </Sheet>
  );
}
