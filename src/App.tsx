import { ErrorBoundary, Match, Show, Switch } from "solid-js";
import { screen } from "./lib/nav";
import { dismissError, error } from "./lib/store";
import Home from "./screens/Home";
import PotliScreen from "./screens/Potli";
import Search from "./screens/Search";
import Settings from "./screens/Settings";
import Previews from "./screens/Previews";
import Backup from "./screens/Backup";

export default function App() {
  const potliId = () => {
    const s = screen();
    return s.name === "potli" ? s.id : undefined;
  };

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
      </Switch>

      <Show when={error()}>
        <div class="toast" role="alert" onClick={dismissError}>
          {error()}
        </div>
      </Show>
    </ErrorBoundary>
  );
}
