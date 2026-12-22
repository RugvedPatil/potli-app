// The only module that talks to Rust. Screens import from here, never from
// @tauri-apps directly, so the backend can be swapped behind one file.
import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { Link, LinkUpdate, NewLink, NewPotli, Potli, PreviewStats } from "./types";

export const INBOX_ID = 1;

export const listPotlis = () => invoke<Potli[]>("list_potlis");
export const getPotli = (id: number) => invoke<Potli>("get_potli", { id });
export const createPotli = (input: NewPotli) => invoke<Potli>("create_potli", { input });
export const renamePotli = (id: number, name: string) =>
  invoke<Potli>("rename_potli", { id, name });
export const deletePotli = (id: number) => invoke<void>("delete_potli", { id });
export const deleteAllData = () => invoke<void>("delete_all_data");

export const listLinks = (potliId: number) => invoke<Link[]>("list_links", { potliId });
export const addLink = (input: NewLink) => invoke<Link>("add_link", { input });
export const updateLink = (id: number, input: LinkUpdate) =>
  invoke<Link>("update_link", { id, input });
export const setLinkDone = (id: number, done: boolean) =>
  invoke<Link>("set_link_done", { id, done });
export const deleteLink = (id: number) => invoke<void>("delete_link", { id });
export const searchLinks = (query: string) => invoke<Link[]>("search_links", { query });

/** Contacts the link's site once (CLAUDE.md section 5). Fills an empty title, saves a picture. */
export const fetchPreview = (id: number) => invoke<Link>("fetch_preview", { id });
/** Raw picture bytes; rejects with "not found" when there is none. */
export const getLinkImage = (id: number) => invoke<ArrayBuffer>("get_link_image", { id });
export const previewStats = () => invoke<PreviewStats>("preview_stats");
export const missingPreviews = () => invoke<number[]>("missing_previews");
export const clearLinkImages = () => invoke<void>("clear_link_images");

/** Hands the URL to Android. The capability only allows http and https. */
export const openLink = (url: string) => openUrl(url);

export const appVersion = () => getVersion();

/** Rust errors arrive as plain strings; anything else is unexpected. */
export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return "Something went wrong";
}
