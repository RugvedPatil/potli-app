import { currency } from "./prefs";

/** Host without "www.", or the raw text if it will not parse. */
export function domain(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return url;
  }
}

/** Letter for the link tile, taken from the domain's first label. */
export function initial(url: string): string {
  const d = domain(url);
  const ch = d.match(/[a-z0-9]/i)?.[0];
  return ch ? ch.toUpperCase() : "•";
}

export function money(amount: number): string {
  const c = currency();
  const n = new Intl.NumberFormat(c.locale, { maximumFractionDigits: 2 }).format(amount);
  return `${c.symbol}${n}`;
}

export function priceText(price: string | null): string {
  if (price === null) return "";
  const n = Number(price);
  return Number.isFinite(n) ? money(n) : price;
}

export function savedOn(unixSeconds: number): string {
  return new Date(unixSeconds * 1000).toLocaleDateString(undefined, {
    day: "numeric",
    month: "short",
    year: "numeric",
  });
}

/** First http(s) link in shared or pasted text, if any. */
export function firstUrl(text: string): string | null {
  const m = text.match(/https?:\/\/[^\s<>"']+/i);
  if (!m) return null;
  // Sentence punctuation after a link is not part of it.
  return m[0].replace(/[.,;:!?)\]}]+$/, "");
}

/** Sum of plain-decimal prices; non-numbers count as zero. */
export function sumPrices(prices: (string | null)[]): number {
  return prices.reduce((a, p) => {
    const n = Number(p ?? 0);
    return Number.isFinite(n) ? a + n : a;
  }, 0);
}

/**
 * The words shared along with a link, used as a title until the page gives a
 * better one. Apps share "Product name https://…"; a bare link gives null.
 */
export function sharedTitle(text: string, url: string | null): string | null {
  const rest = (url ? text.replace(url, " ") : text).replace(/\s+/g, " ").trim();
  if (rest === "" || rest.length > 300 || /https?:\/\//i.test(rest)) return null;
  return rest;
}

/** How an item is named in lists: its title, else its site, "Photo" or the note's first line. */
export function itemLabel(item: { kind: "link" | "photo" | "note"; title: string | null; url: string; note: string | null }): string {
  if (item.title) return item.title;
  if (item.kind === "link") return domain(item.url);
  if (item.kind === "photo") return "Photo";
  return item.note?.split("\n").find((line) => line.trim() !== "")?.trim() ?? "Note";
}
