import { For, Show, createSignal } from "solid-js";
import { pickPicture, previewPage } from "../lib/api";
import { back, backThen } from "../lib/nav";
import { currency } from "../lib/prefs";
import { run } from "../lib/store";
import type { PictureSource } from "../lib/types";
import Icon from "./Icon";
import Picture, { type PictureChoice } from "./Picture";
import Sheet from "./Sheet";

/**
 * Choose a link's picture: one from the page, the gallery, the camera, the
 * clipboard, or none. Page pictures are picked then confirmed; the other
 * sources apply as soon as they return one.
 */
export default function PictureSheet(props: {
  url: string;
  /** Staged ids already fetched from the page. */
  fromPage: number[];
  current: PictureChoice;
  onPageFetched: (ids: number[]) => void;
  onChoose: (choice: PictureChoice) => void;
  onClose: () => void;
}) {
  const [selected, setSelected] = createSignal<PictureChoice>(props.current);
  const [busy, setBusy] = createSignal(false);

  const choose = (c: PictureChoice) => backThen(() => props.onChoose(c));

  const pick = async (source: PictureSource) => {
    if (busy()) return;
    setBusy(true);
    const id = await run(() => pickPicture(source));
    setBusy(false);
    if (id !== undefined && id !== null) choose({ kind: "staged", id });
  };

  // Tapping counts as asking, so this works even with automatic fetching off.
  const fetchPage = async () => {
    if (busy()) return;
    setBusy(true);
    const found = await run(() => previewPage(props.url, currency().code));
    setBusy(false);
    if (found) props.onPageFetched(found.pictures);
  };

  const isSelected = (id: number) => {
    const s = selected();
    return s.kind === "staged" && s.id === id;
  };

  return (
    <Sheet
      label="Picture"
      onClose={() => props.onClose()}
      footer={
        <div class="action-bar">
          <button type="button" class="action secondary" onClick={() => back()}>
            Cancel
          </button>
          <button type="button" class="action primary" onClick={() => choose(selected())}>
            Use picture
          </button>
        </div>
      }
    >
      <h2 class="sheet-title">Picture</h2>

      <p class="field-label">From the page</p>
      <Show
        when={props.fromPage.length > 0}
        fallback={
          <button
            type="button"
            class="block-btn page-fetch"
            disabled={busy() || props.url.trim() === ""}
            onClick={() => void fetchPage()}
          >
            <Icon name="refresh" size={20} /> {busy() ? "Reading the page…" : "Get pictures from the page"}
          </button>
        }
      >
        <div class="picture-strip">
          <For each={props.fromPage}>
            {(id) => (
              <button
                type="button"
                class="picture-option"
                classList={{ selected: isSelected(id) }}
                aria-pressed={isSelected(id)}
                aria-label="Picture from the page"
                onClick={() => setSelected({ kind: "staged", id })}
              >
                <Picture choice={{ kind: "staged", id }} url={props.url} class="option" />
              </button>
            )}
          </For>
        </div>
      </Show>

      <ul class="menu">
        <li>
          <button type="button" class="menu-row" disabled={busy()} onClick={() => void pick("gallery")}>
            <Icon name="image" /> Choose from gallery
          </button>
        </li>
        <li>
          <button type="button" class="menu-row" disabled={busy()} onClick={() => void pick("camera")}>
            <Icon name="camera" /> Take a photo
          </button>
        </li>
        <li>
          <button type="button" class="menu-row" disabled={busy()} onClick={() => void pick("clipboard")}>
            <Icon name="paste" /> Paste a picture
          </button>
        </li>
        <li>
          <button type="button" class="menu-row" onClick={() => choose({ kind: "none" })}>
            <Icon name="close" />
            <span>
              No picture
              <span class="setting-sub">Shows the first letter of the site</span>
            </span>
          </button>
        </li>
      </ul>
    </Sheet>
  );
}
