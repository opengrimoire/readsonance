/** Invented pages for the tests of the geometry. */
import type { FontLook, PageContent, Shape, TextItem } from "./page.ts";

const NORMAL: FontLook = { isBold: false, isItalic: false, isMath: false };
/** How wide a letter is, as a share of its size. */
const LETTER = 0.5;
const SPACE = 0.28;
export const PAGE_WIDTH = 600;
export const PAGE_HEIGHT = 800;

/** One line of text of an invented page. */
export interface InventedLine {
  readonly left: number;
  readonly baseline: number;
  readonly text: string;
  readonly size?: number;
  readonly look?: Partial<FontLook>;
  /** The width of the line, when its words go to both sides. */
  readonly width?: number;
}

/** @returns A piece for each word of a line, as PDF.js gives them. */
export function wordsOfLine(line: InventedLine): TextItem[] {
  const { left, baseline, text, size = 10, look, width } = line;
  const words = text.split(" ");
  const letters = words.join("").length * LETTER * size;
  const space =
    width === undefined || words.length < 2 ? SPACE * size : (width - letters) / (words.length - 1);
  let at = left;
  return words.map((word, index) => {
    const right = at + word.length * LETTER * size;
    const item: TextItem = {
      text: word,
      left: at,
      right,
      top: baseline - 0.74 * size,
      bottom: baseline + 0.22 * size,
      baseline,
      size,
      font: { ...NORMAL, ...look },
      isAfterSpace: index > 0,
      isRtl: false,
    };
    at = right + space;
    return item;
  });
}

/** A block of lines with the same distance. */
export interface InventedText {
  readonly left: number;
  /** The baseline of the first line. */
  readonly top: number;
  readonly width: number;
  readonly size?: number;
  /** The lines. One that starts with two spaces has an indent. The last one of a paragraph is short. */
  readonly lines: readonly string[];
}

/** @returns The pieces of a block of text, with all its long lines as wide as the block. */
export function blockOfText({ left, top, width, size = 10, lines }: InventedText): TextItem[] {
  return lines.flatMap((text, index) => {
    const indent = text.startsWith("  ") ? 1.5 * size : 0;
    const words = text.trim();
    const letters = words.replaceAll(" ", "").length;
    const natural = (letters * LETTER + (words.length - letters) * SPACE) * size;
    const room = width - indent;
    const isFull = natural > 0.88 * room;
    return wordsOfLine({
      left: left + indent,
      baseline: top + 1.2 * size * index,
      text: words,
      size,
      ...(isFull ? { width: room } : {}),
    });
  });
}

/** Puts the pieces in an order that says nothing, but is always the same. */
function mix(items: readonly TextItem[]): TextItem[] {
  let seed = 7;
  const keyed = items.map((item) => {
    seed = (seed * 48_271) % 2_147_483_647;
    return { item, key: seed };
  });
  return keyed.sort((a, b) => a.key - b.key).map(({ item }) => item);
}

/** @returns A page with its pieces in a mixed order. */
export function inventedPage(
  items: readonly TextItem[],
  shapes: readonly Shape[] = [],
  turned = 0,
): PageContent {
  return {
    width: PAGE_WIDTH,
    height: PAGE_HEIGHT,
    items: mix(items),
    shapes,
    turned,
    isScan: false,
  };
}
