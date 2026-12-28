// Run with `bun test`. Kept out of tsconfig: `bun:test` has no types here.
import { describe, expect, test } from "bun:test";
import { inline, parseNote, plainNote, toggleCheck } from "./note";

describe("parseNote", () => {
  test("headings, paragraphs and lists", () => {
    const text = "# Packing\nFor the trip\nall of it\n\n- Swimwear\n* Torch\n\n2. First\n3. Second";
    expect(parseNote(text)).toEqual([
      { kind: "heading", level: 1, spans: [{ text: "Packing" }] },
      { kind: "para", lines: [[{ text: "For the trip" }], [{ text: "all of it" }]] },
      { kind: "bullets", items: [[{ text: "Swimwear" }], [{ text: "Torch" }]] },
      { kind: "numbers", start: 2, items: [[{ text: "First" }], [{ text: "Second" }]] },
    ]);
  });

  test("deeper headings become level 2", () => {
    expect(parseNote("## A\n#### B")).toEqual([
      { kind: "heading", level: 2, spans: [{ text: "A" }] },
      { kind: "heading", level: 2, spans: [{ text: "B" }] },
    ]);
  });

  test("checklists keep their line numbers", () => {
    const text = "Todo\n\n- [ ] Book\n- [x] Pack\n- [X]";
    expect(parseNote(text)).toEqual([
      { kind: "para", lines: [[{ text: "Todo" }]] },
      {
        kind: "checks",
        items: [
          { done: false, line: 2, spans: [{ text: "Book" }] },
          { done: true, line: 3, spans: [{ text: "Pack" }] },
          { done: true, line: 4, spans: [] },
        ],
      },
    ]);
  });

  test("a blank line splits two lists of the same kind", () => {
    expect(parseNote("- a\n\n- b").map((b) => b.kind)).toEqual(["bullets", "bullets"]);
  });

  test("a different kind of line starts a new block", () => {
    expect(parseNote("- a\n1. b\n- [ ] c\ntext").map((b) => b.kind)).toEqual([
      "bullets",
      "numbers",
      "checks",
      "para",
    ]);
  });

  test("things that only look like markers stay text", () => {
    expect(parseNote("#tag\n-dash\n1.5 litres\n*not a bullet*")).toEqual([
      {
        kind: "para",
        lines: [
          [{ text: "#tag" }],
          [{ text: "-dash" }],
          [{ text: "1.5 litres" }],
          [{ text: "not a bullet", italic: true }],
        ],
      },
    ]);
  });

  test("windows line ends and empty input", () => {
    expect(parseNote("- a\r\n- b\r\n")).toEqual([
      { kind: "bullets", items: [[{ text: "a" }], [{ text: "b" }]] },
    ]);
    expect(parseNote("")).toEqual([]);
    expect(parseNote("\n \n")).toEqual([]);
  });

  test("markup in text is never HTML", () => {
    expect(parseNote("<img src=x onerror=alert(1)>")).toEqual([
      { kind: "para", lines: [[{ text: "<img src=x onerror=alert(1)>" }]] },
    ]);
  });

  test("a long note parses quickly", () => {
    const line = "- **a** *b* `c` ".repeat(200);
    const text = Array.from({ length: 2000 }, () => line).join("\n");
    const start = performance.now();
    expect(parseNote(text)).toHaveLength(1);
    expect(performance.now() - start).toBeLessThan(1000);
  });
});

describe("inline", () => {
  test("bold, italic and code", () => {
    expect(inline("a **b** *c* `d`")).toEqual([
      { text: "a " },
      { text: "b", bold: true },
      { text: " " },
      { text: "c", italic: true },
      { text: " " },
      { text: "d", code: true },
    ]);
  });

  test("italic inside bold", () => {
    expect(inline("**a *b* c**")).toEqual([
      { text: "a ", bold: true },
      { text: "b", bold: true, italic: true },
      { text: " c", bold: true },
    ]);
  });

  test("code keeps stars as text", () => {
    expect(inline("`**x**`")).toEqual([{ text: "**x**", code: true }]);
  });

  test("unclosed or empty markers stay as text", () => {
    expect(inline("**open")).toEqual([{ text: "**open" }]);
    expect(inline("*open")).toEqual([{ text: "*open" }]);
    expect(inline("`open")).toEqual([{ text: "`open" }]);
    expect(inline("****")).toEqual([{ text: "****" }]);
    expect(inline("``")).toEqual([{ text: "``" }]);
    expect(inline("2 * 3 * 4")).toEqual([{ text: "2 * 3 * 4" }]);
  });
});

describe("toggleCheck", () => {
  const text = "# List\n- [ ] Book\n- [x] Pack\n- plain";

  test("flips only the given line", () => {
    expect(toggleCheck(text, 1)).toBe("# List\n- [x] Book\n- [x] Pack\n- plain");
    expect(toggleCheck(text, 2)).toBe("# List\n- [ ] Book\n- [ ] Pack\n- plain");
  });

  test("round trip gives back the same text", () => {
    expect(toggleCheck(toggleCheck(text, 1), 1)).toBe(text);
  });

  test("a line that is not a checkbox, or out of range, is left alone", () => {
    expect(toggleCheck(text, 0)).toBe(text);
    expect(toggleCheck(text, 3)).toBe(text);
    expect(toggleCheck(text, 99)).toBe(text);
  });

  test("keeps windows line ends", () => {
    expect(toggleCheck("a\r\n- [ ] b\r\nc", 1)).toBe("a\r\n- [x] b\r\nc");
  });

  test("agrees with parseNote's line numbers", () => {
    const blocks = parseNote(text);
    const checks = blocks.find((b) => b.kind === "checks");
    if (checks?.kind !== "checks") throw new Error("no checklist");
    const toggled = parseNote(toggleCheck(text, checks.items[0].line));
    const after = toggled.find((b) => b.kind === "checks");
    if (after?.kind !== "checks") throw new Error("no checklist");
    expect(after.items.map((c) => c.done)).toEqual([true, true]);
  });
});

describe("plainNote", () => {
  test("drops the markers", () => {
    expect(plainNote("# Trip\n- [ ] **Book** it\n1. one")).toBe("Trip\nBook it\none");
  });
});
