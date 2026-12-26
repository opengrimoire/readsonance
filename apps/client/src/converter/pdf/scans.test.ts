import { describe, expect, it } from "vitest";
import { plainText } from "./blocks.ts";
import { toFlow } from "./flow.ts";
import { inventedPage, wordsOfLine } from "./invented-pages.ts";

/** Lines of a scan. The sizes are wrong, and the quotes are above their words. */
const ITEMS = [
  ...wordsOfLine({
    left: 80,
    baseline: 100,
    text: "The keeper of the lamp climbed the",
    size: 12,
    width: 220,
  }),
  ...wordsOfLine({
    left: 80,
    baseline: 114,
    text: "stairs before the night came over the",
    size: 9,
    width: 220,
  }),
  ...wordsOfLine({ left: 80, baseline: 128, text: "quiet bay.", size: 15 }),
  ...wordsOfLine({ left: 95, baseline: 136, text: '"', size: 5 }),
  ...wordsOfLine({
    left: 99,
    baseline: 142,
    text: "Come down, said the voice of a",
    size: 10,
    width: 201,
  }),
  ...wordsOfLine({ left: 80, baseline: 156, text: "small boy.", size: 11 }),
];

describe("a scanned page", () => {
  const read = (isScan: boolean) =>
    toFlow([{ ...inventedPage(ITEMS), isScan }]).blocks.map((block) =>
      "content" in block ? `${block.kind}: ${plainText(block.content)}` : block.kind,
    );

  it("has no titles from the size of its letters, and its quotes stay with their words", () => {
    expect(read(true)).toEqual([
      "paragraph: The keeper of the lamp climbed the stairs before the night came over the quiet bay.",
      'paragraph: "Come down, said the voice of a small boy.',
    ]);
  });

  it("is not the same as a page with real sizes", () => {
    expect(read(false)).not.toEqual(read(true));
  });
});
