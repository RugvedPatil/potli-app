import { For, Show, createSignal, onMount } from "solid-js";
import {
  arrangePotli,
  createGroup,
  getPotli,
  listGroups,
  listLinks,
  listPotlis,
  reorderPotlis,
  INBOX_ID,
} from "../lib/api";
import { dragRows, moved } from "../lib/drag";
import { itemLabel } from "../lib/format";
import { back } from "../lib/nav";
import { run } from "../lib/store";
import type { Kind, Section } from "../lib/types";
import Icon from "../components/Icon";
import Sheet from "../components/Sheet";

/** `type` is the item's kind (link, photo, note); groups have none. */
type Item = { kind: "group" | "link"; id: number; label: string; type?: Kind };

const typeIcon = { link: "link", photo: "image", note: "note" } as const;

/** Links and groups of one potli. Dragging a group header carries its links. */
export function RearrangePotli(props: { potliId: number }) {
  const [name, setName] = createSignal("");
  const [items, setItems] = createSignal<Item[]>([]);
  const [dragging, setDragging] = createSignal<Item | null>(null);
  const [naming, setNaming] = createSignal(false);
  const [saving, setSaving] = createSignal(false);
  let list: HTMLOListElement | undefined;

  onMount(async () => {
    const loaded = await run(async () => {
      const [p, links, groups] = await Promise.all([
        getPotli(props.potliId),
        listLinks(props.potliId),
        listGroups(props.potliId),
      ]);
      return { p, links, groups };
    });
    if (!loaded) return;
    setName(loaded.p.name);

    const flat: Item[] = loaded.links
      .filter((l) => l.groupId === null)
      .map((l) => ({ kind: "link", id: l.id, label: itemLabel(l), type: l.kind }));
    for (const g of loaded.groups) {
      flat.push({ kind: "group", id: g.id, label: g.name });
      for (const l of loaded.links.filter((x) => x.groupId === g.id)) {
        flat.push({ kind: "link", id: l.id, label: itemLabel(l), type: l.kind });
      }
    }
    setItems(flat);
  });

  const headerAfter = (list: Item[], i: number) => {
    const j = list.findIndex((x, k) => k > i && x.kind === "group");
    return j < 0 ? list.length : j;
  };

  const over = (target: number) => {
    const d = dragging();
    const list = items();
    if (!d) return;
    const from = list.indexOf(d);
    if (from < 0 || target === from) return;
    if (d.kind === "link") {
      setItems(moved(list, from, target));
      return;
    }
    // A group moves as a block, and only to a group boundary, so it never
    // splits another group or lands among the ungrouped links at the top.
    const end = headerAfter(list, from);
    if (target >= from && target < end) return;
    const block = list.slice(from, end);
    const rest = [...list.slice(0, from), ...list.slice(end)];
    let at: number;
    if (target >= end) {
      at = headerAfter(list, target) - block.length;
    } else {
      const firstHeader = rest.findIndex((x) => x.kind === "group");
      let h = -1;
      for (let k = Math.min(target, rest.length - 1); k >= 0; k--) {
        if (rest[k]?.kind === "group") {
          h = k;
          break;
        }
      }
      at = h < 0 ? (firstHeader < 0 ? rest.length : firstHeader) : h;
    }
    setItems([...rest.slice(0, at), ...block, ...rest.slice(at)]);
  };

  const start = (e: PointerEvent, item: Item) => {
    if (!list) return;
    setDragging(item);
    dragRows(e, { container: list, onOver: over, onEnd: () => setDragging(null) });
  };

  const done = async () => {
    if (saving()) return;
    setSaving(true);
    const sections: Section[] = [{ groupId: null, linkIds: [] }];
    for (const it of items()) {
      if (it.kind === "group") sections.push({ groupId: it.id, linkIds: [] });
      else sections[sections.length - 1]?.linkIds.push(it.id);
    }
    const ok = await run(async () => {
      await arrangePotli(props.potliId, sections);
      return true;
    });
    setSaving(false);
    if (ok) back();
  };

  const addGroup = async (groupName: string) => {
    const g = await run(() => createGroup(props.potliId, groupName, []));
    if (g) setItems([...items(), { kind: "group", id: g.id, label: g.name }]);
    return g !== undefined;
  };

  return (
    <>
      <main class="screen with-bar">
        <header class="top-bar">
          <button type="button" class="icon-btn" aria-label="Back" onClick={() => back()}>
            <Icon name="back" />
          </button>
        </header>
        <h1 class="screen-heading">Rearrange {name()}</h1>
        <p class="screen-sub">Drag a handle to move an item or a group.</p>
        <Rows items={items()} dragging={dragging()} onStart={start} ref={(el) => (list = el)} />
        <Show when={items().length === 0}>
          <p class="empty">Nothing to rearrange yet.</p>
        </Show>
      </main>
      <nav class="action-bar fixed">
        <button type="button" class="action secondary" onClick={() => setNaming(true)}>
          <Icon name="plus" /> New group
        </button>
        <button type="button" class="action primary" disabled={saving()} onClick={() => void done()}>
          Done
        </button>
      </nav>
      <Show when={naming()}>
        <NameSheet title="New group" onSave={addGroup} onClose={() => setNaming(false)} />
      </Show>
    </>
  );
}

/** Home order. Inbox stays first and is not draggable. */
export function RearrangePotlis() {
  const [items, setItems] = createSignal<Item[]>([]);
  const [dragging, setDragging] = createSignal<Item | null>(null);
  const [saving, setSaving] = createSignal(false);
  let list: HTMLOListElement | undefined;

  onMount(async () => {
    const all = await run(listPotlis);
    if (all) {
      setItems(
        all.filter((p) => p.id !== INBOX_ID).map((p) => ({ kind: "link", id: p.id, label: p.name })),
      );
    }
  });

  const over = (target: number) => {
    const d = dragging();
    const from = d ? items().indexOf(d) : -1;
    if (from >= 0 && target !== from) setItems(moved(items(), from, target));
  };

  const start = (e: PointerEvent, item: Item) => {
    if (!list) return;
    setDragging(item);
    dragRows(e, { container: list, onOver: over, onEnd: () => setDragging(null) });
  };

  const done = async () => {
    if (saving()) return;
    setSaving(true);
    const ok = await run(async () => {
      await reorderPotlis(items().map((i) => i.id));
      return true;
    });
    setSaving(false);
    if (ok) back();
  };

  return (
    <>
      <main class="screen with-bar">
        <header class="top-bar">
          <button type="button" class="icon-btn" aria-label="Back" onClick={() => back()}>
            <Icon name="back" />
          </button>
        </header>
        <h1 class="screen-heading">Rearrange potlis</h1>
        <p class="screen-sub">Drag a handle to move a potli. Inbox stays at the top.</p>
        <Rows items={items()} dragging={dragging()} onStart={start} ref={(el) => (list = el)} />
        <Show when={items().length === 0}>
          <p class="empty">Make a potli first.</p>
        </Show>
      </main>
      <nav class="action-bar fixed">
        <button type="button" class="action secondary" onClick={() => back()}>
          Cancel
        </button>
        <button type="button" class="action primary" disabled={saving()} onClick={() => void done()}>
          Done
        </button>
      </nav>
    </>
  );
}

function Rows(props: {
  items: Item[];
  dragging: Item | null;
  onStart: (e: PointerEvent, item: Item) => void;
  ref: (el: HTMLOListElement) => void;
}) {
  return (
    <ol class="arrange-list" ref={(el) => props.ref(el)}>
      <For each={props.items}>
        {(item) => (
          <li
            data-row
            class="arrange-row"
            classList={{ group: item.kind === "group", lifted: props.dragging === item }}
          >
            <Show when={item.type}>
              {(t) => (
                <span class="arrange-type" aria-label={t()}>
                  <Icon name={typeIcon[t()]} size={20} />
                </span>
              )}
            </Show>
            <span class="arrange-label">{item.label}</span>
            <button
              type="button"
              class="drag-handle"
              aria-label={`Move ${item.label}`}
              onPointerDown={(e) => props.onStart(e, item)}
            >
              <Icon name="grip" />
            </button>
          </li>
        )}
      </For>
    </ol>
  );
}

/** One-field sheet for naming a new group. */
export function NameSheet(props: {
  title: string;
  initial?: string;
  action?: string;
  onSave: (name: string) => Promise<boolean>;
  onClose: () => void;
}) {
  const [name, setName] = createSignal(props.initial ?? "");
  const submit = async (e: SubmitEvent) => {
    e.preventDefault();
    if (name().trim() === "") return;
    if (await props.onSave(name())) back();
  };
  return (
    <Sheet label={props.title} onClose={() => props.onClose()}>
      <h2 class="sheet-title">{props.title}</h2>
      <form class="fields" onSubmit={submit}>
        <label class="field">
          <span>Name</span>
          <input
            ref={(el) => queueMicrotask(() => el.focus())}
            maxlength={100}
            value={name()}
            onInput={(e) => setName(e.currentTarget.value)}
          />
        </label>
        <button type="submit" class="block-btn" disabled={name().trim() === ""}>
          {props.action ?? "Add group"}
        </button>
      </form>
    </Sheet>
  );
}
