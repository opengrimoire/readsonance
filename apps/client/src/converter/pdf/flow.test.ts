import { describe, expect, it } from "vitest";
import type { Block, TextBlock } from "./blocks.ts";
import { plainText } from "./blocks.ts";
import { toFlow } from "./flow.ts";
import { blockOfText, inventedPage, wordsOfLine } from "./invented-pages.ts";
import type { TextItem } from "./page.ts";

/** Sentences that make lines of about 80 letters, with other words in each one. */
const LINES = [
  "  The keeper of the lamp climbed the stairs before the night came over the quiet bay",
  "and looked for the small boat that had left the harbor with the first light of the",
  "morning, but the water was empty and only the birds moved over the grey stones.",
  "  Nobody had told him that the storm was near, and yet he knew it from the smell of",
  "the wind, which came from the north and carried the cold of the mountains with it.",
  "He closed the window.",
  "  Then he sat down by the fire with his old book and read until the clock struck ten",
  "and the rain began to fall on the roof with the sound of a thousand little drums.",
];
const COLUMN = LINES.flatMap((line) => {
  const words = line.trim().split(" ");
  const half = Math.ceil(words.length / 2);
  const indent = line.startsWith("  ") ? "  " : "";
  return words.length < 6
    ? [line]
    : [indent + words.slice(0, half).join(" "), words.slice(half).join(" ")];
});

function textOf(block: Block): string {
  return "content" in block ? plainText(block.content) : `[${block.kind}]`;
}

function isText(block: Block): block is TextBlock {
  return "content" in block;
}

/** The same words in another order, because a line at the top of all the pages is not text. */
function otherLines(page: number): string[] {
  return LINES.map((line) => {
    const words = line.trim().split(" ");
    const first = words.slice(page).concat(words.slice(0, page)).join(" ");
    return (line.startsWith("  ") ? "  " : "") + first;
  });
}

function body(top: number, lines: readonly string[] = LINES): TextItem[] {
  return blockOfText({ left: 80, top, width: 385, lines });
}

describe("toFlow", () => {
  it("joins the lines of a paragraph and starts a new one at an indent", () => {
    const { blocks } = toFlow([inventedPage(body(100))]);
    expect(blocks.map(({ kind }) => kind)).toEqual(["paragraph", "paragraph", "paragraph"]);
    expect(blocks.map(textOf)[1]).toBe(
      "Nobody had told him that the storm was near, and yet he knew it from the smell of the wind, which came from the north and carried the cold of the mountains with it. He closed the window.",
    );
  });

  it("reads one column to its end before the next one", () => {
    const [half, rest] = [COLUMN.slice(0, 7), COLUMN.slice(7)];
    const page = inventedPage([
      ...blockOfText({ left: 60, top: 100, width: 200, lines: half }),
      ...blockOfText({ left: 300, top: 100, width: 200, lines: rest }),
    ]);
    const { blocks } = toFlow([page]);
    const expected = LINES.join(" ").replace(/\s+/g, " ").trim();
    expect(blocks.map(textOf).join(" ")).toBe(expected);
  });

  it("finds a title in bold without space around it, but not a label before a text", () => {
    const bold = { size: 9.5, look: { isBold: true } };
    const page = inventedPage([
      ...body(100, LINES.slice(0, 3)),
      ...wordsOfLine({ left: 80, baseline: 136, text: "THE OLD LIGHTHOUSE", ...bold }),
      ...body(148, LINES.slice(3, 6)),
      ...wordsOfLine({ left: 80, baseline: 184, text: "A note.", ...bold }),
      ...body(196, LINES.slice(6)),
    ]);
    const headings = toFlow([page]).blocks.filter(({ kind }) => kind === "heading");
    expect(headings.map(textOf)).toEqual(["THE OLD LIGHTHOUSE"]);
  });

  it("joins a word that the end of a line cuts, and keeps a real hyphen", () => {
    const { blocks } = toFlow([
      inventedPage(
        body(100, [
          "  The well-known lighthouse stood on the rock and the keeper of the light-",
          "house was a well-known man in the village, so every person greeted the well-",
          "known man of the lighthouse.",
        ]),
      ),
    ]);
    expect(blocks.map(textOf)).toEqual([
      "The well-known lighthouse stood on the rock and the keeper of the lighthouse was a well-known man in the village, so every person greeted the well-known man of the lighthouse.",
    ]);
  });

  it("joins a paragraph that goes on in the next page and says where the page starts", () => {
    const { blocks } = toFlow([
      inventedPage(body(100, LINES.slice(0, 2))),
      inventedPage(body(100, LINES.slice(2, 6))),
    ]);
    expect(blocks).toHaveLength(2);
    const [first] = blocks.filter(isText);
    expect(first?.content.map((part) => (part.kind === "page" ? part.page : part.kind))).toEqual([
      0,
      "words",
      1,
      "words",
    ]);
  });

  it("leaves out the title and the number that all the pages repeat", () => {
    const pages = Array.from({ length: 6 }, (_, index) =>
      inventedPage([
        ...wordsOfLine({ left: 240, baseline: 40, text: "The quiet bay", size: 8 }),
        ...wordsOfLine({ left: 295, baseline: 770, text: String(index + 11), size: 8 }),
        ...body(100, otherLines(index)),
      ]),
    );
    const text = toFlow(pages).blocks.map(textOf).join(" ");
    expect(text).not.toContain("The quiet bay");
    expect(text).not.toMatch(/\d/);
    expect(text.match(/keeper/g)).toHaveLength(6);
  });

  it("keeps the first and the last line of each page of a book with double space", () => {
    const LEADING = 23;
    const pages = Array.from({ length: 8 }, (_, page) =>
      inventedPage(
        Array.from({ length: 25 }, (_, line) => {
          const name = `${"abcdefgh"[page] ?? ""}${line === 0 ? "first" : line === 24 ? "last" : "middle"}`;
          const text = `${name} ${otherLines(page * 25 + line)
            .join(" ")
            .slice(0, 60)}`;
          return wordsOfLine({ left: 80, baseline: 90 + line * LEADING, text });
        }).flat(),
      ),
    );
    const text = toFlow(pages).blocks.map(textOf).join(" ");
    expect(text.match(/first/g)).toHaveLength(8);
    expect(text.match(/last/g)).toHaveLength(8);
  });

  it("finds the titles by their size", () => {
    const { blocks } = toFlow([
      inventedPage([
        ...wordsOfLine({ left: 80, baseline: 90, text: "The storm", size: 18 }),
        ...body(130),
        ...wordsOfLine({ left: 80, baseline: 270, text: "The morning", size: 14 }),
        ...body(300),
      ]),
    ]);
    const titles = blocks.filter(isText).filter(({ kind }) => kind === "heading");
    expect(titles.map((title) => [plainText(title.content), title.level])).toEqual([
      ["The storm", 1],
      ["The morning", 2],
    ]);
  });

  it("puts a note at the foot of the page in its own list, with a mark in the text", () => {
    const mark: TextItem = {
      ...(wordsOfLine({ left: 171, baseline: 169, text: "1", size: 6 })[0] as TextItem),
      isAfterSpace: false,
    };
    const { blocks, notes } = toFlow([
      inventedPage(
        [
          ...body(100),
          mark,
          ...wordsOfLine({ left: 80, baseline: 738, text: "1", size: 5 }),
          ...wordsOfLine({ left: 85, baseline: 741, text: "It was an oak window.", size: 8 }),
        ],
        [{ kind: "rule", left: 80, right: 180, top: 725, bottom: 725.5 }],
      ),
      inventedPage(body(100)),
    ]);
    expect(notes.map(({ label, content }) => [label, plainText(content)])).toEqual([
      ["1", "It was an oak window."],
    ]);
    const marks = blocks.filter(isText).flatMap(({ content }) => content);
    expect(marks.filter(({ kind }) => kind === "note")).toEqual([
      { kind: "note", text: "1", note: 0 },
    ]);
    expect(blocks.map(textOf).join(" ")).not.toContain("oak");
  });

  it("keeps a picture between its paragraphs, with its caption", () => {
    const { blocks } = toFlow([
      inventedPage(
        [
          ...body(100),
          ...wordsOfLine({ left: 80, baseline: 420, text: "Figure 1. The lamp.", size: 8 }),
          ...body(460),
        ],
        [{ kind: "picture", left: 80, right: 510, top: 210, bottom: 405 }],
      ),
    ]);
    expect(blocks.map(({ kind }) => kind)).toEqual([
      "paragraph",
      "paragraph",
      "paragraph",
      "picture",
      "caption",
      "paragraph",
      "paragraph",
      "paragraph",
    ]);
  });

  it("keeps a page with unknown letters as a picture, in its place", () => {
    const strange = body(100).map((item) => ({ ...item, text: item.text.replace(/./g, "\ue001") }));
    const { blocks } = toFlow([
      inventedPage(body(100)),
      inventedPage(strange),
      inventedPage(body(100, otherLines(3))),
    ]);
    expect(blocks.map(({ kind }) => kind).indexOf("whole-page")).toBe(3);
    expect(blocks.map(textOf).join("")).not.toContain("\ue001");
  });
});
