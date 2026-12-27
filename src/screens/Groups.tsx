import { For, Show, createEffect, createResource, createSignal } from "solid-js";
import { createGroup, deleteGroup, listGroups, listLinks, renameGroup, reorderGroups } from "../lib/api";
import { dragRows, moved } from "../lib/drag";
import { back } from "../lib/nav";
import { revision, run } from "../lib/store";
import type { Group } from "../lib/types";
import DeleteButton from "../components/DeleteButton";
import Icon from "../components/Icon";
import { NameSheet } from "./Rearrange";

/**
 * A potli's groups: tap a name to change it, drag to reorder, delete with a
 * moment to undo. Every change saves as it is made; Done only leaves.
 */
export default function Groups(props: { potliId: number }) {
  const key = () => ({ id: props.potliId, rev: revision() });
  const [loaded] = createResource(key, (k) => listGroups(k.id));
  const [links] = createResource(key, (k) => listLinks(k.id));
  const [order, setOrder] = createSignal<Group[]>([]);
  const [dragging, setDragging] = createSignal<Group | null>(null);
  const [naming, setNaming] = createSignal(false);
  let list: HTMLOListElement | undefined;

  createEffect(() => {
    if (loaded.state === "ready" && !dragging()) setOrder(loaded());
  });

  const count = (id: number) => {
    const n = (links.error ? [] : (links() ?? [])).filter((l) => l.groupId === id).length;
    return n === 1 ? "1 item" : `${n} items`;
  };

  const rename = async (g: Group, input: HTMLInputElement) => {
    const name = input.value.trim();
    if (name === g.name) return;
    if (name === "" || (await run(() => renameGroup(g.id, name))) === undefined) input.value = g.name;
  };

  const start = (e: PointerEvent, g: Group) => {
    if (!list) return;
    const before = order().map((x) => x.id);
    setDragging(g);
    dragRows(e, {
      container: list,
      onOver: (to) => {
        const from = order().indexOf(g);
        if (from >= 0 && from !== to) setOrder(moved(order(), from, to));
      },
      onEnd: () => {
        const after = order().map((x) => x.id);
        setDragging(null);
        if (after.join() !== before.join()) void run(() => reorderGroups(props.potliId, after));
      },
    });
  };

  return (
    <>
      <main class="screen with-bar">
        <header class="top-bar">
          <button type="button" class="icon-btn" aria-label="Back" onClick={() => back()}>
            <Icon name="back" />
          </button>
        </header>
        <h1 class="screen-heading">Groups</h1>
        <p class="screen-sub">Tap a name to change it.</p>

        <Show when={loaded.state === "ready" && order().length === 0}>
          <p class="empty">No groups yet.</p>
        </Show>
        <ol class="group-list" ref={list}>
          <For each={order()}>
            {(g) => (
              <li data-row class="group-row" classList={{ lifted: dragging() === g }}>
                <label class="group-name">
                  <input
                    aria-label="Group name"
                    maxlength={100}
                    value={g.name}
                    onChange={(e) => void rename(g, e.currentTarget)}
                    onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
                  />
                  <span class="group-count">{count(g.id)}</span>
                </label>
                <DeleteButton class="icon-btn danger" onDelete={() => void run(() => deleteGroup(g.id))}>
                  <Icon name="trash" />
                </DeleteButton>
                <button
                  type="button"
                  class="drag-handle"
                  aria-label={`Move ${g.name}`}
                  onPointerDown={(e) => start(e, g)}
                >
                  <Icon name="grip" />
                </button>
              </li>
            )}
          </For>
        </ol>
        <p class="screen-sub">If you delete a group, its items stay in the potli.</p>
      </main>

      <nav class="action-bar fixed">
        <button type="button" class="action secondary" onClick={() => setNaming(true)}>
          <Icon name="plus" /> New group
        </button>
        <button type="button" class="action primary" onClick={() => back()}>
          Done
        </button>
      </nav>

      <Show when={naming()}>
        <NameSheet
          title="New group"
          onSave={async (name) => (await run(() => createGroup(props.potliId, name, []))) !== undefined}
          onClose={() => setNaming(false)}
        />
      </Show>
    </>
  );
}
