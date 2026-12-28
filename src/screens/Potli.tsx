import {
  For,
  Match,
  Show,
  Switch,
  createEffect,
  createMemo,
  createResource,
  createSignal,
  on,
  onCleanup,
} from "solid-js";
import {
  copyPhoto,
  copyText,
  errorMessage,
  getPotli,
  listGroups,
  listLinks,
  openLink,
  potliLockState,
  potliText,
  potliTotals,
  relockPotli,
  sharePhoto,
  touchLock,
  updateLink,
} from "../lib/api";
import { domain, initial, money, priceText, savedOn } from "../lib/format";
import { lastSelected, lastTab, rememberSelected, rememberTab } from "../lib/gallery";
import { back, go, screen } from "../lib/nav";
import { currency, prefs, setPref } from "../lib/prefs";
import { revision, run, showError, showNotice } from "../lib/store";
import { plainNote, toggleCheck } from "../lib/note";
import { forgetThumbs, thumbUrl } from "../lib/thumbs";
import type { Link } from "../lib/types";
import AddSheet from "../components/AddSheet";
import Icon from "../components/Icon";
import LinkEditor from "../components/LinkEditor";
import LockedPotli from "../components/LockedPotli";
import NoteText from "../components/NoteText";

type Open = { kind: "none" } | { kind: "edit"; link: Link } | { kind: "add" };

/** An open locked potli closes after this long without a touch. */
const IDLE_MS = 60_000;
/** How often a touch is passed on to Kotlin's own idle clock. */
const TOUCH_EVERY_MS = 15_000;

/** A sideways drag this long (px) moves to the next or previous item. */
const SWIPE = 60;

const reducedMotion = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

/**
 * The gallery: a strip of thumbnails on the left, the selected item on the
 * right. The item at the top of the strip is the selected one.
 */
export default function PotliScreen(props: { id: number; itemId?: number }) {
  const key = () => ({ id: props.id, rev: revision() });
  const [potli] = createResource(key, (k) => getPotli(k.id));
  // Bumped when this potli opens or relocks, to ask Kotlin again.
  const [lockRev, setLockRev] = createSignal(0);
  const [lockState] = createResource(
    () => ({ id: props.id, rev: revision(), l: lockRev() }),
    (k) => potliLockState(k.id),
  );
  const locked = () => potli.state === "ready" && !potli.error && potli().locked;
  // A locked potli's items can only be read while it is open.
  const readable = () => {
    if (potli.state !== "ready" || potli.error) return false;
    if (!potli().locked) return true;
    return lockState.state === "ready" && !lockState.error && lockState().open;
  };
  const readKey = () => (readable() ? { id: props.id, rev: revision(), l: lockRev() } : false);
  const [links] = createResource(readKey, (k) => listLinks(k.id));
  const [groups] = createResource(readKey, (k) => listGroups(k.id));
  const [tab, setTab] = createSignal<number | null>(lastTab(props.id));
  const [totals] = createResource(
    () => (locked() ? false : { id: props.id, tab: tab(), rev: revision() }),
    (k) => potliTotals(k.id, k.tab),
  );
  const [selectedId, setSelectedId] = createSignal<number | null>(
    props.itemId ?? lastSelected(props.id) ?? null,
  );
  createEffect(() => rememberTab(props.id, tab()));
  createEffect(() => {
    const id = selectedId();
    if (id !== null) rememberSelected(props.id, id);
  });
  const [open, setOpen] = createSignal<Open>({ kind: "none" });

  // Guarded reads: an errored resource throws when called, and this screen
  // briefly outlives its potli when it is deleted.
  const p = () => (potli.error ? undefined : potli());
  const allLinks = () => (links.error ? [] : (links() ?? []));
  const allGroups = () => (groups.error ? [] : (groups() ?? []));
  const sums = () => (totals.error ? undefined : totals());
  const close = () => setOpen({ kind: "none" });

  // Same order as share text and rearrange: ungrouped first, then each group.
  const items = createMemo<Link[]>(() => {
    const all = allLinks();
    const t = tab();
    if (t !== null) return all.filter((l) => l.groupId === t);
    return [
      ...all.filter((l) => l.groupId === null),
      ...allGroups().flatMap((g) => all.filter((l) => l.groupId === g.id)),
    ];
  });
  const index = () => Math.max(0, items().findIndex((l) => l.id === selectedId()));
  const selected = () => items()[index()];

  // A deleted tab group falls back to All.
  createEffect(() => {
    const t = tab();
    if (t !== null && groups.state === "ready" && !allGroups().some((g) => g.id === t)) setTab(null);
  });

  // ---- Strip: the item scrolled to the left edge is the selected one ----
  let strip: HTMLOListElement | undefined;
  let spacer: HTMLLIElement | undefined;
  let fromScroll = false;

  const col = () => {
    const tiles = strip?.querySelectorAll<HTMLElement>("[data-tile]");
    if (!tiles || tiles.length === 0) return 75;
    return tiles.length > 1 ? tiles[1].offsetLeft - tiles[0].offsetLeft : tiles[0].offsetWidth;
  };

  // Room after the last tile, so it too can scroll to the left edge.
  const fitSpacer = () => {
    if (strip && spacer) spacer.style.width = `${Math.max(0, strip.clientWidth - col())}px`;
  };

  const scrollTo = (i: number) => {
    strip?.scrollTo({ left: i * col(), behavior: reducedMotion() ? "auto" : "smooth" });
  };

  let settle: ReturnType<typeof setTimeout> | undefined;
  const onScroll = () => {
    clearTimeout(settle);
    settle = setTimeout(() => {
      if (!strip) return;
      const i = Math.min(items().length - 1, Math.round(strip.scrollLeft / col()));
      const item = items()[i];
      if (item && item.id !== selectedId()) {
        fromScroll = true;
        setSelectedId(item.id);
      }
    }, 90);
  };

  const select = (i: number) => {
    const item = items()[i];
    if (!item) return;
    setSelectedId(item.id);
  };

  // Tap, swipe, tab change, a refreshed list or the strip coming back: bring
  // the selection to the left edge.
  createEffect(
    on([index, () => items().length, () => prefs().showStrip], ([i]) => {
      queueMicrotask(fitSpacer);
      if (fromScroll) {
        fromScroll = false;
        return;
      }
      queueMicrotask(() => scrollTo(i));
    }),
  );

  // Observed when the strip appears: a locked potli shows it only once open,
  // and the arrow can hide and show it.
  const observer = new ResizeObserver(fitSpacer);
  onCleanup(() => observer.disconnect());
  onCleanup(() => clearTimeout(settle));

  const pickTab = (groupId: number | null) => {
    setTab(groupId);
    // Keep the item if it is in the new tab; otherwise start at the top.
    const keep = items().some((l) => l.id === selectedId());
    if (!keep) setSelectedId(items()[0]?.id ?? null);
  };

  // ---- Preview: swipe sideways to move through the items ----
  // Touch events, not pointer events: the WebView cancels a pointer as soon
  // as it starts any scroll inside the pane, so the swipe never ended.
  const [dragX, setDragX] = createSignal(0);
  let startX = 0;
  let startY = 0;
  let tracking = false;

  const touchStart = (e: TouchEvent) => {
    if (e.touches.length !== 1) {
      tracking = false;
      return;
    }
    tracking = true;
    startX = e.touches[0].clientX;
    startY = e.touches[0].clientY;
  };
  const touchMove = (e: TouchEvent) => {
    if (!tracking) return;
    const dx = e.touches[0].clientX - startX;
    // Mostly vertical: the details are scrolling, not swiping.
    if (Math.abs(e.touches[0].clientY - startY) > Math.abs(dx)) return;
    if (!reducedMotion()) setDragX(dx * 0.35);
  };
  const touchEnd = (e: TouchEvent) => {
    if (!tracking) return;
    tracking = false;
    setDragX(0);
    const t = e.changedTouches[0];
    const dx = t.clientX - startX;
    const dy = t.clientY - startY;
    if (Math.abs(dx) < SWIPE || Math.abs(dx) < Math.abs(dy) * 1.5) return;
    select(index() + (dx < 0 ? 1 : -1));
  };

  // ---- Lock: closes after a minute idle, in the background, or on leaving ----
  const relock = () => {
    if (!locked()) return;
    void relockPotli(props.id).catch((e: unknown) => showError(errorMessage(e)));
    // Decrypted pictures go from memory with it.
    forgetThumbs();
    setLockRev((n) => n + 1);
  };
  let idleTimer: ReturnType<typeof setTimeout> | undefined;
  let lastTouch = 0;
  const touched = () => {
    if (!locked() || !readable()) return;
    clearTimeout(idleTimer);
    idleTimer = setTimeout(relock, IDLE_MS);
    // Kotlin keeps its own minute; tell it now and then, not on every touch.
    const now = Date.now();
    if (now - lastTouch > TOUCH_EVERY_MS) {
      lastTouch = now;
      void touchLock().catch(() => setLockRev((n) => n + 1));
    }
  };
  createEffect(on(readable, (r) => r && locked() && touched()));
  const onHidden = () => document.visibilityState === "hidden" && relock();
  document.addEventListener("visibilitychange", onHidden);
  onCleanup(() => {
    clearTimeout(idleTimer);
    document.removeEventListener("visibilitychange", onHidden);
    // Leaving the potli closes it, except for its own settings screens.
    const next = screen();
    const own =
      (next.name === "potli-settings" || next.name === "lock-potli" || next.name === "groups") &&
      next.potliId === props.id;
    if (!own) relock();
  });
  // Kotlin closed it first (its own idle minute): show the lock again.
  createEffect(() => {
    if (locked() && links.error) setLockRev((n) => n + 1);
  });

  // ---- Actions ----
  const shareAsText = async () => {
    const text = await run(() => potliText(props.id, currency().symbol));
    if (text === undefined) return;
    const ok = await run(() => copyText(text));
    if (ok !== undefined) showNotice("Copied as a numbered list");
  };

  const edit = (l: Link) => {
    if (l.kind === "link") setOpen({ kind: "edit", link: l });
    else go({ name: l.kind, potliId: l.potliId, groupId: l.groupId, item: l });
  };

  return (
    <>
      <main class="gallery" onPointerDown={touched} onKeyDown={touched}>
        <header class="gallery-head">
          <button type="button" class="icon-btn" aria-label="Back" onClick={() => back()}>
            <Icon name="back" />
          </button>
          <h1 class="gallery-title">{p()?.name ?? ""}</h1>
          <Show when={!locked()}>
            <button
              type="button"
              class="icon-btn"
              aria-label="Rearrange"
              disabled={!p()}
              onClick={() => go({ name: "rearrange", potliId: props.id })}
            >
              <Icon name="sort" />
            </button>
          </Show>
          <button
            type="button"
            class="icon-btn"
            aria-label="Potli settings"
            disabled={!p() || (locked() && !readable())}
            onClick={() => go({ name: "potli-settings", potliId: props.id })}
          >
            <Icon name="more" />
          </button>
        </header>

        <Show when={prefs().showTotals && p()?.showTotals && !locked() && sums()}>
          {(t) => (
            <dl class="gallery-sums">
              <div>
                <dt>Total</dt>
                <dd>{money(t().total)}</dd>
              </div>
              <div>
                <dt>Bought</dt>
                <dd>{money(t().bought)}</dd>
              </div>
              <div>
                <dt>Left</dt>
                <dd>{money(t().left)}</dd>
              </div>
            </dl>
          )}
        </Show>

        <Show
          when={!locked() || readable()}
          fallback={
            <LockedPotli
              potliId={props.id}
              name={p()?.name ?? ""}
              fingerprint={lockState.state === "ready" && !lockState.error && lockState().fingerprint}
              onOpen={() => setLockRev((n) => n + 1)}
            />
          }
        >
        <nav class="gallery-tabs" aria-label="Groups">
          <button
            type="button"
            class="gallery-tab"
            aria-pressed={tab() === null}
            onClick={() => pickTab(null)}
          >
            All
          </button>
          <For each={allGroups()}>
            {(g) => (
              <button
                type="button"
                class="gallery-tab"
                aria-pressed={tab() === g.id}
                onClick={() => pickTab(g.id)}
              >
                {g.name}
              </button>
            )}
          </For>
        </nav>

        <div class="gallery-body" classList={{ "strip-hidden": !prefs().showStrip }}>
          <section
            class="gallery-preview"
            style={{ transform: dragX() ? `translateX(${dragX()}px)` : undefined }}
            onTouchStart={touchStart}
            onTouchMove={touchMove}
            onTouchEnd={touchEnd}
            onTouchCancel={() => {
              tracking = false;
              setDragX(0);
            }}
          >
            <Show
              when={selected()}
              keyed
              fallback={
                <p class="empty">
                  {links.error ? `Could not load: ${String(links.error)}` : "Nothing here yet. Add something to start."}
                </p>
              }
            >
              {(l) => <Preview link={l} readOnly={locked()} onEdit={() => edit(l)} />}
            </Show>
          </section>

          <div class="gallery-strip-wrap" classList={{ hidden: !prefs().showStrip }}>
            <button
              type="button"
              class="strip-toggle"
              aria-label={prefs().showStrip ? "Hide thumbnails" : "Show thumbnails"}
              aria-expanded={prefs().showStrip}
              onClick={() => setPref("showStrip", !prefs().showStrip)}
            >
              <Icon name={prefs().showStrip ? "down" : "up"} size={20} />
            </button>
            <Show when={prefs().showStrip}>
              <ol
                class="gallery-strip"
                ref={(el) => {
                  strip = el;
                  observer.observe(el);
                }}
                onScroll={onScroll}
                aria-label="Items"
              >
                <For each={items()}>
                  {(l, i) => (
                    <li data-tile>
                      <button
                        type="button"
                        class="gallery-tile"
                        classList={{ selected: l.id === selected()?.id, bought: l.done }}
                        aria-label={l.title ?? (l.kind === "link" ? domain(l.url) : l.kind)}
                        aria-current={l.id === selected()?.id}
                        onClick={() => select(i())}
                      >
                        <TileFace link={l} />
                      </button>
                    </li>
                  )}
                </For>
                <li class="gallery-spacer" ref={spacer} aria-hidden="true" />
              </ol>
            </Show>
          </div>
        </div>

        <Show when={!locked()}>
        <nav class="action-bar gallery-bar">
          <button
            type="button"
            class="action secondary"
            disabled={allLinks().every((l) => l.kind !== "link")}
            onClick={() => void shareAsText()}
          >
            <Icon name="share" /> Share
          </button>
          <button
            type="button"
            class="action primary"
            onClick={() => setOpen({ kind: "add" })}
          >
            <Icon name="plus" /> Add
          </button>
        </nav>
        </Show>
        </Show>
      </main>

      <Show when={(() => { const o = open(); return o.kind === "edit" ? o.link : undefined; })()}>
        {(l) => <LinkEditor link={l()} potliId={l().potliId} onClose={close} />}
      </Show>

      <Show when={open().kind === "add"}>
        <AddSheet potliId={props.id} groupId={tab()} onClose={close} />
      </Show>

    </>
  );
}

/** Picture for a tile or the preview; undefined while loading or if none. */
function usePicture(link: () => Link) {
  const [src] = createResource(
    () => (link().hasImage ? link().id : false),
    (id) => thumbUrl(id),
  );
  return () => (src.state === "ready" ? src() : undefined);
}

function TileFace(props: { link: Link }) {
  const picture = usePicture(() => props.link);
  return (
    <>
      <Face link={props.link} picture={picture()} />
      <Show when={props.link.kind === "link"}>
        <span class="tile-badge" aria-hidden="true">
          <Icon name="link" size={16} />
        </span>
      </Show>
    </>
  );
}

function Face(props: { link: Link; picture: string | undefined }) {
  return (
    <Switch>
      <Match when={props.link.kind === "note"}>
        <span class="tile-note">{props.link.title ?? plainNote(props.link.note ?? "")}</span>
      </Match>
      <Match when={props.picture}>
        {(src) => <img class="tile-pic" src={src()} alt="" decoding="async" />}
      </Match>
      <Match when={true}>
        <span class="tile-letter">{initial(props.link.url)}</span>
      </Match>
    </Switch>
  );
}

/**
 * `readOnly`: a locked potli's items can't be changed, so no Edit and no
 * ticking. Copy and Share stay: the lock keeps the data encrypted on the
 * phone, it does not stop the user taking an item out on purpose.
 */
function Preview(props: { link: Link; readOnly: boolean; onEdit: () => void }) {
  return (
    <Switch>
      <Match when={props.link.kind === "note"}>
        <NotePreview link={props.link} readOnly={props.readOnly} onEdit={props.onEdit} />
      </Match>
      <Match when={props.link.kind === "photo"}>
        <PhotoPreview link={props.link} readOnly={props.readOnly} onEdit={props.onEdit} />
      </Match>
      <Match when={true}>
        <LinkPreview link={props.link} readOnly={props.readOnly} onEdit={props.onEdit} />
      </Match>
    </Switch>
  );
}

/** The buttons floating at the top right of the preview. */
function Floating(props: {
  readOnly: boolean;
  onEdit: () => void;
  onCopy: () => void;
  copyLabel: string;
  onShare?: () => void;
}) {
  return (
    <div class="preview-float">
      <Show when={!props.readOnly}>
        <button type="button" class="float-btn" aria-label="Edit" onClick={() => props.onEdit()}>
          <Icon name="edit" size={20} />
        </button>
      </Show>
      <button type="button" class="float-btn" aria-label={props.copyLabel} onClick={() => props.onCopy()}>
        <Icon name="copy" size={20} />
      </button>
      <Show when={props.onShare}>
        {(share) => (
          <button type="button" class="float-btn" aria-label="Share" onClick={() => share()()}>
            <Icon name="share" size={20} />
          </button>
        )}
      </Show>
    </div>
  );
}

const copied = async (text: string, notice: string) => {
  if ((await run(() => copyText(text))) !== undefined) showNotice(notice);
};

function LinkPreview(props: { link: Link; readOnly: boolean; onEdit: () => void }) {
  const picture = usePicture(() => props.link);
  const open = () => void openLink(props.link.url).catch((e: unknown) => showError(errorMessage(e)));
  return (
    <>
      <div class="preview-scroll">
        <div class="preview-picture">
          <Show when={picture()} fallback={<span class="preview-letter">{initial(props.link.url)}</span>}>
            {(src) => <img src={src()} alt="" />}
          </Show>
        </div>
        <div class="preview-details">
          <h2 class="preview-name">{props.link.title ?? domain(props.link.url)}</h2>
          <p class="preview-site">{domain(props.link.url)}</p>
          <div class="preview-buy">
            <div>
              <Show when={props.link.price}>
                {(price) => (
                  <>
                    <p class="preview-price">{priceText(price())}</p>
                    <Show when={props.link.priceAt}>
                      {(at) => <p class="preview-when">Price on {savedOn(at())}</p>}
                    </Show>
                  </>
                )}
              </Show>
            </div>
            <button type="button" class="preview-btn primary" onClick={open}>
              <Icon name="open" size={20} /> Open link
            </button>
          </div>
          <Show when={props.link.note}>{(n) => <p class="preview-note">{n()}</p>}</Show>
        </div>
      </div>
      <Floating
        readOnly={props.readOnly}
        onEdit={props.onEdit}
        copyLabel="Copy link"
        onCopy={() => void copied(props.link.url, "Link copied")}
      />
    </>
  );
}

function PhotoPreview(props: { link: Link; readOnly: boolean; onEdit: () => void }) {
  const picture = usePicture(() => props.link);
  const share = () => void run(() => sharePhoto(props.link.id));
  const copy = async () => {
    const ok = await run(async () => {
      await copyPhoto(props.link.id);
      return true;
    });
    if (ok) showNotice("Photo copied");
  };
  return (
    <>
      <div class="preview-photo">
        <Show when={picture()}>{(src) => <img src={src()} alt={props.link.title ?? ""} />}</Show>
      </div>
      <div class="preview-details compact">
        <Show when={props.link.title}>{(t) => <h2 class="preview-caption">{t()}</h2>}</Show>
        <p class="preview-site">{savedOn(props.link.createdAt)}</p>
        <Show when={props.link.price}>{(price) => <p class="preview-price">{priceText(price())}</p>}</Show>
      </div>
      <Floating
        readOnly={props.readOnly}
        onEdit={props.onEdit}
        copyLabel="Copy photo"
        onCopy={() => void copy()}
        onShare={share}
      />
    </>
  );
}

function NotePreview(props: { link: Link; readOnly: boolean; onEdit: () => void }) {
  const text = () => [props.link.title, props.link.note].filter(Boolean).join("\n\n");
  // Ticking a box rewrites that one line of the note and saves it.
  const toggle = (line: number) => {
    const l = props.link;
    const note = toggleCheck(l.note ?? "", line);
    if (note === l.note) return;
    void run(() =>
      updateLink(l.id, {
        potliId: l.potliId,
        groupId: l.groupId,
        url: l.url,
        title: l.title,
        note,
        price: l.price,
        done: l.done,
      }),
    );
  };
  return (
    <>
      <div class="preview-scroll preview-note-body">
        <Show when={props.link.title}>{(t) => <h2 class="note-title">{t()}</h2>}</Show>
        <Show when={props.link.note}>
          {(n) => <NoteText text={n()} onToggle={props.readOnly ? undefined : toggle} />}
        </Show>
      </div>
      <Floating
        readOnly={props.readOnly}
        onEdit={props.onEdit}
        copyLabel="Copy note"
        onCopy={() => void copied(text(), "Copied")}
      />
    </>
  );
}
