// Each potli's open tab and selected item, for this session. Opening an
// editor or rearrange replaces the gallery, so without this every return
// would land on All and the first item.

const tabs = new Map<number, number | null>();
const selections = new Map<number, number>();

export const lastTab = (potliId: number) => tabs.get(potliId) ?? null;
export const rememberTab = (potliId: number, groupId: number | null) => tabs.set(potliId, groupId);

export const lastSelected = (potliId: number) => selections.get(potliId);
/** Also called after a save, so the new item is the one you see. */
export const rememberSelected = (potliId: number, itemId: number) => selections.set(potliId, itemId);
