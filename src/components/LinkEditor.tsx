import { For, Show, createResource, createSignal, onCleanup, onMount, type JSX } from "solid-js";
import {
  addLink,
  copyText,
  deleteLink,
  errorMessage,
  listGroups,
  listPotlis,
  previewPage,
  readClipboard,
  setLinkPicture,
  shareText,
  updateLink,
} from "../lib/api";
import { firstUrl } from "../lib/format";
import { back } from "../lib/nav";
import { currency, prefs } from "../lib/prefs";
import { revision, run, showError, showNotice } from "../lib/store";
import { forgetThumbs } from "../lib/thumbs";
import type { Link } from "../lib/types";
import DeleteButton from "./DeleteButton";
import Icon from "./Icon";
import Picture, { type PictureChoice } from "./Picture";
import PictureSheet from "./PictureSheet";
import Sheet from "./Sheet";
import Toggle from "./Toggle";

type FetchState = "idle" | "fetching" | "done" | "failed";

const looksLikeUrl = (s: string) => /^https?:\/\/\S+$/i.test(s.trim());

/**
 * New link (full screen, `link` null) or Edit link (sheet). Both save the
 * same way; only the layout and a few edit-only actions differ.
 */
export default function LinkEditor(props: {
  link: Link | null;
  potliId: number;
  /** New link: start in this group (the gallery tab it was added from). */
  groupId?: number | null;
  /** Prefilled link and title, from Share → Potli. */
  url?: string;
  title?: string;
  onClose: () => void;
}) {
  const editing = props.link;
  const [potlis] = createResource(revision, listPotlis);
  const [url, setUrl] = createSignal(editing?.url ?? props.url ?? "");
  const [title, setTitle] = createSignal(editing?.title ?? props.title ?? "");
  // A shared title is a guess; the page's own title replaces it.
  let titleIsGuess = !editing && props.title !== undefined;
  const [price, setPrice] = createSignal(editing?.price ?? "");
  const [note, setNote] = createSignal(editing?.note ?? "");
  const [potliId, setPotliId] = createSignal(editing?.potliId ?? props.potliId);
  const [groupId, setGroupId] = createSignal<number | null>(
    editing ? editing.groupId : (props.groupId ?? null),
  );
  const [done, setDone] = createSignal(editing?.done ?? false);
  const [picture, setPicture] = createSignal<PictureChoice>(
    editing?.hasImage ? { kind: "saved", linkId: editing.id } : { kind: "none" },
  );
  const [fromPage, setFromPage] = createSignal<number[]>([]);
  const [fetchState, setFetchState] = createSignal<FetchState>("idle");
  const [saving, setSaving] = createSignal(false);
  const [choosing, setChoosing] = createSignal(false);
  const [groups] = createResource(
    () => ({ id: potliId(), rev: revision() }),
    (k) => listGroups(k.id),
  );
  let urlInput: HTMLInputElement | undefined;

  // A slow fetch must not write into a form that is already gone.
  let closed = false;
  onCleanup(() => {
    closed = true;
  });

  // The page is read once per address. Saving waits for a read in flight,
  // so a quick Save still gets the title, price and picture.
  let fetchedUrl = "";
  let inflight: Promise<void> | undefined;
  const readPage = (raw: string): Promise<void> | undefined => {
    const u = raw.trim();
    if (editing || !prefs().fetchPreviews || !looksLikeUrl(u)) return undefined;
    if (u === fetchedUrl) return inflight;
    fetchedUrl = u;
    setFetchState("fetching");
    inflight = previewPage(u, currency().code)
      .then((found) => {
        if (closed || url().trim() !== u) return;
        if ((title().trim() === "" || titleIsGuess) && found.title) setTitle(found.title);
        if (price().trim() === "" && found.price) setPrice(found.price);
        setFromPage(found.pictures);
        const first = found.pictures[0];
        if (picture().kind === "none" && first !== undefined) {
          setPicture({ kind: "staged", id: first });
        }
        setFetchState("done");
      })
      .catch((e: unknown) => {
        if (closed) return;
        setFetchState("failed");
        showError(errorMessage(e));
      });
    return inflight;
  };

  const paste = async () => {
    const text = await run(readClipboard);
    if (text === undefined) return;
    const found = text ? (firstUrl(text) ?? text.trim()) : "";
    if (found === "") {
      showError("The clipboard is empty");
      return;
    }
    setUrl(found);
    void readPage(found);
  };

  onMount(() => {
    if (editing) return;
    if (props.url) {
      void readPage(props.url);
      return;
    }
    // "Paste link" means paste: take a link from the clipboard if there is one.
    void readClipboard()
      .then((text) => {
        const found = text ? firstUrl(text) : null;
        if (found && !closed && url().trim() === "") {
          setUrl(found);
          void readPage(found);
        } else {
          urlInput?.focus();
        }
      })
      .catch(() => urlInput?.focus());
  });

  const blankToNull = (s: string) => (s.trim() === "" ? null : s);

  const save = async (e?: SubmitEvent) => {
    e?.preventDefault();
    if (saving()) return;
    setSaving(true);
    await readPage(url());
    const fields = {
      potliId: potliId(),
      groupId: groupId(),
      url: url(),
      title: blankToNull(title()),
      note: blankToNull(note()),
      price: blankToNull(price()),
    };
    const saved = await run(async () => {
      const link = editing
        ? await updateLink(editing.id, { ...fields, done: done() })
        : await addLink(fields);
      const p = picture();
      if (p.kind === "staged") await setLinkPicture(link.id, p.id);
      else if (p.kind === "none" && link.hasImage) await setLinkPicture(link.id, null);
      forgetThumbs(link.id);
      return link;
    });
    setSaving(false);
    // Swiping back during the save already closed the form.
    if (saved && !closed) back();
  };

  const remove = async () => {
    if (!editing) return;
    const ok = await run(async () => {
      await deleteLink(editing.id);
      return true;
    });
    if (ok && !closed) back();
  };

  const copy = () =>
    void copyText(url())
      .then(() => showNotice("Link copied"))
      .catch((e: unknown) => showError(errorMessage(e)));

  const share = () => {
    const t = title().trim();
    void shareText(t ? `${t}\n${url()}` : url()).catch((e: unknown) => showError(errorMessage(e)));
  };

  const changePotli = (id: number) => {
    setPotliId(id);
    // Groups belong to one potli; moving leaves the link ungrouped.
    setGroupId(null);
  };

  const status = () => {
    switch (fetchState()) {
      case "fetching":
        return "Reading the page…";
      case "done":
        return "Details filled in from the page";
      case "failed":
        return "Could not read the page";
      default:
        return prefs().fetchPreviews ? "Details fill in from the page" : "Previews are off";
    }
  };

  const linkField = (
    <div class="field">
      <span>Link</span>
      <div class="input-with-btn">
        <input
          ref={urlInput}
          type="url"
          inputmode="url"
          autocapitalize="off"
          autocomplete="off"
          spellcheck={false}
          maxlength={2048}
          placeholder="https://"
          aria-label="Link"
          value={url()}
          onInput={(e) => setUrl(e.currentTarget.value)}
          onChange={(e) => void readPage(e.currentTarget.value)}
        />
        <button type="button" class="side-btn" onClick={() => void paste()}>
          <Icon name="paste" size={20} /> Paste
        </button>
      </div>
    </div>
  );

  const pictureBlock = (
    <div class="picture-block">
      <Picture choice={picture()} url={url()} class="hero" />
      <div class="picture-side">
        <Show when={!editing}>
          <p class="picture-status">{status()}</p>
        </Show>
        <button type="button" class="side-btn" onClick={() => setChoosing(true)}>
          <Icon name="image" size={20} /> Change picture
        </button>
      </div>
    </div>
  );

  const titleField = (
    <label class="field">
      <span>Title</span>
      <input
        maxlength={300}
        placeholder="Optional"
        value={title()}
        onInput={(e) => {
          titleIsGuess = false;
          setTitle(e.currentTarget.value);
        }}
      />
    </label>
  );

  const priceField = (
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
  );

  const placeFields = (
    <div class="field-pair">
      <label class="field">
        <span>Potli</span>
        <select value={potliId()} onChange={(e) => changePotli(Number(e.currentTarget.value))}>
          {/* Nothing can be saved into a locked potli. */}
          <For each={(potlis.error ? [] : (potlis() ?? [])).filter((p) => !p.locked || p.id === potliId())}>
            {(p) => (
              <option value={p.id} selected={p.id === potliId()}>
                {p.name}
              </option>
            )}
          </For>
        </select>
      </label>
      <label class="field">
        <span>Group</span>
        <select
          value={groupId() ?? ""}
          onChange={(e) => {
            const v = e.currentTarget.value;
            setGroupId(v === "" ? null : Number(v));
          }}
        >
          <option value="" selected={groupId() === null}>
            No group
          </option>
          <For each={groups.error ? [] : groups()}>
            {(g) => (
              <option value={g.id} selected={g.id === groupId()}>
                {g.name}
              </option>
            )}
          </For>
        </select>
      </label>
    </div>
  );

  const noteField = (
    <label class="field">
      <span>Note</span>
      <textarea
        rows={3}
        maxlength={2000}
        value={note()}
        onInput={(e) => setNote(e.currentTarget.value)}
      />
    </label>
  );

  const saveLabel = () => {
    if (saving() && fetchState() === "fetching") return "Reading the page…";
    return editing ? "Save changes" : "Save link";
  };

  const footer = (
    <div class="action-bar" classList={{ fixed: !editing }}>
      <button type="button" class="action secondary" onClick={() => back()}>
        Cancel
      </button>
      <button
        type="submit"
        form="link-form"
        class="action primary"
        disabled={saving() || url().trim() === ""}
      >
        {saveLabel()}
      </button>
    </div>
  );

  const pictureSheet = (
    <Show when={choosing()}>
      <PictureSheet
        url={url()}
        fromPage={fromPage()}
        current={picture()}
        onPageFetched={setFromPage}
        onChoose={setPicture}
        onClose={() => setChoosing(false)}
      />
    </Show>
  );

  const form = (children: JSX.Element) => (
    <form id="link-form" class="fields" onSubmit={save}>
      {children}
    </form>
  );

  if (!editing) {
    return (
      <>
        <main class="screen with-bar">
          <header class="top-bar start">
            <button type="button" class="icon-btn" aria-label="Close" onClick={() => back()}>
              <Icon name="close" />
            </button>
            <h1 class="screen-title">New link</h1>
          </header>
          {form(
            <>
              {linkField}
              {pictureBlock}
              {titleField}
              {priceField}
              {placeFields}
              {noteField}
            </>,
          )}
        </main>
        {footer}
        {pictureSheet}
      </>
    );
  }

  return (
    <>
      <Sheet label="Edit link" onClose={() => props.onClose()} footer={footer}>
        <h2 class="sheet-title">Edit link</h2>
        {form(
          <>
            {pictureBlock}
            {titleField}
            {linkField}
            <div class="field-pair align-end">
              {priceField}
              <div class="inline-toggle">
                <span>Bought</span>
                <Toggle label="Bought" checked={done()} onChange={setDone} />
              </div>
            </div>
            {placeFields}
            {noteField}
          </>,
        )}
        <div class="chip-row edit-actions">
          <button type="button" class="chip" onClick={copy}>
            <Icon name="copy" size={20} /> Copy
          </button>
          <button type="button" class="chip" onClick={share}>
            <Icon name="share" size={20} /> Share
          </button>
          <DeleteButton class="chip danger" onDelete={() => void remove()}>
            <Icon name="trash" size={20} /> Delete
          </DeleteButton>
        </div>
      </Sheet>
      {pictureSheet}
    </>
  );
}
