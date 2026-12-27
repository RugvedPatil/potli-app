import { For, createResource } from "solid-js";
import { appVersion, deleteAllData } from "../lib/api";
import { back, go } from "../lib/nav";
import { CURRENCIES, prefs, setPref, type CurrencyCode, type Theme } from "../lib/prefs";
import { run } from "../lib/store";
import ConfirmButton from "../components/ConfirmButton";
import Icon from "../components/Icon";
import Toggle from "../components/Toggle";

const THEMES: { value: Theme; label: string }[] = [
  { value: "dark", label: "Dark" },
  { value: "light", label: "Light" },
  { value: "system", label: "System" },
];

export default function Settings() {
  const [version] = createResource(appVersion);

  return (
    <main class="screen">
      <header class="top-bar">
        <button type="button" class="icon-btn" aria-label="Back" onClick={() => back()}>
          <Icon name="back" />
        </button>
      </header>

      <h1 class="display">Settings</h1>

      <section class="setting-group">
        <h2 class="setting-title">Theme</h2>
        <div class="segmented" role="radiogroup" aria-label="Theme">
          <For each={THEMES}>
            {(t) => (
              <button
                type="button"
                role="radio"
                aria-checked={prefs().theme === t.value}
                onClick={() => setPref("theme", t.value)}
              >
                {t.label}
              </button>
            )}
          </For>
        </div>
      </section>

      <ul class="settings">
        <li class="setting">
          <div>
            <span class="setting-title">Show totals</span>
            <span class="setting-sub">Spending on home and in each potli</span>
          </div>
          <Toggle
            label="Show totals"
            checked={prefs().showTotals}
            onChange={(v) => setPref("showTotals", v)}
          />
        </li>
        <li class="setting">
          <label class="setting-select">
            <span class="setting-title">Currency</span>
            <select
              value={prefs().currency}
              onChange={(e) => setPref("currency", e.currentTarget.value as CurrencyCode)}
            >
              <For each={CURRENCIES}>
                {(c) => (
                  <option value={c.code} selected={c.code === prefs().currency}>
                    {c.symbol} {c.code}
                  </option>
                )}
              </For>
            </select>
          </label>
        </li>
        <li>
          <button type="button" class="setting" onClick={() => go({ name: "previews" })}>
            <span class="setting-title">Link previews</span>
            <span class="setting-value">
              {prefs().fetchPreviews ? "On" : "Off"} <Icon name="chevron" />
            </span>
          </button>
        </li>
        <li>
          <button type="button" class="setting" onClick={() => go({ name: "backup" })}>
            <span class="setting-title">Backup and restore</span>
            <span class="setting-value">
              <Icon name="chevron" />
            </span>
          </button>
        </li>
        <li>
          <button type="button" class="setting" onClick={() => go({ name: "vault" })}>
            <span class="setting-title">Photo vault</span>
            <span class="setting-value">
              <Icon name="chevron" />
            </span>
          </button>
        </li>
        <li>
          <ConfirmButton
            class="setting danger-row"
            confirm={
              <div>
                <span class="setting-title">Tap again to delete everything</span>
                <span class="setting-sub">All potlis and links. This cannot be undone.</span>
              </div>
            }
            onConfirm={() => void run(deleteAllData)}
          >
            <div>
              <span class="setting-title">Delete all data</span>
              <span class="setting-sub">Asks you to confirm first</span>
            </div>
          </ConfirmButton>
        </li>
      </ul>

      <p class="footnote">
        Potli {version.error ? "" : (version() ?? "")}. No account, no ads, no tracking.
      </p>
    </main>
  );
}
