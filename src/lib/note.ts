// A small Markdown subset for text notes. Parsing knows nothing about the
// UI: it returns plain blocks, and the preview renders them as elements, so
// note text is never treated as HTML.
//
//   # Heading, ## Smaller heading
//   - bullet  (or * or +)
//   1. numbered
//   - [ ] to do, - [x] done
//   **bold**, *italic*, `code`
//   A blank line ends a paragraph or list.

export interface Span {
  text: string;
  bold?: true;
  italic?: true;
  code?: true;
}

export interface Check {
  done: boolean;
  /** Line number in the note text, for `toggleCheck`. */
  line: number;
  spans: Span[];
}

export type Block =
  | { kind: "heading"; level: 1 | 2; spans: Span[] }
  /** Lines kept as written: one span list per line. */
  | { kind: "para"; lines: Span[][] }
  | { kind: "bullets"; items: Span[][] }
  | { kind: "numbers"; start: number; items: Span[][] }
  | { kind: "checks"; items: Check[] };

const HEADING = /^\s*(#{1,6})\s+(.*)$/;
const CHECK = /^\s*[-*+]\s+\[([ xX])\](?:\s+(.*))?$/;
const BULLET = /^\s*[-*+]\s+(.*)$/;
const NUMBER = /^\s*(\d{1,9})[.)]\s+(.*)$/;
const BLANK = /^\s*$/;

// Lines split on \n; a \r left by Windows line ends is dropped with the rest
// of the trailing space.
const linesOf = (text: string) => text.split("\n").map((l) => l.replace(/\s+$/, ""));

export function parseNote(text: string): Block[] {
  const blocks: Block[] = [];
  const last = () => blocks[blocks.length - 1];
  // A blank line closes the open block, so the next line starts a new one.
  let open = false;

  linesOf(text).forEach((line, n) => {
    if (BLANK.test(line)) {
      open = false;
      return;
    }
    const prev = open ? last() : undefined;
    let m: RegExpExecArray | null;

    if ((m = HEADING.exec(line))) {
      blocks.push({ kind: "heading", level: m[1].length === 1 ? 1 : 2, spans: inline(m[2]) });
      // A heading stands alone: what follows starts afresh.
      open = false;
      return;
    }
    if ((m = CHECK.exec(line))) {
      const item = { done: m[1] !== " ", line: n, spans: inline(m[2] ?? "") };
      if (prev?.kind === "checks") prev.items.push(item);
      else blocks.push({ kind: "checks", items: [item] });
    } else if ((m = BULLET.exec(line))) {
      if (prev?.kind === "bullets") prev.items.push(inline(m[1]));
      else blocks.push({ kind: "bullets", items: [inline(m[1])] });
    } else if ((m = NUMBER.exec(line))) {
      if (prev?.kind === "numbers") prev.items.push(inline(m[2]));
      else blocks.push({ kind: "numbers", start: Number(m[1]), items: [inline(m[2])] });
    } else if (prev?.kind === "para") {
      prev.lines.push(inline(line.trim()));
    } else {
      blocks.push({ kind: "para", lines: [inline(line.trim())] });
    }
    open = true;
  });
  return blocks;
}

type Style = Omit<Span, "text">;

/** Bold, italic and code within one line. Unclosed markers stay as text. */
export function inline(text: string, style: Style = {}): Span[] {
  const out: Span[] = [];
  const push = (span: Span) => {
    if (span.text === "") return;
    const prev = out[out.length - 1];
    const same =
      prev && prev.bold === span.bold && prev.italic === span.italic && prev.code === span.code;
    if (same) prev.text += span.text;
    else out.push(span);
  };
  const plain = (s: string) => push({ text: s, ...style });

  let i = 0;
  let from = 0;
  while (i < text.length) {
    let end = -1;
    let inner: Span[] | undefined;
    let len = 0;

    if (text[i] === "`") {
      end = text.indexOf("`", i + 1);
      if (end > i + 1) {
        inner = [{ text: text.slice(i + 1, end), ...style, code: true }];
        len = 1;
      }
    } else if (text.startsWith("**", i) && !style.bold) {
      end = text.indexOf("**", i + 2);
      if (end > i + 2 && !/\s/.test(text[i + 2])) {
        inner = inline(text.slice(i + 2, end), { ...style, bold: true });
        len = 2;
      }
    } else if (text[i] === "*" && !style.italic) {
      end = closingStar(text, i + 1);
      if (end > i + 1 && !/\s/.test(text[i + 1])) {
        inner = inline(text.slice(i + 1, end), { ...style, italic: true });
        len = 1;
      }
    }

    if (inner) {
      plain(text.slice(from, i));
      inner.forEach(push);
      i = end + len;
      from = i;
    } else {
      i += 1;
    }
  }
  plain(text.slice(from));
  return out;
}

/** The `*` that closes an italic run: a single star, not half of a `**`. */
function closingStar(text: string, from: number): number {
  for (let i = from; i < text.length; i++) {
    if (text[i] !== "*") continue;
    if (text[i + 1] === "*") {
      i += 1;
      continue;
    }
    return i;
  }
  return -1;
}

/** The note text with the checkbox on `line` flipped; unchanged if it is not one. */
export function toggleCheck(text: string, line: number): string {
  const lines = text.split("\n");
  const target = lines[line];
  if (target === undefined || !CHECK.test(target.replace(/\s+$/, ""))) return text;
  lines[line] = target.replace(/\[([ xX])\]/, (_, mark: string) => (mark === " " ? "[x]" : "[ ]"));
  return lines.join("\n");
}

/** Plain text for a tile: markers dropped, one line per block line. */
export function plainNote(text: string): string {
  return parseNote(text)
    .flatMap((b): Span[][] => {
      switch (b.kind) {
        case "heading":
          return [b.spans];
        case "para":
          return b.lines;
        case "bullets":
        case "numbers":
          return b.items;
        case "checks":
          return b.items.map((c) => c.spans);
      }
    })
    .map((spans) => spans.map((s) => s.text).join(""))
    .join("\n");
}
