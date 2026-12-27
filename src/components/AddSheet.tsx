import { backThen, go } from "../lib/nav";
import Icon from "./Icon";
import Sheet from "./Sheet";

/** What to add: a link, a photo or a text note, into the given potli and group. */
export default function AddSheet(props: { potliId: number; groupId: number | null; onClose: () => void }) {
  // Close the sheet first, so its history entry is gone before the screen opens.
  const open = (name: "new-link" | "photo" | "note") =>
    backThen(() => {
      if (name === "new-link") go({ name, potliId: props.potliId, groupId: props.groupId });
      else go({ name, potliId: props.potliId, groupId: props.groupId });
    });

  return (
    <Sheet label="Add" onClose={() => props.onClose()}>
      <h2 class="sheet-title">Add</h2>
      <ul class="add-menu">
        <li>
          <button type="button" class="add-row" onClick={() => open("new-link")}>
            <Icon name="link" />
            <span>
              Link
              <span class="add-sub">Paste it, or share it from another app</span>
            </span>
          </button>
        </li>
        <li>
          <button type="button" class="add-row" onClick={() => open("photo")}>
            <Icon name="image" />
            <span>
              Photo
              <span class="add-sub">From your gallery or camera</span>
            </span>
          </button>
        </li>
        <li>
          <button type="button" class="add-row" onClick={() => open("note")}>
            <Icon name="note" />
            <span>
              Text note
              <span class="add-sub">Lists, sizes, addresses, ideas</span>
            </span>
          </button>
        </li>
      </ul>
    </Sheet>
  );
}
