import { Show, createSignal, onCleanup } from "solid-js";
import { addLink, deleteLink, updateLink } from "../lib/api";
import { rememberSelected } from "../lib/gallery";
import { back } from "../lib/nav";
import { run } from "../lib/store";
import type { Link } from "../lib/types";
import DeleteButton from "../components/DeleteButton";
import Icon from "../components/Icon";
import PlaceFields from "../components/PlaceFields";

const blankToNull = (s: string) => (s.trim() === "" ? null : s);

/** Add or edit a text note: a title and plain text, written in place. */
export default function NoteEditor(props: { potliId: number; groupId: number | null; item?: Link }) {
  const editing = props.item;
  const [title, setTitle] = createSignal(editing?.title ?? "");
  const [text, setText] = createSignal(editing?.note ?? "");
  const [potliId, setPotliId] = createSignal(editing?.potliId ?? props.potliId);
  const [groupId, setGroupId] = createSignal<number | null>(editing ? editing.groupId : props.groupId);
  const [busy, setBusy] = createSignal(false);
  const empty = () => title().trim() === "" && text().trim() === "";

  let closed = false;
  onCleanup(() => {
    closed = true;
  });

  const save = async (e: SubmitEvent) => {
    e.preventDefault();
    if (busy() || empty()) return;
    setBusy(true);
    const fields = {
      potliId: potliId(),
      groupId: groupId(),
      url: "",
      title: blankToNull(title()),
      note: blankToNull(text()),
      price: null,
    };
    const saved = await run(() =>
      editing
        ? updateLink(editing.id, { ...fields, done: editing.done })
        : addLink({ ...fields, kind: "note" }),
    );
    setBusy(false);
    if (!saved) return;
    rememberSelected(saved.potliId, saved.id);
    if (!closed) back();
  };

  const remove = async () => {
    if (!editing) return;
    const ok = await run(async () => {
      await deleteLink(editing.id);
      return true;
    });
    if (ok && !closed) back();
  };

  return (
    <>
      <main class="screen with-bar note-editor">
        <header class="top-bar start">
          <button type="button" class="icon-btn" aria-label="Close without saving" onClick={() => back()}>
            <Icon name="close" />
          </button>
          <h1 class="screen-title">Text note</h1>
        </header>
        <form id="note-form" class="fields" onSubmit={save}>
          <div class="note-sheet">
            <input
              class="note-title-input"
              aria-label="Title"
              placeholder="Title"
              maxlength={300}
              value={title()}
              onInput={(e) => setTitle(e.currentTarget.value)}
            />
            <textarea
              class="note-text-input"
              aria-label="Note"
              placeholder="Write anything"
              maxlength={2000}
              value={text()}
              onInput={(e) => setText(e.currentTarget.value)}
            />
          </div>
          <p class="field-hint">
            # Heading · - List · 1. Numbered · - [ ] To do · **bold** · *italic*
          </p>
          <PlaceFields potliId={potliId()} groupId={groupId()} onPotli={setPotliId} onGroup={setGroupId} />
          <Show when={editing}>
            <DeleteButton class="block-btn danger" onDelete={() => void remove()}>
              <Icon name="trash" size={20} /> Delete note
            </DeleteButton>
          </Show>
        </form>
      </main>
      <nav class="action-bar fixed">
        <button type="button" class="action secondary" onClick={() => back()}>
          Cancel
        </button>
        <button type="submit" form="note-form" class="action primary" disabled={busy() || empty()}>
          {editing ? "Save changes" : "Save note"}
        </button>
      </nav>
    </>
  );
}
