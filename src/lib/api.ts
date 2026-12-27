// The only module that talks to Rust. Screens import from here, never from
// @tauri-apps directly, so the backend can be swapped behind one file.
import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  VaultImport,
  VaultItem,
  VaultState,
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

export const vaultState = () => invoke<VaultState>("vault_state");
/** Both show the system fingerprint / screen-lock prompt; false if cancelled. */
export const vaultSetUp = () => invoke<boolean>("vault_set_up");
export const vaultUnlock = () => invoke<boolean>("vault_unlock");
export const vaultLock = () => invoke<void>("vault_lock");
export const vaultSecure = (on: boolean) => invoke<void>("vault_secure", { on });
export const vaultList = () => invoke<VaultItem[]>("vault_list");
export const vaultImport = () => invoke<VaultImport>("vault_import");
export const vaultPhoto = (id: string, kind: "thumb" | "view") =>
  invoke<ArrayBuffer>("vault_photo", { id, kind });
export const vaultExport = (id: string) => invoke<void>("vault_export", { id });
export const vaultDelete = (ids: string[]) => invoke<void>("vault_delete", { ids });
export const vaultErase = () => invoke<void>("vault_erase");
