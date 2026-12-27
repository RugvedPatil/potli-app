import { Show, createResource, createSignal, onCleanup } from "solid-js";
import { clearLinkImages, errorMessage, fetchPreview, missingPreviews, previewStats } from "../lib/api";
import { back } from "../lib/nav";
import { currency, prefs, setPref } from "../lib/prefs";
import { revision, run, showError } from "../lib/store";
import { forgetThumbs } from "../lib/thumbs";
import DeleteButton from "../components/DeleteButton";
import Icon from "../components/Icon";
import Toggle from "../components/Toggle";

function size(bytes: number): string {
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export default function Previews() {
  const [stats, { refetch: refetchStats }] = createResource(revision, previewStats);
  const [progress, setProgress] = createSignal<{ done: number; total: number } | null>(null);
  // Leaving the page stops a bulk fetch after the current link.
  let stopped = false;
  onCleanup(() => {
    stopped = true;
  });

  const s = () => (stats.error ? undefined : stats());

  const fetchMissing = async () => {
    if (progress()) return;
    const ids = await run(missingPreviews);
    if (!ids || ids.length === 0) return;
    let failed = 0;
    setProgress({ done: 0, total: ids.length });
    // One at a time: gentle on the sites contacted and on the phone's data.
    for (const [i, id] of ids.entries()) {
      if (stopped) break;
      try {
        await fetchPreview(id, currency().code);
        forgetThumbs(id);
      } catch {
        failed += 1;
      }
      setProgress({ done: i + 1, total: ids.length });
      // Counts move as each picture lands, not only at the end.
      void refetchStats();
    }
    setProgress(null);
    // One revision bump at the end refreshes lists elsewhere in the app.
    await run(previewStats);
    if (failed > 0 && !stopped) showError(`${failed} of ${ids.length} previews could not be fetched`);
  };

  const clear = () =>
    void run(async () => {
      await clearLinkImages();
      forgetThumbs();
    }).catch((e: unknown) => showError(errorMessage(e)));

  return (
    <main class="screen">
      <header class="top-bar">
        <button type="button" class="icon-btn" aria-label="Back" onClick={() => back()}>
          <Icon name="back" />
        </button>
      </header>

      <h1 class="display">Link previews</h1>
      <hr class="rule" />

      <ul class="settings">
        <li class="setting">
          <div>
            <span class="setting-title">Fetch previews</span>
            <span class="setting-sub">Gets the title, price and picture</span>
          </div>
          <Toggle
            label="Fetch previews"
            checked={prefs().fetchPreviews}
            onChange={(v) => setPref("fetchPreviews", v)}
          />
        </li>
        <li>
          <button
            type="button"
            class="setting"
            disabled={progress() !== null || (s()?.missing ?? 0) === 0}
            onClick={() => void fetchMissing()}
          >
            <div>
              <span class="setting-title">Fetch missing previews</span>
              <span class="setting-sub">
                <Show
                  when={progress()}
                  fallback={
                    s()?.missing === 1
                      ? "1 link has no picture"
                      : `${s()?.missing ?? 0} links have no picture`
                  }
                >
                  {(p) => `Fetching ${p().done} of ${p().total}… ${s()?.missing ?? 0} still without a picture`}
                </Show>
              </span>
            </div>
          </button>
        </li>
        <li>
          <Show
            when={(s()?.bytes ?? 0) > 0}
            fallback={
              <div class="setting">
                <div>
                  <span class="setting-title">Clear saved pictures</span>
                  <span class="setting-sub">No pictures saved</span>
                </div>
              </div>
            }
          >
            <DeleteButton class="setting" onDelete={clear}>
              <div>
                <span class="setting-title">Clear saved pictures</span>
                <span class="setting-sub">{size(s()?.bytes ?? 0)} on this phone</span>
              </div>
            </DeleteButton>
          </Show>
        </li>
      </ul>

      <p class="footnote">
        Potli contacts the website once, when you add a link. That website can see your IP
        address. Prices are taken only when the page uses your currency. Pictures stay on this
        phone and work offline.
      </p>
    </main>
  );
}
