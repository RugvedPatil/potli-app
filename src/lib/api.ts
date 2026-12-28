// The only module that talks to Rust. Screens import from here, never from
// @tauri-apps directly, so the backend can be swapped behind one file.
import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  LockState,
  UnlockResult,
  Totals,
  Group,
  Link,
  LinkUpdate,
  NewLink,
  NewPotli,
  PagePreview,
  PictureSource,
  Potli,
  PreviewStats,
  RestoreSummary,
  Section,
} from "./types";

export const INBOX_ID = 1;

export const listPotlis = () => invoke<Potli[]>("list_potlis");
export const getPotli = (id: number) => invoke<Potli>("get_potli", { id });
export const setPotliShowTotals = (id: number, show: boolean) =>
  invoke<Potli>("set_potli_show_totals", { id, show });
/** `ids` must be every group of the potli, in the new order. */
export const reorderGroups = (potliId: number, ids: number[]) =>
  invoke<void>("reorder_groups", { potliId, ids });
/** Total, Bought and Left for a gallery tab; `groupId` null is All. */
export const potliTotals = (potliId: number, groupId: number | null) =>
  invoke<Totals>("potli_totals", { potliId, groupId });
/** Android share sheet with the photo's picture and caption. */
export const sharePhoto = (id: number) => invoke<void>("share_photo", { id });
/** Puts the photo on the clipboard as a picture, for pasting into another app. */
export const copyPhoto = (id: number) => invoke<void>("copy_photo", { id });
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

/**
 * Contacts the link's site once (CLAUDE.md section 5). Fills an empty title and
 * price (only in `currency`, e.g. "INR") and saves a picture.
 */
export const fetchPreview = (id: number, currency: string) =>
  invoke<Link>("fetch_preview", { id, currency });
/** Reads a page before its link exists; pictures come back staged, not saved. */
export const previewPage = (url: string, currency: string) =>
  invoke<PagePreview>("preview_page", { url, currency });
export const getStagedPicture = (id: number) => invoke<ArrayBuffer>("staged_picture", { id });
/** Saves a staged picture to the link, or removes its picture with null. */
/** A new photo item and its staged picture, saved together. */
export const addPhoto = (input: NewLink, picture: number) =>
  invoke<Link>("add_photo", { input, picture });
export const setLinkPicture = (linkId: number, picture: number | null) =>
  invoke<Link>("set_link_picture", { linkId, picture });
/** Opens the photo picker or camera, or reads the clipboard. Null if cancelled. */
export const pickPicture = (source: PictureSource) =>
  invoke<number | null>("pick_picture", { source });
/** Raw picture bytes; rejects with "not found" when there is none. */
export const getLinkImage = (id: number) => invoke<ArrayBuffer>("get_link_image", { id });
export const previewStats = () => invoke<PreviewStats>("preview_stats");
export const missingPreviews = () => invoke<number[]>("missing_previews");
export const clearLinkImages = () => invoke<void>("clear_link_images");

export const reorderPotlis = (ids: number[]) => invoke<void>("reorder_potlis", { ids });

export const listGroups = (potliId: number) => invoke<Group[]>("list_groups", { potliId });
export const createGroup = (potliId: number, name: string, linkIds: number[]) =>
  invoke<Group>("create_group", { potliId, name, linkIds });
export const renameGroup = (id: number, name: string) =>
  invoke<Group>("rename_group", { id, name });
export const setGroupCollapsed = (id: number, collapsed: boolean) =>
  invoke<Group>("set_group_collapsed", { id, collapsed });
export const deleteGroup = (id: number) => invoke<void>("delete_group", { id });
export const moveLinks = (potliId: number, groupId: number | null, linkIds: number[]) =>
  invoke<void>("move_links", { potliId, groupId, linkIds });
export const arrangePotli = (potliId: number, sections: Section[]) =>
  invoke<void>("arrange_potli", { potliId, sections });

/** Text shared into Potli from another app, handed out once. */
export const takeSharedText = () => invoke<string | null>("take_shared_text");
export const readClipboard = () => invoke<string | null>("read_clipboard");
export const copyText = (text: string) => invoke<void>("copy_text", { text });
export const shareText = (text: string) => invoke<void>("share_text", { text });
/** The potli in the README share format; `currency` is the symbol, e.g. "₹". */
export const potliText = (potliId: number, currency: string) =>
  invoke<string>("potli_text", { potliId, currency });

/** False if the user cancelled the save dialog. */
export const exportBackup = (name: string) => invoke<boolean>("export_backup", { name });
/** Replaces everything. Null if the user cancelled the file picker. */
export const restoreBackup = () => invoke<RestoreSummary | null>("restore_backup");

/** Hands the URL to Android. The capability only allows http and https. */
export const openLink = (url: string) => openUrl(url);

export const appVersion = () => getVersion();

/** Rust errors arrive as plain strings; anything else is unexpected. */
export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return "Something went wrong";
}


// ---- Locked potlis ----

export const potliLockState = (potliId: number) => invoke<LockState>("potli_lock_state", { potliId });
/** Encrypts the whole potli; shows the fingerprint prompt when the phone has one. */
export const lockPotli = (potliId: number, passphrase: string) =>
  invoke<Potli>("lock_potli", { potliId, passphrase });
/** Fingerprint unlock. */
export const unlockPotli = (potliId: number) => invoke<UnlockResult>("unlock_potli", { potliId });
export const unlockPotliPassphrase = (potliId: number, passphrase: string) =>
  invoke<void>("unlock_potli_passphrase", { potliId, passphrase });
/** Closes one open potli, or every one with null; its key is wiped. */
export const relockPotli = (potliId: number | null) => invoke<void>("relock_potli", { potliId });
/** A touch inside an open potli: keeps it open another minute. */
export const touchLock = () => invoke<void>("touch_lock");
/** Turns the lock off: decrypts everything back in place. */
export const removePotliLock = (potliId: number) => invoke<Potli>("remove_potli_lock", { potliId });
