import { Show, createMemo, createResource, createSignal } from "solid-js";
import { errorMessage, listGroups, listPotlis, openLink } from "../lib/api";
import { domain, priceText, savedOn } from "../lib/format";
import { backThen } from "../lib/nav";
import { revision, showError } from "../lib/store";
import { thumbUrl } from "../lib/thumbs";
import type { Link } from "../lib/types";
import Icon from "./Icon";
import LinkEditor from "./LinkEditor";
import Sheet from "./Sheet";

/** Tapping a link: a quick read-only preview first, Edit opens the form. */
export default function LinkFlow(props: { link: Link; onClose: () => void }) {
  const [mode, setMode] = createSignal<"preview" | "edit">("preview");
  // Set while the preview closes on its way to the editor, so that close
  // does not also close the whole flow.
  let switching = false;

  const edit = () => {
    switching = true;
    backThen(() => {
      switching = false;
      setMode("edit");
    });
  };

  return (
    <Show
      when={mode() === "edit"}
      fallback={
        <QuickPreview
          link={props.link}
          onEdit={edit}
          onClose={() => {
            if (!switching) props.onClose();
          }}
        />
      }
    >
      <LinkEditor link={props.link} potliId={props.link.potliId} onClose={() => props.onClose()} />
    </Show>
  );
}

function QuickPreview(props: { link: Link; onEdit: () => void; onClose: () => void }) {
  const [potlis] = createResource(revision, listPotlis);
  const [groups] = createResource(
    () => ({ id: props.link.potliId, rev: revision() }),
    (k) => listGroups(k.id),
  );
  const [hero] = createResource(
    () => (props.link.hasImage ? props.link.id : false),
    (id) => thumbUrl(id),
  );
  const potliName = createMemo(
    () => (potlis.error ? undefined : potlis())?.find((p) => p.id === props.link.potliId)?.name,
  );
  const groupName = createMemo(
    () => (groups.error ? undefined : groups())?.find((g) => g.id === props.link.groupId)?.name,
  );
  const heroUrl = () => (hero.error ? undefined : hero());

  const open = () =>
    void openLink(props.link.url).catch((e: unknown) => showError(errorMessage(e)));

  const price = () => {
    const l = props.link;
    if (!l.price) return null;
    return l.priceAt ? `${priceText(l.price)} on ${savedOn(l.priceAt)}` : priceText(l.price);
  };

  return (
    <Sheet
      label="Link"
      flush
      onClose={() => props.onClose()}
      footer={
        <div class="action-bar">
          <button type="button" class="action secondary" onClick={() => props.onEdit()}>
            <Icon name="edit" /> Edit
          </button>
          <button type="button" class="action primary" onClick={open}>
            <Icon name="open" /> Open link
          </button>
        </div>
      }
    >
      <Show when={heroUrl()}>{(u) => <img class="preview-hero" src={u()} alt="" />}</Show>
      <div class="preview-body">
        <h2 class="preview-title">{props.link.title ?? domain(props.link.url)}</h2>
        <p class="preview-domain">{domain(props.link.url)}</p>
        <dl class="facts">
          <Show when={price()}>
            {(p) => (
              <div>
                <dt>Price</dt>
                <dd>{p()}</dd>
              </div>
            )}
          </Show>
          <div>
            <dt>Potli</dt>
            <dd>{potliName() ?? ""}</dd>
          </div>
          <Show when={groupName()}>
            {(g) => (
              <div>
                <dt>Group</dt>
                <dd>{g()}</dd>
              </div>
            )}
          </Show>
          <div>
            <dt>Bought</dt>
            <dd>{props.link.done ? "Yes" : "Not yet"}</dd>
          </div>
          <Show when={props.link.note}>
            {(n) => (
              <div>
                <dt>Note</dt>
                <dd class="note">{n()}</dd>
              </div>
            )}
          </Show>
        </dl>
      </div>
    </Sheet>
  );
}
