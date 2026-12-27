import { For, Show, createMemo, createResource, createSignal, onCleanup } from "solid-js";
import { listPotlis, searchLinks } from "../lib/api";
import { back, go } from "../lib/nav";
import { revision } from "../lib/store";
import Icon from "../components/Icon";
import LinkRow from "../components/LinkRow";

export default function Search() {
  const [text, setText] = createSignal("");
  const [query, setQuery] = createSignal("");

  // Short debounce so each keystroke does not hit SQLite.
  let timer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(timer));
  const onInput = (value: string) => {
    setText(value);
    clearTimeout(timer);
    timer = setTimeout(() => setQuery(value), 150);
  };

  const [results] = createResource(
    () => ({ q: query(), rev: revision() }),
    (k) => searchLinks(k.q),
  );
  const [potlis] = createResource(revision, listPotlis);
  const names = createMemo(
    () => new Map((potlis.error ? [] : (potlis() ?? [])).map((p) => [p.id, p.name])),
  );
  const list = () => (results.error ? [] : (results() ?? []));

  return (
    <>
      <main class="screen">
        <header class="top-bar">
          <button type="button" class="icon-btn" aria-label="Back" onClick={() => back()}>
            <Icon name="back" />
          </button>
          <input
            ref={(el) => queueMicrotask(() => el.focus())}
            class="search-input"
            type="search"
            aria-label="Search links"
            placeholder="Search titles, links, notes"
            maxlength={200}
            value={text()}
            onInput={(e) => onInput(e.currentTarget.value)}
          />
        </header>
        <hr class="rule" />

        <Show when={results.error}>
          <p class="inline-error" role="alert">{String(results.error)}</p>
        </Show>

        <Show when={query().trim() !== "" && results.state === "ready" && list().length === 0}>
          <p class="empty">No links match.</p>
        </Show>

        <ul class="link-list">
          <For each={list()}>
            {(l) => (
              <LinkRow
                link={l}
                context={names().get(l.potliId)}
                // The gallery is where an item is read: open it there.
                onTap={() => go({ name: "potli", id: l.potliId, itemId: l.id })}
              />
            )}
          </For>
        </ul>
      </main>
    </>
  );
}
