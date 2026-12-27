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
import Vault from "./screens/Vault";
import LinkEditor from "./components/LinkEditor";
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
  const potliId = () => {
    const s = screen();
    return s.name === "potli" ? s.id : undefined;
  };
  const newLink = () => {
    const s = screen();
    return s.name === "new-link" ? s : undefined;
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
        <Match when={potliId()} keyed>
          {(id) => <PotliScreen id={id} />}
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
        <Match when={screen().name === "vault"}>
          <Vault />
        </Match>
        <Match when={newLink()} keyed>
          {(s) => (
            <LinkEditor
              link={null}
              potliId={s.potliId}
              url={s.url}
              title={s.title}
              onClose={() => undefined}
            />
          )}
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
