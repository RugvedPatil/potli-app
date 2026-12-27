// Mirrors potli-core/src/models.rs. Keep the two in step.

export interface Potli {
  id: number;
  name: string;
  emoji: string | null;
  color: string | null;
  position: number;
  createdAt: number;
  linkCount: number;
  /** Sum of prices in this potli, and of those marked done. */
  total: number;
  bought: number;
}

export interface NewPotli {
  name: string;
  emoji: string | null;
  color: string | null;
}

/** What an item in a potli is; fixed when it is made. */
export type Kind = "link" | "photo" | "note";

export interface Link {
  id: number;
  potliId: number;
  kind: Kind;
  /** Empty for photos and notes. A photo's caption is `title`, a note's text `note`. */
  url: string;
  title: string | null;
  note: string | null;
  /** Plain decimal string, e.g. "6400" or "549.50". */
  price: string | null;
  done: boolean;
  position: number;
  createdAt: number;
  groupId: number | null;
  /** Unix seconds when the price was set. */
  priceAt: number | null;
  /** A preview picture is saved; load it with getLinkImage. */
  hasImage: boolean;
}

export interface NewLink {
  potliId: number;
  /** Left out, the item is a link. */
  kind?: Kind;
  groupId: number | null;
  url: string;
  title: string | null;
  note: string | null;
  price: string | null;
}

export interface LinkUpdate {
  potliId: number;
  /** Must belong to potliId. */
  groupId: number | null;
  url: string;
  title: string | null;
  note: string | null;
  price: string | null;
  done: boolean;
}

export interface PreviewStats {
  /** Links with no saved picture. */
  missing: number;
  /** Total bytes of saved pictures. */
  bytes: number;
}

export interface Group {
  id: number;
  potliId: number;
  name: string;
  position: number;
  collapsed: boolean;
  createdAt: number;
}

/** One block of a potli in order; groupId null is the part above every group. */
export interface Section {
  groupId: number | null;
  linkIds: number[];
}

export interface PagePreview {
  title: string | null;
  /** Only when the page's currency is the user's. */
  price: string | null;
  /** Staged picture ids, best first. */
  pictures: number[];
}

export interface RestoreSummary {
  potlis: number;
  links: number;
}

export type PictureSource = "gallery" | "camera" | "clipboard";

/** Facts about one vault photo; the photo itself stays encrypted in Kotlin. */
export interface VaultItem {
  id: string;
  mime: string;
  bytes: number;
  width: number;
  height: number;
  addedAt: number;
}

export interface VaultState {
  /** Android 11 or newer. */
  supported: boolean;
  /** The phone has a screen lock; the vault key needs one. */
  deviceSecure: boolean;
  setUp: boolean;
  unlocked: boolean;
}

export interface VaultImport {
  added: number;
  failed: number;
  deleted: number;
  kept: number;
}
