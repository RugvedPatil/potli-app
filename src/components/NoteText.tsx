import { For, Match, Switch, createMemo } from "solid-js";
import { Dynamic } from "solid-js/web";
import { type Span, parseNote } from "../lib/note";

/**
 * A note's text with its Markdown subset applied (see lib/note.ts).
 * `onToggle` gets the line of a tapped checkbox; without it they are read-only.
 */
export default function NoteText(props: { text: string; onToggle?: (line: number) => void }) {
  const blocks = createMemo(() => parseNote(props.text));
  return (
    <div class="note-text">
      <For each={blocks()}>
        {(b) => (
          <Switch>
            <Match when={b.kind === "heading" && b}>
              {(h) => (
                <Dynamic component={h().level === 1 ? "h3" : "h4"} class="note-heading">
                  <Spans spans={h().spans} />
                </Dynamic>
              )}
            </Match>
            <Match when={b.kind === "para" && b}>
              {(p) => (
                <p>
                  <For each={p().lines}>
                    {(line, i) => (
                      <>
                        {i() > 0 && <br />}
                        <Spans spans={line} />
                      </>
                    )}
                  </For>
                </p>
              )}
            </Match>
            <Match when={b.kind === "bullets" && b}>
              {(l) => (
                <ul>
                  <For each={l().items}>{(item) => <li><Spans spans={item} /></li>}</For>
                </ul>
              )}
            </Match>
            <Match when={b.kind === "numbers" && b}>
              {(l) => (
                <ol start={l().start}>
                  <For each={l().items}>{(item) => <li><Spans spans={item} /></li>}</For>
                </ol>
              )}
            </Match>
            <Match when={b.kind === "checks" && b}>
              {(l) => (
                <ul class="note-checks">
                  <For each={l().items}>
                    {(item) => (
                      <li classList={{ done: item.done }}>
                        <label>
                          <input
                            type="checkbox"
                            checked={item.done}
                            disabled={!props.onToggle}
                            onChange={(e) => {
                              // The saved text decides; a failed save must not leave a tick.
                              e.currentTarget.checked = item.done;
                              props.onToggle?.(item.line);
                            }}
                          />
                          <span>
                            <Spans spans={item.spans} />
                          </span>
                        </label>
                      </li>
                    )}
                  </For>
                </ul>
              )}
            </Match>
          </Switch>
        )}
      </For>
    </div>
  );
}

function Spans(props: { spans: Span[] }) {
  return (
    <For each={props.spans}>
      {(s) => {
        if (s.code) return <code>{s.text}</code>;
        if (s.bold && s.italic) return <strong><em>{s.text}</em></strong>;
        if (s.bold) return <strong>{s.text}</strong>;
        if (s.italic) return <em>{s.text}</em>;
        return <>{s.text}</>;
      }}
    </For>
  );
}
