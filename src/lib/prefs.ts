// Display preferences live in WebView localStorage: they are UI-only, not
// user data, so they stay out of SQLite and out of backups.
import { createSignal } from "solid-js";

export type Theme = "dark" | "light" | "system";

export const CURRENCIES = [
  { code: "INR", symbol: "₹", locale: "en-IN" },
  { code: "USD", symbol: "$", locale: "en-US" },
  { code: "EUR", symbol: "€", locale: "en-IE" },
  { code: "GBP", symbol: "£", locale: "en-GB" },
] as const;

export type CurrencyCode = (typeof CURRENCIES)[number]["code"];

export interface Prefs {
  theme: Theme;
  showTotals: boolean;
  currency: CurrencyCode;
  /** Off by default: fetching contacts the link's site (CLAUDE.md section 5). */
  fetchPreviews: boolean;
  backupPictures: boolean;
  /** The gallery's thumbnail strip, shown or hidden with its arrow. */
  showStrip: boolean;
}

const KEY = "potli.prefs.v1";
const DEFAULTS: Prefs = {
  theme: "system",
  showTotals: true,
  currency: "INR",
  fetchPreviews: false,
  backupPictures: false,
  showStrip: true,
};

function load(): Prefs {
  try {
    const raw: unknown = JSON.parse(localStorage.getItem(KEY) ?? "null");
    if (typeof raw !== "object" || raw === null) return DEFAULTS;
    const r = raw as Record<string, unknown>;
    return {
      theme: r.theme === "dark" || r.theme === "light" || r.theme === "system" ? r.theme : DEFAULTS.theme,
      showTotals: typeof r.showTotals === "boolean" ? r.showTotals : DEFAULTS.showTotals,
      currency: CURRENCIES.some((c) => c.code === r.currency)
        ? (r.currency as CurrencyCode)
        : DEFAULTS.currency,
      fetchPreviews: r.fetchPreviews === true,
      backupPictures: r.backupPictures === true,
      showStrip: r.showStrip !== false,
    };
  } catch {
    // Corrupt prefs are not worth an error screen; fall back to defaults.
    return DEFAULTS;
  }
}

const [prefs, setPrefs] = createSignal<Prefs>(load());
export { prefs };

export function setPref<K extends keyof Prefs>(key: K, value: Prefs[K]) {
  const next = { ...prefs(), [key]: value };
  setPrefs(next);
  localStorage.setItem(KEY, JSON.stringify(next));
  if (key === "theme") applyTheme();
}

export function applyTheme() {
  const t = prefs().theme;
  if (t === "system") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = t;
}

export function currency() {
  const code = prefs().currency;
  return CURRENCIES.find((c) => c.code === code) ?? CURRENCIES[0];
}
