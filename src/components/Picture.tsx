import { Show, createResource } from "solid-js";
import { initial } from "../lib/format";
import { stagedUrl } from "../lib/staged";
import { thumbUrl } from "../lib/thumbs";

/**
 * What a link form will save as the picture: the one already saved, a staged
 * one (fetched or picked, not yet saved), or none (the letter tile).
 */
export type PictureChoice =
  | { kind: "saved"; linkId: number }
  | { kind: "staged"; id: number }
  | { kind: "none" };

export default function Picture(props: {
  choice: PictureChoice;
  url: string;
  class?: string;
}) {
  const [src] = createResource(
    () => props.choice,
    (c) => {
      if (c.kind === "saved") return thumbUrl(c.linkId);
      if (c.kind === "staged") return stagedUrl(c.id);
      return Promise.resolve(undefined);
    },
  );
  const url = () => (src.error ? undefined : src());

  return (
    <Show
      when={url()}
      fallback={
        <span class={`tile ${props.class ?? ""}`} aria-hidden="true">
          {initial(props.url)}
        </span>
      }
    >
      {(u) => <img class={`tile ${props.class ?? ""}`} src={u()} alt="" decoding="async" />}
    </Show>
  );
}
