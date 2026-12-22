import { For, Show, createResource, createSignal, onMount } from "solid-js";
import {
  addLink,
  deleteLink,
  errorMessage,
  fetchPreview,
  listPotlis,
  openLink,
  updateLink,
} from "../lib/api";
import { domain, savedOn } from "../lib/format";
import { back } from "../lib/nav";
import { currency, prefs } from "../lib/prefs";
import { revision, run, showError } from "../lib/store";
import { forgetThumbs } from "../lib/thumbs";
import type { Link } from "../lib/types";
import DeleteButton from "./DeleteButton";
import Icon from "./Icon";
import Sheet from "./Sheet";
import Thumb from "./Thumb";
import Toggle from "./Toggle";

/** Adds a link when `link` is null, otherwise edits it. */
export default function LinkSheet(props: {
  link: Link | null;
  /** Where a new link goes unless the user picks another potli. */
  potliId: number;
  onClose: () => void;
}) {
  const editing = props.link;
  const [potlis] = createResource(revision, listPotlis);
  const [url, setUrl] = createSignal(editing?.url ?? "");
  const [title, setTitle] = createSignal(editing?.title ?? "");
  const [price, setPrice] = createSignal(editing?.price ?? "");
  const [note, setNote] = createSignal(editing?.note ?? "");
  const [potliId, setPotliId] = createSignal(editing?.potliId ?? props.potliId);
  const [done, setDone] = createSignal(editing?.done ?? false);
  const [saving, setSaving] = createSignal(false);
  const [fetching, setFetching] = createSignal(false);
  // The link as last saved; a refetch can change its title and picture.
  const [current, setCurrent] = createSignal(editing);
  let urlInput: HTMLInputElement | undefined;

  onMount(() => {
    if (!editing) urlInput?.focus();
  });

  const blankToNull = (s: string) => (s.trim() === "" ? null : s);

  const save = async (e?: SubmitEvent) => {
    e?.preventDefault();
    if (saving()) return;
    setSaving(true);
    const fields = {
      potliId: potliId(),
      url: url(),
      title: blankToNull(title()),
      note: blankToNull(note()),
      price: blankToNull(price()),
    };
    const saved = await run(() =>
      editing ? updateLink(editing.id, { ...fields, done: done() }) : addLink(fields),
    );
    setSaving(false);
    if (!saved) return;
    back();
    // Saving never waits on the network: the preview follows in the background.
    if (!editing && prefs().fetchPreviews) void refresh(saved.id);
  };

  /** Fetches a preview and refreshes every view of this link. */
  const refresh = (id: number) =>
    run(async () => {
      const updated = await fetchPreview(id);
      forgetThumbs(id);
      return updated;
    });

  const refetch = async () => {
    if (!editing || fetching()) return;
    setFetching(true);
    const updated = await refresh(editing.id);
    setFetching(false);
    if (!updated) return;
    setCurrent(updated);
    if (title().trim() === "" && updated.title) setTitle(updated.title);
  };

  const remove = async () => {
    if (!editing) return;
    const ok = await run(async () => {
      await deleteLink(editing.id);
      return true;
    });
    if (ok) back();
  };

  const open = () => openLink(url()).catch((e: unknown) => showError(errorMessage(e)));

  return (
    <Sheet
      label={editing ? "Edit link" : "Add link"}
      onClose={() => props.onClose()}
      footer={
        <div class="action-bar">
          <Show
            when={editing}
            fallback={
              <button type="button" class="action secondary" onClick={() => back()}>
                Cancel
              </button>
            }
          >
            <button type="button" class="action secondary" onClick={open}>
              <Icon name="open" /> Open link
            </button>
          </Show>
          <button
            type="submit"
            form="link-form"
            class="action primary"
            disabled={saving() || url().trim() === ""}
          >
            {editing ? "Save changes" : "Save link"}
          </button>
        </div>
      }
    >
      <Show
        when={current()}
        fallback={<h2 class="sheet-title">Add a link</h2>}
      >
        {(l) => (
          <>
            <div class="sheet-head">
              <Thumb link={l()} large />
              <div class="sheet-head-text">
                <h2>{l().title ?? domain(l().url)}</h2>
                <p>
                  {domain(l().url)}, saved {savedOn(l().createdAt)}
                </p>
              </div>
            </div>
            <div class="chip-row">
              <button type="button" class="chip" disabled={fetching()} onClick={refetch}>
                <Icon name="refresh" size={20} /> {fetching() ? "Fetching…" : "Refetch"}
              </button>
              <DeleteButton class="chip danger" onDelete={() => void remove()}>
                <Icon name="trash" size={20} /> Delete
              </DeleteButton>
            </div>
          </>
        )}
      </Show>

      <form id="link-form" class="fields" onSubmit={save}>
        <label class="field">
          <span>Link</span>
          <input
            ref={urlInput}
            type="url"
            inputmode="url"
            autocapitalize="off"
            autocomplete="off"
            spellcheck={false}
            maxlength={2048}
            placeholder="https://"
            value={url()}
            onInput={(e) => setUrl(e.currentTarget.value)}
          />
        </label>
        <label class="field">
          <span>Title</span>
          <input
            maxlength={300}
            placeholder="Optional"
            value={title()}
            onInput={(e) => setTitle(e.currentTarget.value)}
          />
        </label>
        <div class="field-pair">
          <label class="field">
            <span>Price ({currency().symbol})</span>
            <input
              inputmode="decimal"
              maxlength={20}
              placeholder="Optional"
              value={price()}
              onInput={(e) => setPrice(e.currentTarget.value)}
            />
          </label>
          <label class="field">
            <span>Potli</span>
            <select value={potliId()} onChange={(e) => setPotliId(Number(e.currentTarget.value))}>
              <For each={potlis()}>
                {(p) => (
                  <option value={p.id} selected={p.id === potliId()}>
                    {p.name}
                  </option>
                )}
              </For>
            </select>
          </label>
        </div>
        <label class="field">
          <span>Note</span>
          <textarea
            rows={2}
            maxlength={2000}
            placeholder="Optional"
            value={note()}
            onInput={(e) => setNote(e.currentTarget.value)}
          />
        </label>
        <Show when={editing}>
          <div class="setting">
            <span class="setting-title">Bought</span>
            <Toggle label="Bought" checked={done()} onChange={setDone} />
          </div>
        </Show>
      </form>
    </Sheet>
  );
}
