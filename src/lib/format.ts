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
