import { ErrorBoundary, Match, Show, Switch, onCleanup, onMount } from "solid-js";
import { INBOX_ID, takeSharedText } from "./lib/api";
import { firstUrl, sharedTitle } from "./lib/format";
import { go, screen } from "./lib/nav";
import { dismissError, error, notice } from "./lib/store";
import Home from "./screens/Home";
import PotliScreen from "./screens/Potli";
import Search from "./screens/Search";
import Settings from "./screens/Settings";
import Previews from "./screens/Previews";
import Backup from "./screens/Backup";
import LockPotli from "./screens/LockPotli";
import LinkEditor from "./components/LinkEditor";
import NoteEditor from "./screens/NoteEditor";
import PhotoEditor from "./screens/PhotoEditor";
import PotliSettings from "./screens/PotliSettings";
import Groups from "./screens/Groups";
import { RearrangePotli, RearrangePotlis } from "./screens/Rearrange";

/**
 * Share → Potli: Android holds the shared text until asked. Asked on start
 * and whenever Potli comes back to the front, which is when a share lands.
 */
async function checkShared() {
  let text: string | null;
  try {
    text = await takeSharedText();
  } catch {
    // Only fails off Android (browser dev server); nothing was shared there.
    return;
  }
  if (!text) return;
  const url = firstUrl(text);
  go({
    name: "new-link",
    potliId: INBOX_ID,
    url: url ?? text.trim(),
    title: sharedTitle(text, url) ?? undefined,
  });
}

export default function App() {
  const potli = () => {
    const s = screen();
    return s.name === "potli" ? s : undefined;
  };
  const newLink = () => {
    const s = screen();
    return s.name === "new-link" ? s : undefined;
  };
  const photo = () => {
    const s = screen();
    return s.name === "photo" ? s : undefined;
  };
  const note = () => {
    const s = screen();
    return s.name === "note" ? s : undefined;
  };
  const potliSettings = () => {
    const s = screen();
    return s.name === "potli-settings" ? s.potliId : undefined;
  };
  const lockScreen = () => {
    const s = screen();
    return s.name === "lock-potli" ? s.potliId : undefined;
  };
  const groupsOf = () => {
    const s = screen();
    return s.name === "groups" ? s.potliId : undefined;
  };
  const rearrange = () => {
    const s = screen();
    return s.name === "rearrange" ? s.potliId : undefined;
  };

  onMount(() => {
    void checkShared();
    const onVisible = () => document.visibilityState === "visible" && void checkShared();
    document.addEventListener("visibilitychange", onVisible);
    onCleanup(() => document.removeEventListener("visibilitychange", onVisible));
  });

  return (
    <ErrorBoundary
      fallback={(err: unknown, reset) => (
        <main class="screen">
          <h1 class="display">Something broke</h1>
          <p class="inline-error">{String(err)}</p>
          <button type="button" class="block-btn" onClick={reset}>
            Try again
          </button>
        </main>
      )}
    >
      <Switch>
        <Match when={screen().name === "home"}>
          <Home />
        </Match>
        <Match when={potli()} keyed>
          {(s) => <PotliScreen id={s.id} itemId={s.itemId} />}
        </Match>
        <Match when={screen().name === "search"}>
          <Search />
        </Match>
        <Match when={screen().name === "settings"}>
          <Settings />
        </Match>
        <Match when={screen().name === "previews"}>
          <Previews />
        </Match>
        <Match when={screen().name === "backup"}>
          <Backup />
        </Match>
        <Match when={lockScreen()} keyed>
          {(id) => <LockPotli potliId={id} />}
        </Match>
        <Match when={newLink()} keyed>
          {(s) => (
            <LinkEditor
              link={null}
              potliId={s.potliId}
              groupId={s.groupId}
              url={s.url}
              title={s.title}
              onClose={() => undefined}
            />
          )}
        </Match>
        <Match when={photo()} keyed>
          {(s) => <PhotoEditor potliId={s.potliId} groupId={s.groupId} item={s.item} />}
        </Match>
        <Match when={note()} keyed>
          {(s) => <NoteEditor potliId={s.potliId} groupId={s.groupId} item={s.item} />}
        </Match>
        <Match when={potliSettings()} keyed>
          {(id) => <PotliSettings potliId={id} />}
        </Match>
        <Match when={groupsOf()} keyed>
          {(id) => <Groups potliId={id} />}
        </Match>
        <Match when={rearrange()} keyed>
          {(id) => <RearrangePotli potliId={id} />}
        </Match>
        <Match when={screen().name === "rearrange-potlis"}>
          <RearrangePotlis />
        </Match>
      </Switch>

      <Show when={notice() && !error()}>
        <div class="toast notice" role="status">
          {notice()}
        </div>
      </Show>

      <Show when={error()}>
        <div class="toast" role="alert" onClick={dismissError}>
          {error()}
        </div>
      </Show>
    </ErrorBoundary>
  );
}
