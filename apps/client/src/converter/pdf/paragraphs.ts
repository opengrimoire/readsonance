import type { Column } from "./columns.ts";
import type { Line } from "./lines.ts";
import { END_OF_SENTENCE, lettersOf, textOf } from "./lines.ts";
import type { Box } from "./page.ts";
import { mostCommon } from "./page.ts";

/** What the whole book says about its text. */
export interface Style {
  /** The size of most of the text. */
  readonly size: number;
  /** The distance between two lines, for a size of 1. */
  readonly leading: number;
}

/** Lines that are one paragraph, or a part of one that goes on in another column. */
export interface Paragraph {
  readonly lines: readonly Line[];
  readonly page: number;
  readonly size: number;
  readonly isBold: boolean;
  /** Whether it starts more to the right than the lines of its column. */
  readonly isIndented: boolean;
  /** The free space at the end of its last line. */
  readonly space: number;
  /** Whether more than the usual space is before and after it. */
  readonly isApart: boolean;
}

/** A picture of a page, in its place among the paragraphs. */
export interface Figure {
  readonly page: number;
  readonly box: Box;
}

export type Part = Paragraph | Figure;

/** The left and right edges of the text of a column. */
interface Edges {
  readonly left: number;
  readonly right: number;
}

const SAME_EDGE = 1.5;
/** How much more to the right a new paragraph starts, in sizes of the text. */
const INDENT = 0.6;
/** How much larger than usual the space before a new paragraph is. */
const WIDE = 1.3;
const VERY_WIDE = 1.8;
/** A change of size larger than this starts another paragraph. */
const OTHER_SIZE = 0.07;
/** The share of the lines of the most common edge that another edge needs. */
const EDGE_SHARE = 0.12;
/** The free part of a line that ends a paragraph in the middle of a sentence, as in a list. */
const CLEARLY_SHORT = 0.4;
/** A start that is almost never the start of a paragraph: a small letter, a number or a bracket. */
const MIDDLE = /^(?:\p{Ll}|\((?!\w{1,3}\))|\d+(?![\d.)]))/u;

/** @returns Whether a part is a picture. */
export function isFigure(part: Part): part is Figure {
  return "box" in part;
}

/** @returns Whether all the letters of a line are bold. */
function isBoldLine(line: Line): boolean {
  const pieces = line.pieces.filter(({ text }) => lettersOf(text) > 0);
  return pieces.length > 0 && pieces.every(({ isBold }) => isBold);
}

/** Measures the text of the whole book. */
export function styleOf(columns: readonly Column[], size: number): Style {
  const steps = columns.flatMap(({ lines }) =>
    lines.slice(1).map((line, index) => {
      const before = lines[index];
      const isUsual =
        before !== undefined &&
        !before.isPicture &&
        !line.isPicture &&
        isNear(line.size, size) &&
        isNear(before.size, size);
      return [isUsual ? (line.baseline - before.baseline) / size : 0, isUsual ? 1 : 0] as const;
    }),
  );
  return {
    size,
    leading:
      mostCommon(
        steps.filter(([, weight]) => weight > 0),
        0.03,
      ) ?? 1.2,
  };
}

function isNear(first: number, second: number): boolean {
  return Math.abs(first - second) <= OTHER_SIZE * Math.max(first, second);
}

/** Counts how many lines of the book start at a place, or near it. */
class StartCounts {
  readonly #counts = new Map<number, number>();
  readonly #most: number;

  constructor(columns: readonly Column[]) {
    for (const { lines } of columns) {
      for (const { left, isPicture } of lines) {
        const key = Math.round(left);
        if (!isPicture) this.#counts.set(key, (this.#counts.get(key) ?? 0) + 1);
      }
    }
    this.#most = Math.max(0, ...this.#counts.values());
  }

  isCommon(left: number): boolean {
    const key = Math.round(left);
    const count = [key - 1, key, key + 1].reduce(
      (sum, place) => sum + (this.#counts.get(place) ?? 0),
      0,
    );
    return count >= Math.max(LEAST_LINES, EDGE_SHARE * this.#most);
  }
}

/** A column with fewer lines than this does not say where its right edge is. */
const LEAST_LINES = 4;

/** Finds the edges of each column. Short columns take them from similar ones. */
function edgesOf(columns: readonly Column[]): Edges[] {
  const counts = new StartCounts(columns);
  const own = columns.map(({ lines }) => {
    const texts = lines.filter(({ isPicture }) => !isPicture);
    const lefts = texts.map(({ left }) => left);
    const common = lefts.filter((left) => counts.isCommon(left));
    return {
      left: Math.min(...(common.length > 0 ? common : lefts)),
      right: Math.max(...texts.map(({ right }) => right)),
      count: texts.length,
    };
  });
  return own.map((edges) => {
    if (edges.count >= LEAST_LINES) return edges;
    const similar = own
      .filter(
        ({ left, right, count }) =>
          count >= LEAST_LINES &&
          Math.abs(left - edges.left) <= SAME_EDGE &&
          right >= edges.right - SAME_EDGE,
      )
      .map(({ right }) => right);
    return { ...edges, right: similar.length > 0 ? Math.min(...similar) : edges.right };
  });
}

/** @returns How wide the first word of a line is, more or less. */
export function firstWordWidth(line: Line): number {
  const text = textOf(line).trimStart();
  const word = /^\S+/.exec(text)?.[0].length ?? 0;
  return ((line.right - line.left) * word) / Math.max(1, text.length);
}

/** The place where text stops at the right of a line: the edge or a picture. */
function limitOf(line: Line, edges: Edges, lines: readonly Line[]): number {
  const beside = lines.filter(
    (other) =>
      other.isPicture &&
      other.left >= line.right - SAME_EDGE &&
      other.top < line.bottom &&
      other.bottom > line.top,
  );
  return Math.min(edges.right, ...beside.map(({ left }) => left - line.size));
}

/** What the reader of a column knows when it decides about a line. */
interface Context {
  readonly edges: Edges;
  readonly lines: readonly Line[];
  /** The usual distance between lines of each size, in this column. */
  readonly step: (size: number) => number;
  readonly hangs: boolean;
}

/** Whether the first word of the next line has space at the end of a line. */
function isShort(line: Line, next: Line, { edges, lines }: Context): boolean {
  const space = limitOf(line, edges, lines) - line.right;
  return space > firstWordWidth(next) + 0.35 * line.size;
}

function isIndentedLine(line: Line, edges: Edges): boolean {
  return line.left - edges.left > INDENT * line.size;
}

function isHeadingLike(line: Line, style: Style): boolean {
  return line.size > 1.12 * style.size || isBoldLine(line);
}

/** Decides whether a line starts another paragraph than the line before it. */
function startsNew(
  before: Line,
  line: Line,
  isAllBold: boolean,
  context: Context,
  style: Style,
): boolean {
  if (before.isPicture || line.isPicture) return true;
  const step = context.step(Math.max(line.size, before.size));
  const distance = (line.baseline - before.baseline) / step;
  if (!isNear(line.size, before.size)) return true;
  const [end, start] = [textOf(before).trim(), textOf(line).trim()];
  const isLowercase = MIDDLE.test(start);
  const isSentence = !isLowercase && END_OF_SENTENCE.test(end);
  // A sentence that goes on needs a very short line before it.
  const short =
    isShort(before, line, context) &&
    (!isLowercase ||
      END_OF_SENTENCE.test(end) ||
      context.edges.right - before.right >
        CLEARLY_SHORT * (context.edges.right - context.edges.left));
  if (isHeadingLike(before, style) && isHeadingLike(line, style)) {
    return distance > WIDE || isBoldLine(before) !== isBoldLine(line);
  }
  if (isBoldLine(before) !== isBoldLine(line) && (short || distance > 1.1)) return true;
  // A bold title can fill its line, or come after a full one. The text after it starts with a
  // capital letter.
  if (isBoldLine(line) && !isBoldLine(before) && isSentence) return true;
  if (isAllBold && !isBoldLine(line) && !isLowercase && !isSentence) return true;
  if (distance > (isLowercase && !short ? VERY_WIDE : WIDE)) return true;
  const move = line.left - before.left;
  if (Math.abs(move) > SAME_EDGE && Math.abs(line.right - before.right + move) < 2 * SAME_EDGE)
    return false;
  const indent = INDENT * line.size;
  if (context.hangs) {
    return !isIndentedLine(line, context.edges) && (short || isIndentedLine(before, context.edges));
  }
  if (move > indent && !before.hasDropCap && isIndentedLine(line, context.edges)) return true;
  // Two paragraphs of one line in a row, as in a conversation.
  if (Math.abs(move) < SAME_EDGE && isSentence && isIndentedLine(line, context.edges)) return true;
  return short;
}

/**
 * Whether the first line of each paragraph is at the edge and the others are not, as in a
 * bibliography. Then the line before an indented one is almost always full.
 */
function hangsIn(lines: readonly Line[], edges: Edges, context: Omit<Context, "hangs">): boolean {
  let [full, all] = [0, 0];
  for (const [index, line] of lines.slice(1).entries()) {
    const before = lines[index];
    if (!before || line.isPicture || before.isPicture) continue;
    if (!isIndentedLine(line, edges) || isIndentedLine(before, edges)) continue;
    all += 1;
    if (!isShort(before, line, { ...context, hangs: false })) full += 1;
  }
  return all >= 3 && full >= 0.85 * all;
}

/** Finds the usual distance between lines of each size of a column. */
function stepsOf(lines: readonly Line[], style: Style): (size: number) => number {
  const known = new Map<number, number>();
  return (size) => {
    const key = Math.round(size * 4);
    const found = known.get(key);
    if (found !== undefined) return found;
    const steps = lines.slice(1).flatMap((line, index) => {
      const before = lines[index];
      if (!before || !isNear(line.size, size) || !isNear(before.size, size)) return [];
      return [[(line.baseline - before.baseline) / size, 1] as const];
    });
    const own = steps.length >= LEAST_LINES ? mostCommon(steps, 0.03) : null;
    const step = size * Math.min(own ?? style.leading, 1.25 * style.leading);
    known.set(key, step);
    return step;
  };
}

/**
 * Cuts the columns of the book in paragraphs.
 *
 * @param pages - The columns of each page, in their order.
 * @param style - The usual text of the book.
 * @returns The parts of each column, in their order.
 */
export function toParagraphs(pages: readonly (readonly Column[])[], style: Style): Part[][] {
  const columns = pages.flatMap((inside, page) => inside.map((column) => ({ column, page })));
  const edges = edgesOf(columns.map(({ column }) => column));
  return columns.map(({ column: { lines }, page }, index) => {
    const place = edges[index] ?? { left: 0, right: 0 };
    const base = { edges: place, lines, step: stepsOf(lines, style) };
    const context: Context = { ...base, hangs: hangsIn(lines, place, base) };
    const groups: Line[][] = [];
    for (const line of lines) {
      const last = groups.at(-1);
      const before = last?.at(-1);
      if (last && before && !startsNew(before, line, last.every(isBoldLine), context, style))
        last.push(line);
      else groups.push([line]);
    }
    return groups.map((group, at) =>
      toPart(group, page, context, groups[at - 1]?.at(-1), groups[at + 1]?.[0]),
    );
  });
}

function toPart(
  lines: readonly Line[],
  page: number,
  context: Context,
  before: Line | undefined,
  after: Line | undefined,
): Part {
  const [first, last] = [lines[0], lines.at(-1)];
  if (!first || !last) throw new Error("A paragraph has no lines");
  if (first.isPicture) return { page, box: first };
  const step = context.step(first.size);
  const isFar = (upper: Line | undefined, lower: Line | undefined) =>
    !upper ||
    !lower ||
    upper.isPicture ||
    lower.isPicture ||
    lower.baseline - upper.baseline > 1.15 * step;
  const space = limitOf(last, context.edges, context.lines) - last.right;
  return {
    lines,
    page,
    size: first.size,
    isBold: lines.every(isBoldLine),
    isIndented: !context.hangs && isIndentedLine(first, context.edges) && !first.hasDropCap,
    space,
    isApart: isFar(before, first) && isFar(last, after),
  };
}
