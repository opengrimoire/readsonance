import type { Line } from "./lines.ts";
import { joinRows } from "./lines.ts";
import type { Box } from "./page.ts";
import { around } from "./page.ts";

/** Lines of one column, from top to bottom, without anything of its neighbors. */
export interface Column extends Box {
  readonly lines: readonly Line[];
}

/** The smallest gutter, column and height that count, in sizes of the text. */
const LEAST_GUTTER = 0.7;
const LEAST_WIDTH = 7;
const LEAST_ROWS = 4;
/** The pages with a column in the same place that make it a known one. */
const LEAST_PAGES = 2;
/** The lines that must start at the same place, so that a gutter can end there. */
const LEAST_STARTS = 3;
/** Lines that start nearer than this, in points, start at the same place. */
const SAME_START = 1.5;
/** How deep the cuts can go. A real page needs only a few. */
const MOST_CUTS = 12;

interface Cut {
  readonly above: Line[];
  readonly left: Line[];
  readonly right: Line[];
  readonly below: Line[];
}

function isEmpty(lines: readonly Line[]): boolean {
  return lines.length === 0;
}

/** Counts the rows of a list that are between two heights. */
function rowsBetween(lines: readonly Line[], top: number, bottom: number): number {
  const rows = new Set<number>();
  for (const { baseline, size } of lines) {
    if (baseline > top && baseline <= bottom + 0.1 * size) rows.add(Math.round(baseline));
  }
  return rows.size;
}

/** A place where lines start, which can be the edge of a column. */
interface Start {
  readonly place: number;
  /** Whether other pages have a column there. */
  readonly isKnown: boolean;
}

/** The places where several lines start. The space before one of them can be a gutter. */
function starts(lines: readonly Line[]): number[] {
  const lefts = lines.map(({ left }) => left).sort((a, b) => a - b);
  const found: number[] = [];
  let first = 0;
  for (let index = 0; index < lefts.length; index += 1) {
    const [from = 0, here = 0] = [lefts[first], lefts[index]];
    const next = lefts[index + 1];
    if (next !== undefined && next - from <= SAME_START && next - here <= SAME_START) continue;
    if (index - first + 1 >= LEAST_STARTS) found.push(from);
    first = index + 1;
  }
  return found;
}

/** Looks for the part of a page where one gutter is free, and cuts the page around it. */
function cutAt(
  lines: readonly Line[],
  { place: start, isKnown }: Start,
  size: number,
): { cut: Cut; score: number } | null {
  const edge = start - LEAST_GUTTER * size;
  const crosses = (box: Box) => box.left < start - 0.5 && box.right > edge;
  const walls = lines.filter(crosses).sort((a, b) => a.top - b.top);
  const stops = [
    ...walls.map((box) => ({ top: box.top, bottom: box.bottom })),
    { top: Infinity, bottom: Infinity },
  ];
  let best: { cut: Cut; score: number } | null = null;
  let from = -Infinity;
  for (const stop of stops) {
    if (stop.top > from) {
      const inside = lines.filter(
        (line) => !crosses(line) && middle(line) > from && middle(line) < stop.top,
      );
      const left = inside.filter((line) => line.right <= start - 0.5 && line.left < edge);
      const right = inside.filter((line) => line.left >= start - 0.5);
      const score = scoreOf(left, right, size, isKnown);
      if (score > (best?.score ?? 0)) {
        best = { score, cut: divide(lines, left, right) };
      }
    }
    from = Math.max(from, stop.bottom);
  }
  return best;
}

function middle(line: Line): number {
  return line.baseline - 0.3 * line.size;
}

/** How much two lists of lines look like two columns. It is 0 when they do not. */
function scoreOf(
  left: readonly Line[],
  right: readonly Line[],
  size: number,
  isKnown: boolean,
): number {
  if (isEmpty(left) || isEmpty(right)) return 0;
  const [first, second] = [around(left), around(right)];
  const width = Math.min(first.right - first.left, second.right - second.left);
  if (width < LEAST_WIDTH * size) return 0;
  const [top, bottom] = [Math.max(first.top, second.top), Math.min(first.bottom, second.bottom)];
  const rows = Math.min(rowsBetween(left, top, bottom), rowsBetween(right, top, bottom));
  // The last page of a chapter can have only some lines in its last column.
  const isEnough = isKnown
    ? rows > 0 && Math.max(left.length, right.length) >= LEAST_ROWS
    : rows >= LEAST_ROWS;
  return isEnough ? bottom - top : 0;
}

/** Puts each line of a page before, inside or after the two columns. */
function divide(lines: readonly Line[], left: readonly Line[], right: readonly Line[]): Cut {
  const { top: leftTop, left: leftEdge } = around(left);
  // A line over the right column alone, such as a date, goes before both. When a picture takes the
  // place at its left, it is only the start of the right column.
  const isBeforeBoth = (line: Line) =>
    line.bottom <= leftTop &&
    !lines.some(
      (box) =>
        box.isPicture &&
        box.left < line.left &&
        box.right > leftEdge &&
        box.bottom > line.top &&
        box.top < leftTop,
    );
  const early = right.filter(isBeforeBoth);
  const isEarly = early.length <= 2;
  const inRight = right.filter((line) => !isEarly || !early.includes(line));
  const placed = new Set([...left, ...inRight]);
  const top = Math.min(around(left).top, around(inRight).top);
  const rest = lines.filter((line) => !placed.has(line));
  return {
    above: rest.filter((line) => line.top < top),
    left: [...left],
    right: inRight,
    below: rest.filter((line) => line.top >= top),
  };
}

/**
 * Finds the columns of each page in the order in which a person reads them.
 *
 * @param pages - The lines of each page, cut at each wide space, and its pictures.
 * @param size - The size of the text of the book.
 * @returns The columns of each page, with whole lines.
 */
export function toColumns(pages: readonly (readonly Line[])[], size: number): Column[][] {
  const first = pages.map((lines) => read(lines, size, [], 0));
  const counts = new Map<number, number>();
  for (const { edges } of first) {
    for (const edge of new Set(edges.map(Math.round)))
      counts.set(edge, (counts.get(edge) ?? 0) + 1);
  }
  const known = [...counts].filter(([, count]) => count >= LEAST_PAGES).map(([edge]) => edge);
  return pages.map((lines, index) => {
    const parts = known.length > 0 ? read(lines, size, known, 0) : first[index];
    return (parts?.parts ?? []).map((inside) => {
      const rows = joinRows(inside);
      return { ...around(rows), lines: rows };
    });
  });
}

/** The parts of a page in their order, and the left edges of the columns that cut it. */
interface Reading {
  readonly parts: Line[][];
  readonly edges: number[];
}

function read(
  lines: readonly Line[],
  size: number,
  known: readonly number[],
  depth: number,
): Reading {
  if (isEmpty(lines)) return { parts: [], edges: [] };
  let best: { cut: Cut; score: number; place: number } | null = null;
  if (depth < MOST_CUTS) {
    for (const start of startsWith(lines, known)) {
      const found = cutAt(lines, start, size);
      if (found && found.score > (best?.score ?? 0)) best = { ...found, place: start.place };
    }
  }
  if (!best) return { parts: [[...lines]], edges: [] };
  const { above, left, right, below } = best.cut;
  const inside = [above, left, right, below].map((part) => read(part, size, known, depth + 1));
  return {
    parts: inside.flatMap(({ parts }) => parts),
    edges: [best.place, ...inside.flatMap(({ edges }) => edges)],
  };
}

function startsWith(lines: readonly Line[], known: readonly number[]): Start[] {
  const others = known.flatMap((edge) => {
    const lefts = lines
      .map(({ left }) => left)
      .filter((left) => Math.abs(left - edge) <= SAME_START);
    return lefts.length > 0 ? [{ place: Math.min(...lefts), isKnown: true }] : [];
  });
  return [...starts(lines).map((place) => ({ place, isKnown: false })), ...others];
}
