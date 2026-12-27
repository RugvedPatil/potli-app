// Object URLs for staged pictures (fetched or picked, not yet saved).
import { getStagedPicture } from "./api";

const cache = new Map<number, Promise<string>>();

export function stagedUrl(id: number): Promise<string> {
  const hit = cache.get(id);
  if (hit) return hit;
  const url = getStagedPicture(id).then((buf) => URL.createObjectURL(new Blob([buf])));
  url.catch(() => cache.delete(id));
  cache.set(id, url);
  return url;
}
