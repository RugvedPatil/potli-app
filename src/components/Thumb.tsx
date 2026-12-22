import { Show, createResource, createSignal } from "solid-js";
import { initial } from "../lib/format";
import { thumbUrl } from "../lib/thumbs";
import type { Link } from "../lib/types";

/** Saved preview picture, or the domain's first letter when there is none. */
export default function Thumb(props: { link: Link; large?: boolean }) {
  const [broken, setBroken] = createSignal(false);
  const [src] = createResource(
    () => (props.link.hasImage ? props.link.id : false),
    (id) => thumbUrl(id),
  );
  const url = () => (src.error || broken() ? undefined : src());

  return (
    <Show
      when={url()}
      fallback={
        <span class="tile" classList={{ large: props.large }} aria-hidden="true">
          {initial(props.link.url)}
        </span>
      }
    >
      {(u) => (
        <img
          class="tile"
          classList={{ large: props.large }}
          src={u()}
          alt=""
          decoding="async"
          onError={() => setBroken(true)}
        />
      )}
    </Show>
  );
}
