import { Show, createResource, createSignal, onCleanup } from "solid-js";
import { addPhoto, deleteLink, pickPicture, setLinkPicture, updateLink } from "../lib/api";
import { rememberSelected } from "../lib/gallery";
import { back } from "../lib/nav";
import { currency } from "../lib/prefs";
import { stagedUrl } from "../lib/staged";
import { run } from "../lib/store";
import { forgetThumbs, thumbUrl } from "../lib/thumbs";
import type { Link, PictureSource } from "../lib/types";
import DeleteButton from "../components/DeleteButton";
import Icon from "../components/Icon";
import PlaceFields from "../components/PlaceFields";
import Toggle from "../components/Toggle";

const blankToNull = (s: string) => (s.trim() === "" ? null : s);

/**
 * Add or edit a photo: a picture, a caption and an optional price. The
 * picked picture is a resized copy; the original in the gallery is only read.
 */
export default function PhotoEditor(props: { potliId: number; groupId: number | null; item?: Link }) {
  const editing = props.item;
  const [staged, setStaged] = createSignal<number | null>(null);
  const [caption, setCaption] = createSignal(editing?.title ?? "");
  const [price, setPrice] = createSignal(editing?.price ?? "");
  const [potliId, setPotliId] = createSignal(editing?.potliId ?? props.potliId);
  const [groupId, setGroupId] = createSignal<number | null>(editing ? editing.groupId : props.groupId);
  const [done, setDone] = createSignal(editing?.done ?? false);
  const [busy, setBusy] = createSignal(false);

  // A picker or save that returns after the screen closed must not act on it.
  let closed = false;
  onCleanup(() => {
    closed = true;
  });

  // A newly picked picture, else the saved one, else nothing yet.
  const [src] = createResource(
    () => ({ staged: staged(), saved: editing?.id ?? null }),
    (k) => {
      if (k.staged !== null) return stagedUrl(k.staged);
      if (k.saved !== null) return thumbUrl(k.saved);
      return Promise.resolve(undefined);
    },
  );
  const picture = () => (src.error ? undefined : src());
  const hasPicture = () => staged() !== null || editing !== undefined;

  const pick = async (source: PictureSource) => {
    if (busy()) return;
    setBusy(true);
    const id = await run(() => pickPicture(source));
    setBusy(false);
    if (!closed && id !== undefined && id !== null) setStaged(id);
  };

  const save = async (e: SubmitEvent) => {
    e.preventDefault();
    if (busy() || !hasPicture()) return;
    setBusy(true);
    const fields = {
      potliId: potliId(),
      groupId: groupId(),
      url: "",
      title: blankToNull(caption()),
      note: null,
      price: blankToNull(price()),
    };
    const saved = await run(async () => {
      const pic = staged();
      if (!editing) {
        if (pic === null) throw new Error("Choose a photo first");
        return addPhoto({ ...fields, kind: "photo" }, pic);
      }
      const photo = await updateLink(editing.id, { ...fields, done: done() });
      if (pic !== null) {
        await setLinkPicture(photo.id, pic);
        forgetThumbs(photo.id);
      }
      return photo;
    });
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
      <main class="screen with-bar">
        <header class="top-bar start">
          <button type="button" class="icon-btn" aria-label="Close without saving" onClick={() => back()}>
            <Icon name="close" />
          </button>
          <h1 class="screen-title">Photo</h1>
        </header>
        <form id="photo-form" class="fields" onSubmit={save}>
          <div class="photo-pick">
            <Show when={picture()} fallback={<span class="photo-empty">Choose a photo</span>}>
              {(u) => <img src={u()} alt="" />}
            </Show>
          </div>
          <div class="pick-row">
            <button type="button" class="preview-btn" disabled={busy()} onClick={() => void pick("gallery")}>
              <Icon name="image" size={20} /> Gallery
            </button>
            <button type="button" class="preview-btn" disabled={busy()} onClick={() => void pick("camera")}>
              <Icon name="camera" size={20} /> Camera
            </button>
          </div>
          <label class="field">
            <span>Caption</span>
            <input maxlength={300} value={caption()} onInput={(e) => setCaption(e.currentTarget.value)} />
          </label>
          <div class="field-pair align-end">
            <label class="field">
              <span>Price ({currency().symbol}), optional</span>
              <input
                inputmode="decimal"
                maxlength={20}
                value={price()}
                onInput={(e) => setPrice(e.currentTarget.value)}
              />
            </label>
            <Show when={editing}>
              <div class="inline-toggle">
                <span>Bought</span>
                <Toggle label="Bought" checked={done()} onChange={setDone} />
              </div>
            </Show>
          </div>
          <PlaceFields potliId={potliId()} groupId={groupId()} onPotli={setPotliId} onGroup={setGroupId} />
          <Show when={editing}>
            <DeleteButton class="block-btn danger" onDelete={() => void remove()}>
              <Icon name="trash" size={20} /> Delete photo
            </DeleteButton>
          </Show>
        </form>
      </main>
      <nav class="action-bar fixed">
        <button type="button" class="action secondary" onClick={() => back()}>
          Cancel
        </button>
        <button type="submit" form="photo-form" class="action primary" disabled={busy() || !hasPicture()}>
          {editing ? "Save changes" : "Save photo"}
        </button>
      </nav>
    </>
  );
}
