import { describe, expect, it } from "vitest";
import type { Block, Flow, Inline, TextBlock } from "./blocks.ts";
import { planBook } from "./plan.ts";

const words = (text: string): Inline => ({
  kind: "words",
  text,
  isBold: false,
  isItalic: false,
  shift: null,
});

function title(text: string, page: number, level = 1): TextBlock {
  return { kind: "heading", level, content: [{ kind: "page", page }, words(text)] };
}

function paragraph(letters: number): TextBlock {
  return { kind: "paragraph", level: 0, content: [words("a".repeat(letters))] };
}

const flowOf = (blocks: readonly Block[]): Flow => ({ blocks, notes: [], size: 10 });

describe("planBook", () => {
  const book = flowOf([
    title("I. The storm", 0),
    paragraph(6000),
    title("II. The calm", 3),
    paragraph(100),
    title("III. The end", 4),
    paragraph(100),
  ]);

  it("starts a section at each title that has enough text before it", () => {
    const { sections, contents } = planBook(book, []);
    expect(sections.map(({ name, blocks }) => [name, blocks.length])).toEqual([
      ["page-0001.xhtml", 2],
      ["page-0002.xhtml", 4],
    ]);
    expect(contents).toEqual([
      { title: "I. The storm", depth: 0, target: "page-0001.xhtml#t-1" },
      { title: "II. The calm", depth: 0, target: "page-0002.xhtml#t-3" },
      { title: "III. The end", depth: 0, target: "page-0002.xhtml#t-5" },
    ]);
  });

  it("takes the contents of the file, and finds their titles in the text", () => {
    const { contents, ids } = planBook(book, [
      { title: "The  Storm", depth: 0, page: 0 },
      { title: "A place without a title", depth: 1, page: 3 },
      { title: "After the last page", depth: 0, page: 99 },
      { title: " ", depth: 0, page: 0 },
    ]);
    expect(contents).toEqual([
      { title: "The Storm", depth: 0, target: "page-0001.xhtml#t-1" },
      { title: "A place without a title", depth: 1, target: "page-0001.xhtml#p-4" },
    ]);
    expect([...ids.values()]).toEqual(["t-1"]);
  });

  it("cuts a very long text without titles, and leaves a picture of a page alone", () => {
    const { sections } = planBook(
      flowOf([
        paragraph(60_000),
        paragraph(60_000),
        paragraph(10),
        { kind: "whole-page", page: 7 },
        paragraph(10),
      ]),
      [],
    );
    expect(sections.map(({ blocks }) => blocks.length)).toEqual([2, 1, 1, 1]);
  });
});
