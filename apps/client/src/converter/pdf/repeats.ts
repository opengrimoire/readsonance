import type { Line } from "./lines.ts";
import { joinRows, textOf } from "./lines.ts";

/** How many rows of each edge can be a header or a footer. */
const MOST_ROWS = 3;
/** Rows of different pages nearer than this, in points, are in the same place. */
const SAME_PLACE = 2;
/** The pages that need the same text, in a book that is not very short. */
const LEAST_PAGES = 3;
/** When so many rows of a place repeat, the others there are headers too. */
const MOSTLY = 0.6;
/** The space between a header and the text, in the usual spaces between two lines. */
const APART_LINES = 1.5;
/** The least of that space, and the largest letters of a header, in sizes of the text. */
const APART = 1.9;
const HEADER = 1.05;

interface EdgeRow {
  readonly page: number;
  /** How many rows are between it and the edge. */
  readonly rank: number;
  readonly place: number;
  readonly key: string;
  readonly number: number | null;
  readonly size: number;
  readonly baseline: number;
  /** Whether more space than between two lines is after it. */
  readonly isApart: boolean;
}

function romanValue(text: string): number | null {
  if (!/^[ivxlc]+$/.test(text)) return null;
  const values: Record<string, number> = { i: 1, v: 5, x: 10, l: 50, c: 100 };
  const letters = Array.from(text, (letter) => values[letter] ?? 0);
  return letters.reduce(
    (sum, value, index) => sum + (value < (letters[index + 1] ?? 0) ? -value : value),
    0,
  );
}

function toEdgeRow(
  row: Line,
  page: number,
  rank: number,
  place: number,
  isApart: boolean,
): EdgeRow {
  const text = textOf(row).normalize("NFKC").toLowerCase().replace(/\s+/g, " ").trim();
  const alone = text.replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, "");
  const number = /^\d{1,5}$/.test(alone) ? Number(alone) : romanValue(alone);
  const key = number === null ? text.replace(/\d+/g, "#") : "#";
  return { page, rank, place, key, number, size: row.size, baseline: row.baseline, isApart };
}

/** Puts the rows of all pages that are in the same place together. */
function byPlace(rows: readonly EdgeRow[]): EdgeRow[][] {
  const groups: EdgeRow[][] = [];
  for (const row of [...rows].sort((a, b) => a.place - b.place)) {
    const group = groups.at(-1);
    const first = group?.[0];
    if (group && first && row.place - first.place <= SAME_PLACE) group.push(row);
    else groups.push([row]);
  }
  return groups;
}

/** The usual space between the baselines of two lines. Some books have double space. */
function usualLeading(pages: readonly (readonly Line[])[]): number {
  const spaces = pages.flatMap((rows) =>
    rows.slice(1).map(({ baseline }, index) => baseline - (rows[index]?.baseline ?? baseline)),
  );
  return spaces.sort((a, b) => a - b)[Math.floor(spaces.length / 2)] ?? 0;
}

/** Finds the rows of one place that are in many pages, or that count the pages. */
function repeated(
  group: readonly EdgeRow[],
  least: number,
  most: number,
  size: number,
): Set<EdgeRow> {
  const same = new Map<string, EdgeRow[]>();
  for (const row of group) {
    // A page number grows with the page, so the difference is always the same.
    const key = row.number === null ? row.key : `#${String(row.number - row.page)}`;
    same.set(key, [...(same.get(key) ?? []), row]);
  }
  const found = new Set([...same.values()].filter((rows) => rows.length >= least).flat());
  if (group.length > least && found.size >= MOSTLY * group.length) {
    const sizes = [...found].map(({ size }) => size);
    for (const row of group) {
      if (sizes.some((size) => Math.abs(size - row.size) < 0.1 * size)) found.add(row);
    }
  }
  // A header with the name of the chapter changes. It is far from the text, and not a large title.
  const apart = group.filter((row) => row.rank === 0 && row.isApart && row.size <= HEADER * size);
  if (apart.length >= Math.max(least, MOSTLY * most)) for (const row of apart) found.add(row);
  return found;
}

/**
 * Removes the headers, the footers and the page numbers.
 *
 * @param pages - The lines of each page.
 * @param heights - The height of each page.
 * @param size - The size of the text of the book.
 * @returns The lines without them.
 */
export function withoutRepeats(
  pages: readonly (readonly Line[])[],
  heights: readonly number[],
  size: number,
): Line[][] {
  const least = pages.length <= 2 * LEAST_PAGES ? 2 : LEAST_PAGES;
  const wholes = pages.map((lines) => joinRows(lines));
  const apart = Math.max(APART * size, APART_LINES * usualLeading(wholes));
  const removed = new Set<string>();
  const nameOf = (page: number, baseline: number) => `${String(page)} ${baseline.toFixed(2)}`;
  for (const edge of ["top", "bottom"] as const) {
    const rows = wholes.flatMap((whole, page) => {
      const outer = edge === "top" ? whole.slice(0, MOST_ROWS) : whole.slice(-MOST_ROWS).reverse();
      return outer.map((row, rank) => {
        const next = outer[rank + 1];
        const isApart = next !== undefined && Math.abs(next.baseline - row.baseline) > apart;
        const place = edge === "top" ? row.baseline : (heights[page] ?? 0) - row.baseline;
        return toEdgeRow(row, page, rank, place, isApart);
      });
    });
    const found = byPlace(rows).flatMap((group) => [...repeated(group, least, pages.length, size)]);
    for (const row of found.sort((a, b) => a.rank - b.rank)) {
      const outside = rows.filter(({ page, rank }) => page === row.page && rank < row.rank);
      // Only what is at the very edge goes out: a line of the text can repeat too.
      if (outside.every(({ baseline }) => removed.has(nameOf(row.page, baseline)))) {
        removed.add(nameOf(row.page, row.baseline));
      }
    }
  }
  return pages.map((lines, page) => {
    const gone = (wholes[page] ?? []).filter(({ baseline }) => removed.has(nameOf(page, baseline)));
    return lines.filter(
      (line) => !gone.some((row) => Math.abs(row.baseline - line.baseline) <= 0.12 * line.size),
    );
  });
}
