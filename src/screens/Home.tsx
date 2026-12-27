import { For, Show, createMemo, createResource, createSignal } from "solid-js";
import { INBOX_ID, createPotli, listPotlis } from "../lib/api";
import { go } from "../lib/nav";
import { revision, run } from "../lib/store";
import AddSheet from "../components/AddSheet";
import Icon from "../components/Icon";
import Logo from "../components/Logo";
import Totals from "../components/Totals";

export default function Home() {
  const [potlis] = createResource(revision, listPotlis);
  const [adding, setAdding] = createSignal(false);
  const [addingItem, setAddingItem] = createSignal(false);
  const [name, setName] = createSignal("");

  // Guarded read: an errored resource throws when called.
  const list = () => (potlis.error ? [] : (potlis() ?? []));
  const sums = createMemo(() =>
    list().reduce((a, p) => ({ total: a.total + p.total, bought: a.bought + p.bought }), {
      total: 0,
      bought: 0,
    }),
  );

  const create = async (e: SubmitEvent) => {
    e.preventDefault();
    if (name().trim() === "") return;
    const made = await run(() => createPotli({ name: name(), emoji: null, color: null }));
    if (made) {
      setName("");
      setAdding(false);
    }
  };

  return (
    <>
      <main class="screen with-bar">
        <header class="top-bar">
          <span class="wordmark">
            <Logo /> Potli
          </span>
          <button type="button" class="icon-btn" aria-label="Settings" onClick={() => go({ name: "settings" })}>
            <Icon name="sliders" />
          </button>
        </header>
        <hr class="rule" />

        <Totals total={sums().total} bought={sums().bought} />

        <Show when={potlis.error}>
          <p class="inline-error" role="alert">Could not load potlis: {String(potlis.error)}</p>
        </Show>

        <ul class="potli-list">
          <For each={list()}>
            {(p) => (
              <li>
                <button
                  type="button"
                  class="potli-row"
                  classList={{ inbox: p.id === INBOX_ID }}
                  onClick={() => go({ name: "potli", id: p.id })}
                >
                  <span class="potli-name">{p.name}</span>
                  <Show
                    when={p.locked}
                    fallback={<span class="potli-count">{p.linkCount}</span>}
                  >
                    <span class="potli-count" aria-label="Locked">
                      <Icon name="lock" size={20} />
                    </span>
                  </Show>
                </button>
              </li>
            )}
          </For>
        </ul>

        <Show
          when={adding()}
          fallback={
            <div class="list-foot">
              <button type="button" class="new-potli" onClick={() => setAdding(true)}>
                New potli
              </button>
              <Show when={list().length > 2}>
                <button
                  type="button"
                  class="new-potli"
                  onClick={() => go({ name: "rearrange-potlis" })}
                >
                  Rearrange
                </button>
              </Show>
            </div>
          }
        >
          <form class="new-potli-form" onSubmit={create}>
            <input
              ref={(el) => queueMicrotask(() => el.focus())}
              aria-label="New potli name"
              placeholder="Name"
              maxlength={100}
              value={name()}
              onInput={(e) => setName(e.currentTarget.value)}
              onBlur={() => name().trim() === "" && setAdding(false)}
            />
            <button type="submit" class="text-btn" disabled={name().trim() === ""}>
              Add
            </button>
          </form>
        </Show>
      </main>

      <nav class="action-bar fixed">
        <button type="button" class="action secondary" onClick={() => go({ name: "search" })}>
          <Icon name="search" /> Search
        </button>
        <button type="button" class="action primary" onClick={() => setAddingItem(true)}>
          <Icon name="plus" /> Add
        </button>
      </nav>

      <Show when={addingItem()}>
        <AddSheet potliId={INBOX_ID} groupId={null} onClose={() => setAddingItem(false)} />
      </Show>
    </>
  );
}
