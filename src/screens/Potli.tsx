import { For, Show, createMemo, createResource, createSignal } from "solid-js";
import {
  INBOX_ID,
  copyText,
  createGroup,
  deleteGroup,
  deletePotli,
  getPotli,
  listGroups,
  listLinks,
  moveLinks,
  potliText,
  renameGroup,
  renamePotli,
  setGroupCollapsed,
} from "../lib/api";
import { money, sumPrices } from "../lib/format";
import { back, backThen, go, pushBack } from "../lib/nav";
import { currency } from "../lib/prefs";
import { revision, run, showNotice } from "../lib/store";
import type { Group, Link } from "../lib/types";
import DeleteButton from "../components/DeleteButton";
import Icon from "../components/Icon";
import LinkFlow from "../components/LinkFlow";
import LinkRow from "../components/LinkRow";
import Sheet from "../components/Sheet";
import Totals from "../components/Totals";
import { NameSheet } from "./Rearrange";

type Open =
  | { kind: "none" }
  | { kind: "link"; link: Link }
  | { kind: "options" }
  | { kind: "new-group" }
  | { kind: "group"; group: Group }
  | { kind: "move" };

interface Block {
  group: Group | null;
  links: { link: Link; n: number }[];
}

export default function PotliScreen(props: { id: number }) {
  const key = () => ({ id: props.id, rev: revision() });
  const [potli] = createResource(key, (k) => getPotli(k.id));
  const [links] = createResource(key, (k) => listLinks(k.id));
  const [groups] = createResource(key, (k) => listGroups(k.id));
  const [open, setOpen] = createSignal<Open>({ kind: "none" });
  // Long-press starts selecting; null means not selecting.
  const [selected, setSelected] = createSignal<Set<number> | null>(null);

  // Guarded reads: an errored resource throws when called, and this screen
  // briefly outlives its potli when it is deleted.
  const p = () => (potli.error ? undefined : potli());
  const allLinks = () => (links.error ? [] : (links() ?? []));
  const allGroups = () => (groups.error ? [] : (groups() ?? []));
  const close = () => setOpen({ kind: "none" });

  // Same order as share text and rearrange: ungrouped first, then each group.
  // Numbers run through the whole potli, collapsed groups included.
  const blocks = createMemo<Block[]>(() => {
    const ls = allLinks();
    let n = 0;
    const number = (l: Link) => ({ link: l, n: ++n });
    const out: Block[] = [{ group: null, links: ls.filter((l) => l.groupId === null).map(number) }];
    for (const g of allGroups()) {
      out.push({ group: g, links: ls.filter((l) => l.groupId === g.id).map(number) });
    }
    return out;
  });

  const startSelecting = (id: number) => {
    if (selected()) return;
    setSelected(new Set([id]));
    // Android back leaves selection instead of the screen.
    pushBack(() => setSelected(null));
  };
  const toggle = (id: number) => {
    const s = new Set(selected());
    if (s.has(id)) s.delete(id);
    else s.add(id);
    if (s.size === 0) back();
    else setSelected(s);
  };

  const shareAsText = async () => {
    const text = await run(() => potliText(props.id, currency().symbol));
    if (text === undefined) return;
    const ok = await run(() => copyText(text));
    if (ok !== undefined) showNotice("Copied as a numbered list");
  };

  const collapse = (g: Group) => void run(() => setGroupCollapsed(g.id, !g.collapsed));

  const groupTail = (b: Block) => {
    const g = b.group;
    if (!g) return "";
    const total = sumPrices(b.links.map((x) => x.link.price));
    if (g.collapsed || total === 0) return b.links.length === 1 ? "1 link" : `${b.links.length} links`;
    return money(total);
  };

  return (
    <>
      <main class="screen with-bar">
        <Show
          when={selected()}
          fallback={
            <header class="top-bar">
              <button type="button" class="icon-btn" aria-label="Back" onClick={() => back()}>
                <Icon name="back" />
              </button>
              <div class="top-actions">
                <button
                  type="button"
                  class="icon-btn"
                  aria-label="Rearrange"
                  disabled={!p()}
                  onClick={() => go({ name: "rearrange", potliId: props.id })}
                >
                  <Icon name="sort" />
                </button>
                <button
                  type="button"
                  class="icon-btn"
                  aria-label="Potli options"
                  disabled={!p()}
                  onClick={() => setOpen({ kind: "options" })}
                >
                  <Icon name="more" />
                </button>
              </div>
            </header>
          }
        >
          {(s) => (
            <header class="top-bar selecting">
              <button type="button" class="icon-btn" aria-label="Stop selecting" onClick={() => back()}>
                <Icon name="close" />
              </button>
              <span class="select-count">{s().size} selected</span>
              <button type="button" class="text-btn" onClick={() => setOpen({ kind: "move" })}>
                Group
              </button>
            </header>
          )}
        </Show>

        <h1 class="display">{p()?.name ?? ""}</h1>
        <hr class="rule" />

        <Totals total={p()?.total ?? 0} bought={p()?.bought ?? 0} />

        <Show when={links.error}>
          <p class="inline-error" role="alert">Could not load links: {String(links.error)}</p>
        </Show>

        <Show when={links.state === "ready" && allLinks().length === 0 && allGroups().length === 0}>
          <p class="empty">Nothing here yet. Paste a link to start.</p>
        </Show>

        <For each={blocks()}>
          {(b) => (
            <section>
              <Show when={b.group}>
                {(g) => (
                  <div class="group-head">
                    <button
                      type="button"
                      class="group-toggle"
                      aria-expanded={!g().collapsed}
                      onClick={() => collapse(g())}
                    >
                      <span class="group-chevron" classList={{ closed: g().collapsed }}>
                        <Icon name="down" size={22} />
                      </span>
                      <span class="group-name">{g().name}</span>
                    </button>
                    <button
                      type="button"
                      class="group-tail"
                      aria-label={`${g().name} options`}
                      onClick={() => setOpen({ kind: "group", group: g() })}
                    >
                      {groupTail(b)}
                    </button>
                  </div>
                )}
              </Show>
              <Show when={!b.group?.collapsed}>
                <ol class="link-list">
                  <For each={b.links}>
                    {(x) => (
                      <LinkRow
                        link={x.link}
                        index={x.n}
                        selected={selected()?.has(x.link.id)}
                        onTap={() =>
                          selected() ? toggle(x.link.id) : setOpen({ kind: "link", link: x.link })
                        }
                        onLongPress={() => startSelecting(x.link.id)}
                      />
                    )}
                  </For>
                </ol>
              </Show>
            </section>
          )}
        </For>

        <Show when={p()}>
          <button type="button" class="new-group" onClick={() => setOpen({ kind: "new-group" })}>
            <Icon name="plus" size={22} /> New group
          </button>
        </Show>
      </main>

      <nav class="action-bar fixed">
        <button
          type="button"
          class="action secondary"
          disabled={allLinks().length === 0}
          onClick={() => void shareAsText()}
        >
          <Icon name="share" /> Share as text
        </button>
        <button
          type="button"
          class="action primary"
          onClick={() => go({ name: "new-link", potliId: props.id })}
        >
          <Icon name="plus" /> Paste link
        </button>
      </nav>

      <Show when={(() => { const o = open(); return o.kind === "link" ? o.link : undefined; })()}>
        {(l) => <LinkFlow link={l()} onClose={close} />}
      </Show>

      <Show when={open().kind === "options" && p()}>
        {(current) => <OptionsSheet id={current().id} name={current().name} onClose={close} />}
      </Show>

      <Show when={open().kind === "new-group"}>
        <NameSheet
          title="New group"
          onSave={async (name) => (await run(() => createGroup(props.id, name, []))) !== undefined}
          onClose={close}
        />
      </Show>

      <Show when={(() => { const o = open(); return o.kind === "group" ? o.group : undefined; })()}>
        {(g) => <GroupSheet group={g()} onClose={close} />}
      </Show>

      <Show when={open().kind === "move" && selected()}>
        {(s) => (
          <MoveSheet
            potliId={props.id}
            linkIds={[...s()]}
            groups={allGroups()}
            onClose={close}
            onDone={() => setSelected(null)}
          />
        )}
      </Show>
    </>
  );
}

/** Where selected links go: an existing group, a new one, or out of groups. */
function MoveSheet(props: {
  potliId: number;
  linkIds: number[];
  groups: Group[];
  onClose: () => void;
  onDone: () => void;
}) {
  const [name, setName] = createSignal("");

  // Two layers close together: this sheet and the selection mode.
  const finish = () => {
    props.onDone();
    back(2);
  };

  const moveTo = async (groupId: number | null) => {
    const ok = await run(async () => {
      await moveLinks(props.potliId, groupId, props.linkIds);
      return true;
    });
    if (ok) finish();
  };

  const create = async (e: SubmitEvent) => {
    e.preventDefault();
    if (name().trim() === "") return;
    const g = await run(() => createGroup(props.potliId, name(), props.linkIds));
    if (g) finish();
  };

  const count = () => (props.linkIds.length === 1 ? "1 link" : `${props.linkIds.length} links`);

  return (
    <Sheet label="Group links" onClose={() => props.onClose()}>
      <h2 class="sheet-title">Group {count()}</h2>
      <form class="fields" onSubmit={create}>
        <label class="field">
          <span>New group</span>
          <div class="input-with-btn">
            <input
              maxlength={100}
              placeholder="Name"
              value={name()}
              onInput={(e) => setName(e.currentTarget.value)}
            />
            <button type="submit" class="side-btn" disabled={name().trim() === ""}>
              Create
            </button>
          </div>
        </label>
      </form>
      <ul class="menu">
        <For each={props.groups}>
          {(g) => (
            <li>
              <button type="button" class="menu-row" onClick={() => void moveTo(g.id)}>
                {g.name}
              </button>
            </li>
          )}
        </For>
        <li>
          <button type="button" class="menu-row muted" onClick={() => void moveTo(null)}>
            No group
          </button>
        </li>
      </ul>
    </Sheet>
  );
}

function GroupSheet(props: { group: Group; onClose: () => void }) {
  const [name, setName] = createSignal(props.group.name);

  const save = async (e: SubmitEvent) => {
    e.preventDefault();
    if (await run(() => renameGroup(props.group.id, name()))) back();
  };

  const remove = async () => {
    const ok = await run(async () => {
      await deleteGroup(props.group.id);
      return true;
    });
    if (ok) back();
  };

  return (
    <Sheet label="Group options" onClose={() => props.onClose()}>
      <h2 class="sheet-title">{props.group.name}</h2>
      <form class="fields" onSubmit={save}>
        <label class="field">
          <span>Name</span>
          <input maxlength={100} value={name()} onInput={(e) => setName(e.currentTarget.value)} />
        </label>
        <button type="submit" class="block-btn" disabled={name().trim() === ""}>
          Rename
        </button>
      </form>
      <DeleteButton class="block-btn danger" onDelete={() => void remove()}>
        <Icon name="trash" size={20} /> Delete group, keep its links
      </DeleteButton>
    </Sheet>
  );
}

function OptionsSheet(props: { id: number; name: string; onClose: () => void }) {
  const [name, setName] = createSignal(props.name);

  const save = async (e: SubmitEvent) => {
    e.preventDefault();
    if (await run(() => renamePotli(props.id, name()))) back();
  };

  const remove = async () => {
    const ok = await run(async () => {
      await deletePotli(props.id);
      return true;
    });
    // Close this sheet and the potli screen together.
    if (ok) back(2);
  };

  return (
    <Sheet label="Potli options" onClose={() => props.onClose()}>
      <form class="fields" onSubmit={save}>
        <label class="field">
          <span>Name</span>
          <input maxlength={100} value={name()} onInput={(e) => setName(e.currentTarget.value)} />
        </label>
        <button type="submit" class="block-btn" disabled={name().trim() === ""}>
          Rename
        </button>
      </form>
      <button
        type="button"
        class="block-btn"
        // Leave the sheet first so the new screen stacks above the potli.
        onClick={() => backThen(() => go({ name: "rearrange", potliId: props.id }))}
      >
        <Icon name="sort" size={20} /> Rearrange links and groups
      </button>
      <Show when={props.id !== INBOX_ID}>
        <DeleteButton class="block-btn danger" onDelete={() => void remove()}>
          <Icon name="trash" size={20} /> Delete potli and its links
        </DeleteButton>
      </Show>
    </Sheet>
  );
}
