// Object URLs for saved preview pictures, made once per link and reused, so
// scrolling a list does not re-read every picture from SQLite.
import { getLinkImage } from "./api";

const cache = new Map<number, Promise<string>>();

export function thumbUrl(linkId: number): Promise<string> {
  const hit = cache.get(linkId);
  if (hit) return hit;
  const url = getLinkImage(linkId).then((buf) => URL.createObjectURL(new Blob([buf])));
  // A failed read is not cached, so a later refetch can try again.
  url.catch(() => cache.delete(linkId));
  cache.set(linkId, url);
  return url;
}

/** Drop one link's picture (after a refetch) or all of them (after clearing). */
export function forgetThumbs(linkId?: number) {
  const ids = linkId === undefined ? [...cache.keys()] : [linkId];
  for (const id of ids) {
    const url = cache.get(id);
    cache.delete(id);
    url?.then(URL.revokeObjectURL, () => undefined);
  }
}
