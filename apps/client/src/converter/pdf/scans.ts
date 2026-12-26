import type { PageContent, TextItem } from "./page.ts";
import { lettersOf } from "./lines.ts";

/** How far above or below a word its quotes and stops can be, in sizes of the text. */
const REACH = 0.8;

/** @returns The middle one of some sizes. */
function middle(sizes: readonly number[]): number | undefined {
  return [...sizes].sort((a, b) => a - b)[Math.floor(sizes.length / 2)];
}

/** @returns The text at another place and with another size. */
function placed(item: TextItem, baseline: number, size: number): TextItem {
  const scale = size / item.size;
  const top = baseline - (item.baseline - item.top) * scale;
  const bottom = baseline + (item.bottom - item.baseline) * scale;
  return { ...item, size, baseline, top, bottom };
}

/** @returns The baseline of the closest word beside a mark, or its own without one. */
function lineOf(mark: TextItem, words: readonly TextItem[], size: number): number {
  const reach = REACH * size;
  let closest = { far: 2 * size, baseline: mark.baseline };
  for (const word of words) {
    if (word.baseline > mark.baseline + reach) break;
    if (word.baseline < mark.baseline - reach) continue;
    const gap = Math.max(word.left - mark.right, mark.left - word.right, 0);
    const far = gap + Math.abs(word.baseline - mark.baseline);
    if (far < closest.far) closest = { far, baseline: word.baseline };
  }
  return closest.baseline;
}

/**
 * Makes the text of scanned pages even. A program guessed that text from a picture: it gives each
 * word the size of its box, which says nothing about titles, and puts quotes above their line.
 *
 * @param pages - The pages of the file.
 * @returns The same pages. Only the scanned ones change.
 */
export function withEvenScans(pages: readonly PageContent[]): PageContent[] {
  const sizes = pages.flatMap(({ isScan, items }) => (isScan ? items.map(({ size }) => size) : []));
  const size = middle(sizes);
  if (size === undefined) return [...pages];
  return pages.map((page) => {
    if (!page.isScan) return page;
    const words = page.items
      .filter(({ text }) => lettersOf(text) > 0)
      .sort((first, second) => first.baseline - second.baseline);
    const items = page.items.map((item) =>
      placed(item, lettersOf(item.text) > 0 ? item.baseline : lineOf(item, words, size), size),
    );
    return { ...page, items };
  });
}
