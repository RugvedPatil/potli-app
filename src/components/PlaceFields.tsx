import { For, createResource } from "solid-js";
import { listGroups, listPotlis } from "../lib/api";
import { revision } from "../lib/store";

/** Potli and Group, side by side. Changing the potli clears the group. */
export default function PlaceFields(props: {
  potliId: number;
  groupId: number | null;
  onPotli: (id: number) => void;
  onGroup: (id: number | null) => void;
}) {
  const [potlis] = createResource(revision, listPotlis);
  const [groups] = createResource(
    () => ({ id: props.potliId, rev: revision() }),
    (k) => listGroups(k.id),
  );

  return (
    <div class="field-pair">
      <label class="field">
        <span>Potli</span>
        <select
          value={props.potliId}
          onChange={(e) => {
            props.onPotli(Number(e.currentTarget.value));
            // Groups belong to one potli.
            props.onGroup(null);
          }}
        >
          {/* Nothing can be saved into a locked potli. */}
          <For each={(potlis.error ? [] : (potlis() ?? [])).filter((p) => !p.locked || p.id === props.potliId)}>
            {(p) => (
              <option value={p.id} selected={p.id === props.potliId}>
                {p.name}
              </option>
            )}
          </For>
        </select>
      </label>
      <label class="field">
        <span>Group</span>
        <select
          value={props.groupId ?? ""}
          onChange={(e) => {
            const v = e.currentTarget.value;
            props.onGroup(v === "" ? null : Number(v));
          }}
        >
          <option value="" selected={props.groupId === null}>
            No group
          </option>
          <For each={groups.error ? [] : groups()}>
            {(g) => (
              <option value={g.id} selected={g.id === props.groupId}>
                {g.name}
              </option>
            )}
          </For>
        </select>
      </label>
    </div>
  );
}
