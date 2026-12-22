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

export interface Link {
  id: number;
  potliId: number;
  url: string;
  title: string | null;
  note: string | null;
  /** Plain decimal string, e.g. "6400" or "549.50". */
  price: string | null;
  done: boolean;
  position: number;
  createdAt: number;
  /** A preview picture is saved; load it with getLinkImage. */
  hasImage: boolean;
}

export interface NewLink {
  potliId: number;
  url: string;
  title: string | null;
  note: string | null;
  price: string | null;
}

export interface LinkUpdate {
  potliId: number;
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
