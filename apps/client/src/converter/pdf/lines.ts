import { joinAccents } from "./accents.ts";
import type { Box, TextItem } from "./page.ts";
import { around, mostCommon } from "./page.ts";

/** Text of a line with one look. */
export interface Piece extends Box {
  readonly text: string;
  readonly isBold: boolean;
  readonly isItalic: boolean;
  readonly isMath: boolean;
  readonly shift: "up" | "down" | null;
}

/** Pieces of text in a row. A line of the book has one or more, and columns cut them. */
export interface Line extends Box {
  readonly pieces: readonly Piece[];
  readonly baseline: number;
  /** The size of most of its letters. */
  readonly size: number;
  /** Whether a large first letter goes before the text, over more than one line. */
  readonly hasDropCap: boolean;
  /** Whether it is the place of a picture, which has no text. */
  readonly isPicture: boolean;
}

/** Baselines nearer than this part of the size are the same one. */
const SAME_BASELINE = 0.12;
/** A gap larger than this part of the size cuts a line, because it can be a gutter. */
const CUT = 0.62;
/** A gap larger than this part of the size is a space, when the file does not say so. */
const SPACE = 0.2;
/** The size of a raised number against its line, and how far it can be from the text. */
const SMALL = 0.9;
const NEAR = 0.45;
/** How far up or down a small letter goes, as a part of the size of its line. */
const LEAST_SHIFT = 0.08;
const MOST_SHIFT = 0.75;
/** The size of a large first letter against the text. */
const DROP_CAP = 1.7;
/** Two equal letters nearer than this part of the size are one, which looks bold. */
const DOUBLE = 0.12;
/** Digits are half as wide as their size. Raised ones that a font has are narrower than this. */
const NARROW = 0.38;

/** The signs at the end of a sentence, with the ones that close after it. */
export const END_OF_SENTENCE = /[.!?…:]["”’»)\]]*$/;

/** @returns The number of letters and digits of a text. */
export function lettersOf(text: string): number {
  return text.match(/[\p{L}\p{N}]/gu)?.length ?? 0;
}

/** @returns The text of a line. */
export function textOf(line: Line): string {
  return line.pieces.map(({ text }) => text).join("");
}

/** @returns The size that most letters have. */
export function commonSize(items: readonly { text: string; size: number }[]): number | null {
  return mostCommon(
    items.map(({ text, size }) => [size, text.length] as const),
    0.2,
  );
}

function byPlace(first: TextItem, second: TextItem): number {
  return (
    first.baseline - second.baseline ||
    first.left - second.left ||
    first.right - second.right ||
    (first.text < second.text ? -1 : Number(first.text > second.text))
  );
}

/** Removes the letters that a file writes two times in the same place. */
function withoutDoubles(items: readonly TextItem[]): TextItem[] {
  const kept: TextItem[] = [];
  for (const item of items) {
    const isDouble = kept
      .slice(-12)
      .some(
        (other) =>
          other.text === item.text &&
          Math.abs(other.left - item.left) < DOUBLE * item.size &&
          Math.abs(other.baseline - item.baseline) < DOUBLE * item.size,
      );
    if (!isDouble) kept.push(item);
  }
  return kept;
}

/** Items on one baseline, from left to right. */
interface Row {
  readonly baseline: number;
  readonly items: TextItem[];
}

function toRows(items: readonly TextItem[]): Row[] {
  const rows: Row[] = [];
  for (const item of items) {
    const row = rows
      .slice(-6)
      .findLast(
        ({ baseline, items: [first] }) =>
          first !== undefined &&
          Math.abs(baseline - item.baseline) <= SAME_BASELINE * Math.min(first.size, item.size),
      );
    if (row) row.items.push(item);
    else rows.push({ baseline: item.baseline, items: [item] });
  }
  for (const { items: inside } of rows) inside.sort((a, b) => a.left - b.left || byPlace(a, b));
  return rows;
}

/** Items that are near each other, before they are a line. */
interface Group {
  items: TextItem[];
  baseline: number;
  size: number;
}

function toGroups(rows: readonly Row[]): Group[] {
  return rows.flatMap(({ items }) => {
    const groups: TextItem[][] = [];
    for (const item of items) {
      const last = groups.at(-1);
      const before = last?.at(-1);
      const reach = CUT * Math.max(item.size, before?.size ?? 0);
      if (last && before && item.left - before.right <= reach) last.push(item);
      else groups.push([item]);
    }
    return groups.map((inside) => ({
      items: inside,
      size: commonSize(inside) ?? 0,
      baseline:
        mostCommon(
          inside.map((item) => [item.baseline, item.text.length] as const),
          0.5,
        ) ?? 0,
    }));
  });
}

/** Puts raised and lowered letters in the line that they belong to. */
function withShifted(groups: readonly Group[]): Group[] {
  const taken = new Set<Group>();
  // The smallest ones go first, because a raised letter can have another one.
  for (const small of [...groups].sort((a, b) => a.size - b.size)) {
    const box = around(small.items);
    let best: { group: Group; distance: number } | null = null;
    for (const group of groups) {
      if (group === small || taken.has(group) || small.size > SMALL * group.size) continue;
      const shift = Math.abs(small.baseline - group.baseline) / group.size;
      if (shift < LEAST_SHIFT || shift > MOST_SHIFT) continue;
      const place = around(group.items);
      const distance = Math.max(box.left - place.right, place.left - box.right, 0);
      if (distance > NEAR * group.size) continue;
      if (!best || distance < best.distance) best = { group, distance };
    }
    if (best) {
      best.group.items = [...best.group.items, ...small.items];
      taken.add(small);
    }
  }
  return groups.filter((group) => !taken.has(group));
}

/** Joins two groups of one row that a raised letter was between. */
function withBridges(groups: readonly Group[]): Group[] {
  const joined: Group[] = [];
  const ordered = [...groups].sort(
    (a, b) => a.baseline - b.baseline || around(a.items).left - around(b.items).left,
  );
  for (const group of ordered) {
    const left = around(group.items).left;
    const other = joined
      .slice(-8)
      .findLast(
        ({ baseline, size, items }) =>
          Math.abs(baseline - group.baseline) <= SAME_BASELINE * size &&
          Math.abs(left - around(items).right) <= CUT * Math.max(size, group.size),
      );
    if (other) {
      other.items = [...other.items, ...group.items];
      other.size = commonSize(other.items) ?? other.size;
    } else {
      joined.push({ ...group });
    }
  }
  return joined;
}

/**
 * Whether an item is a number of a note that a font draws raised. Its letters are narrow ones that
 * stand on the line, and it touches the text before it.
 */
function isRaisedByFont(item: TextItem, before: TextItem | null): boolean {
  if (!before || item.isAfterSpace || !/^\d{1,3}$/.test(item.text)) return false;
  const width = (item.right - item.left) / (item.text.length * item.size);
  return (
    width < NARROW &&
    Math.abs(item.left - before.right) < DOUBLE * item.size &&
    /[\p{L}\p{P}]$/u.test(before.text)
  );
}

function shiftOf(item: TextItem, baseline: number, size: number): Piece["shift"] {
  if (item.size > SMALL * size) return null;
  const shift = (item.baseline - baseline) / size;
  return shift < -LEAST_SHIFT ? "up" : shift > LEAST_SHIFT ? "down" : null;
}

/** Puts a lowered letter before the raised one over it, as in a formula. */
function putLowFirst(items: TextItem[], baseline: number, size: number): void {
  for (const [index, high] of items.entries()) {
    const low = items[index + 1];
    if (!low || low.left - high.left > NEAR * size || low.left >= high.right) continue;
    if (shiftOf(high, baseline, size) !== "up" || shiftOf(low, baseline, size) !== "down") continue;
    items[index] = low;
    items[index + 1] = high;
  }
}

/**
 * Makes one line of items or lines that are in a row.
 *
 * @param items - The items, in any order.
 * @param baseline - Where the text stands.
 * @param size - The size of the text.
 * @returns The line, with spaces where the page has them.
 */
function toLine(items: readonly TextItem[], baseline: number, size: number): Line {
  const letters = items.map((item) => [Number(item.isRtl), item.text.length] as const);
  const isRtl = mostCommon(letters, 0.5) === 1;
  const ordered = [...items].sort((a, b) =>
    isRtl ? b.right - a.right || byPlace(a, b) : a.left - b.left || byPlace(a, b),
  );
  putLowFirst(ordered, baseline, size);
  const pieces: Piece[] = [];
  let before: TextItem | null = null;
  for (const item of ordered) {
    const gap = before ? (isRtl ? before.left - item.right : item.left - before.right) : 0;
    const last = pieces.at(-1);
    const hasSpace = last !== undefined && /\s$/.test(last.text);
    const needsSpace =
      before !== null &&
      !hasSpace &&
      !/^\s/.test(item.text) &&
      (item.isAfterSpace || gap > SPACE * Math.min(size, Math.max(item.size, before.size)));
    const look = {
      isBold: item.font.isBold,
      isItalic: item.font.isItalic,
      isMath: item.font.isMath,
      shift: isRaisedByFont(item, before) ? "up" : shiftOf(item, baseline, size),
    };
    const text = item.text.replace(/\s+/g, " ");
    if (
      last &&
      last.isBold === look.isBold &&
      last.isItalic === look.isItalic &&
      last.isMath === look.isMath &&
      last.shift === look.shift
    ) {
      pieces[pieces.length - 1] = {
        ...last,
        ...around([last, item]),
        text: `${last.text}${needsSpace ? " " : ""}${text}`,
      };
    } else {
      if (last && needsSpace) pieces[pieces.length - 1] = { ...last, text: `${last.text} ` };
      pieces.push({ ...around([item]), ...look, text });
    }
    before = item;
  }
  const whole = pieces.map((piece) => ({ ...piece, text: joinAccents(piece.text) }));
  return { ...around(items), pieces: whole, baseline, size, hasDropCap: false, isPicture: false };
}

/**
 * Finds the pieces of lines of a page. A column never shares one with the next column.
 *
 * @param items - The text of the page, in any order.
 * @returns The lines from top to bottom.
 */
export function toLines(items: readonly TextItem[]): Line[] {
  const sorted = withoutDoubles([...items].sort(byPlace));
  const body = commonSize(sorted) ?? 0;
  const isDropCap = (item: TextItem) =>
    item.size > DROP_CAP * body && /^["“«‘¡¿]?\p{Lu}['’]?$/u.test(item.text.trim());
  const caps = sorted.filter(isDropCap);
  const groups = withBridges(
    withShifted(toGroups(toRows(sorted.filter((item) => !isDropCap(item))))),
  );
  const lines = groups.map(({ items: inside, baseline, size }) => toLine(inside, baseline, size));
  for (const cap of caps) addDropCap(lines, cap);
  return lines.sort((a, b) => a.baseline - b.baseline || a.left - b.left);
}

/** Gives a large first letter to the first line at its side. */
function addDropCap(lines: Line[], cap: TextItem): void {
  const beside = lines
    .map((line, index) => ({ line, index }))
    .filter(
      ({ line }) =>
        line.left > cap.left &&
        line.left - cap.right < 2 * line.size &&
        line.right > cap.right &&
        line.bottom > cap.top &&
        line.baseline <= cap.baseline + SPACE * line.size &&
        line.size < cap.size,
    )
    .sort((a, b) => a.line.baseline - b.line.baseline);
  const [first] = beside;
  if (!first || beside.length < 2) {
    lines.push(toLine([cap], cap.baseline, cap.size));
    return;
  }
  for (const { line, index } of beside) lines[index] = { ...line, left: cap.left };
  const { line, index } = first;
  const letter: Piece = {
    ...around([cap]),
    text: cap.text.trim(),
    isBold: false,
    isItalic: false,
    isMath: false,
    shift: null,
  };
  const top = Math.min(cap.top, line.top);
  lines[index] = {
    ...line,
    left: cap.left,
    top,
    pieces: [letter, ...line.pieces],
    hasDropCap: true,
  };
}

/** Makes a line for a picture, so that it has a place among the text. */
export function pictureLine(box: Box): Line {
  return {
    ...around([box]),
    pieces: [],
    baseline: box.bottom,
    size: 1,
    hasDropCap: false,
    isPicture: true,
  };
}

/**
 * Joins the pieces of a line that are in one column, such as a number and its title.
 *
 * @param lines - Lines of one column.
 * @returns Whole lines, from top to bottom.
 */
export function joinRows(lines: readonly Line[]): Line[] {
  const rows: Line[][] = [];
  for (const line of [...lines].sort((a, b) => a.baseline - b.baseline || a.left - b.left)) {
    const row = rows
      .slice(-3)
      .findLast(
        ([first]) =>
          first !== undefined &&
          !first.isPicture &&
          !line.isPicture &&
          Math.abs(first.baseline - line.baseline) <=
            SAME_BASELINE * Math.min(first.size, line.size),
      );
    if (row) row.push(line);
    else rows.push([line]);
  }
  return rows.map((row) => {
    const [first] = row.sort((a, b) => a.left - b.left);
    if (!first || row.length === 1) return row[0] as Line;
    const longest = row.reduce((a, b) => (textOf(b).length > textOf(a).length ? b : a));
    const pieces = row.flatMap((line, index) =>
      index === row.length - 1
        ? line.pieces
        : line.pieces.map((piece, place) =>
            place === line.pieces.length - 1
              ? { ...piece, text: `${piece.text.trimEnd()} ` }
              : piece,
          ),
    );
    return {
      ...around(row),
      pieces,
      baseline: longest.baseline,
      size: longest.size,
      hasDropCap: row.some(({ hasDropCap }) => hasDropCap),
      isPicture: false,
    };
  });
}
