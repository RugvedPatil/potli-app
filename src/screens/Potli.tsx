import { For, Show, createResource, createSignal } from "solid-js";
import { INBOX_ID, deletePotli, getPotli, listLinks, renamePotli } from "../lib/api";
import { back } from "../lib/nav";
import { revision, run } from "../lib/store";
import type { Link } from "../lib/types";
import DeleteButton from "../components/DeleteButton";
import Icon from "../components/Icon";
import LinkRow from "../components/LinkRow";
import LinkSheet from "../components/LinkSheet";
import Sheet from "../components/Sheet";
import Totals from "../components/Totals";

type Open = { kind: "none" } | { kind: "link"; link: Link | null } | { kind: "options" };

export default function PotliScreen(props: { id: number }) {
  const key = () => ({ id: props.id, rev: revision() });
  const [potli] = createResource(key, (k) => getPotli(k.id));
  const [links] = createResource(key, (k) => listLinks(k.id));
  const [open, setOpen] = createSignal<Open>({ kind: "none" });

  // Guarded reads: an errored resource throws when called, and this screen
  // briefly outlives its potli when it is deleted.
  const p = () => (potli.error ? undefined : potli());
  const list = () => (links.error ? [] : (links() ?? []));
  const close = () => setOpen({ kind: "none" });
  const openLink = () => {
    const o = open();
    return o.kind === "link" ? o : undefined;
  };

  return (
    <>
      <main class="screen with-bar">
        <header class="top-bar">
          <button type="button" class="icon-btn" aria-label="Back" onClick={() => back()}>
            <Icon name="back" />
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
        </header>

        <h1 class="display">{p()?.name ?? ""}</h1>
        <hr class="rule" />

        <Totals total={p()?.total ?? 0} bought={p()?.bought ?? 0} />

        <Show when={links.error}>
          <p class="inline-error" role="alert">Could not load links: {String(links.error)}</p>
        </Show>

        <Show when={links.state === "ready" && list().length === 0}>
          <p class="empty">Nothing here yet. Paste a link to start.</p>
        </Show>

        <ol class="link-list">
          <For each={list()}>
            {(l, i) => (
              <LinkRow link={l} index={i() + 1} onTap={() => setOpen({ kind: "link", link: l })} />
            )}
          </For>
        </ol>
      </main>

      {/* "Share as text" joins this bar once export (M2) exists. */}
      <nav class="action-bar fixed">
        <button
          type="button"
          class="action primary"
          onClick={() => setOpen({ kind: "link", link: null })}
        >
          <Icon name="plus" /> Paste link
        </button>
      </nav>

      <Show when={openLink()}>
        {(o) => <LinkSheet link={o().link} potliId={props.id} onClose={close} />}
      </Show>

      <Show when={open().kind === "options" && p()}>
        {(current) => <OptionsSheet id={current().id} name={current().name} onClose={close} />}
      </Show>
    </>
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
      <Show when={props.id !== INBOX_ID}>
        <DeleteButton class="block-btn danger" onDelete={() => void remove()}>
          <Icon name="trash" size={20} /> Delete potli and its links
        </DeleteButton>
      </Show>
    </Sheet>
  );
}
