import type { Block, Flow, Inline, Note, TextBlock } from "./blocks.ts";
import { toColumns } from "./columns.ts";
import { findFigures } from "./figures.ts";
import { findFormulas } from "./formulas.ts";
import type { Line } from "./lines.ts";
import { commonSize, END_OF_SENTENCE, lettersOf, pictureLine, textOf, toLines } from "./lines.ts";
import { raisedLabel, separateNotes } from "./notes.ts";
import type { Box, PageContent } from "./page.ts";
import { isInside } from "./page.ts";
import type { Figure, Paragraph, Part, Style } from "./paragraphs.ts";
import { firstWordWidth, isFigure, styleOf, toParagraphs } from "./paragraphs.ts";
import { withoutRepeats } from "./repeats.ts";
import { withEvenScans } from "./scans.ts";
import { findTables } from "./tables.ts";
import { seamOf, Vocabulary } from "./words.ts";

/** The share of strange letters, or of letters in other directions, of a page without sense. */
const MOST_UNKNOWN = 0.15;
const MOST_TURNED = 0.5;
/** Letters without a meaning: private ones, controls and the sign of an unknown one. */
// eslint-disable-next-line no-control-regex -- control characters are what it looks for
const UNKNOWN = /[\p{Co}\p{Cn}\u0000-\u0008\u000e-\u001f\ufffd]/gu;

/** Headings have few words. */
const MOST_HEADING_LETTERS = 180;
const MOST_HEADING_LINES = 4;
/** A title in bold is not smaller than this part of the size of the text. */
const SMALLEST_TITLE = 0.85;
const LARGER = 1.12;
const CAPTION =
  /^(?:fig(?:ures?|uras?|s?\.)|l[áa]minas?|plates?|tables?|tablas?|cuadros?|schemes?|esquemas?|gr[áa]ficos?|maps?|mapas?|illustrations?|ilustraci[óo]n(?:es)?)\s*\.?\s*(?:\d|[ivxlc]+\b)/i;
/** The start of a caption with a stop after its number, which a sentence does not have. */
const TITLED = new RegExp(`${CAPTION.source}[a-z]?[.:|]\\s`, "i");
const CHAPTER =
  /^(?:(?:chapter|cap[íi]tulo|part|parte|book|libro|section|secci[óo]n)\b.{0,16}|\d{1,3}|[ivxlc]{1,8})[.:]?$/i;

/** @returns Whether a page has text that nobody can read as text. */
function isUnreadable(page: PageContent): boolean {
  const text = page.items.map((item) => item.text).join("");
  const unknown = text.match(UNKNOWN)?.length ?? 0;
  const all = text.length + page.turned;
  return all > 0 && (unknown > MOST_UNKNOWN * all || page.turned > MOST_TURNED * all);
}

/** A paragraph of the book, perhaps with parts from several columns. */
interface Whole {
  readonly kind: "heading" | "paragraph" | "caption";
  readonly parts: Paragraph[];
}

type Element = Whole | Figure;

function firstLine(paragraph: Paragraph): Line | undefined {
  return paragraph.lines[0];
}

function wordsOf(paragraph: Paragraph): string {
  return paragraph.lines.map(textOf).join(" ").replace(/\s+/g, " ").trim();
}

/** Says what a paragraph is, from its look and its neighbors. */
function kindOf(
  paragraph: Paragraph,
  neighbors: readonly (Part | undefined)[],
  style: Style,
): Whole["kind"] {
  const text = wordsOf(paragraph);
  const letters = lettersOf(text);
  const isSmall = paragraph.size < 0.95 * style.size;
  if (TITLED.test(text)) return "caption";
  const isByPicture = neighbors.some(
    (part) => part !== undefined && isFigure(part) && isNextTo(paragraph, part),
  );
  if (CAPTION.test(text) && (isByPicture || isSmall || paragraph.lines.length <= 6))
    return "caption";
  if (isByPicture && isSmall && paragraph.isApart) return "caption";
  if (paragraph.isApart && CHAPTER.test(text)) return "heading";
  if (
    letters === 0 ||
    letters > MOST_HEADING_LETTERS ||
    paragraph.lines.length > MOST_HEADING_LINES
  ) {
    return "paragraph";
  }
  // A title in bold can be a little smaller than the text, and have no space around it. A label
  // before a text ends with a period.
  const isTitle = /\p{L}{3}/u.test(text) && !/\p{P}$/u.test(text);
  if (paragraph.isBold && isTitle && paragraph.size > SMALLEST_TITLE * style.size) return "heading";
  if (isSmall) return "paragraph";
  if (paragraph.size > LARGER * style.size) return "heading";
  if (/[,;]$/.test(text)) return "paragraph";
  if (paragraph.isBold && paragraph.isApart) return "heading";
  const isCapitals = letters >= 3 && text === text.toUpperCase() && text !== text.toLowerCase();
  if (isCapitals && paragraph.isApart && paragraph.lines.length <= 2) return "heading";
  return "paragraph";
}

function isNextTo(paragraph: Paragraph, { box }: Figure): boolean {
  const [first, last] = [firstLine(paragraph), paragraph.lines.at(-1)];
  if (!first || !last) return false;
  const reach = 3 * paragraph.size;
  const isNear =
    Math.min(Math.abs(first.top - box.bottom), Math.abs(box.top - last.bottom)) < reach;
  return isNear && first.left < box.right && first.right > box.left;
}

/** Whether a paragraph goes on in another column, or after a picture. */
function goesOn(first: Paragraph, second: Paragraph, usesIndents: boolean): boolean {
  const next = firstLine(second);
  if (!next || Math.abs(first.size - second.size) > 0.07 * first.size) return false;
  if (first.isBold !== second.isBold || second.isIndented || next.hasDropCap) return false;
  if (first.space > firstWordWidth(next) + 0.35 * first.size) return false;
  const [before, after] = [wordsOf(first), wordsOf(second)];
  if (/^\p{Ll}/u.test(after) || /[\p{L},;-]$/u.test(before)) return true;
  return usesIndents || !END_OF_SENTENCE.test(before) || first.lines.length > 1;
}

/** Puts the parts of all the columns in one list, and joins what goes on. */
function assemble(columns: readonly Part[][], style: Style): Element[] {
  const paragraphs = columns.flat().filter((part): part is Paragraph => !isFigure(part));
  const starts = paragraphs.filter(
    ({ lines, size }) => lines.length > 1 && size >= 0.95 * style.size,
  );
  const usesIndents = starts.filter(({ isIndented }) => isIndented).length > 0.4 * starts.length;
  const elements: Element[] = [];
  let open: { whole: Whole; at: number } | null = null;
  for (const parts of columns) {
    for (const [index, part] of parts.entries()) {
      if (isFigure(part)) {
        elements.push(part);
        continue;
      }
      const before = elements.at(-1);
      const caption =
        index > 0 && before && "kind" in before && before.kind === "caption" ? before : null;
      const isMore =
        part.size < 0.95 * style.size && part.size <= (caption?.parts.at(-1)?.size ?? 0);
      // The source of a picture is a small line under its caption.
      const kind = isMore ? "caption" : kindOf(part, [parts[index - 1], parts[index + 1]], style);
      const last = open?.whole.parts.at(-1);
      // Only pictures and their texts can be between the two halves of a paragraph.
      const isFree = open !== null && elements.slice(open.at + 1).every(isFloat);
      const isNewPlace =
        index === 0 || elements.length - 1 !== open?.at || parts[index - 1] !== last;
      if (
        kind === "paragraph" &&
        open &&
        last &&
        isFree &&
        isNewPlace &&
        goesOn(last, part, usesIndents)
      ) {
        open.whole.parts.push(part);
        continue;
      }
      const whole: Whole = { kind, parts: [part] };
      elements.push(whole);
      if (kind === "paragraph") open = { whole, at: elements.length - 1 };
      else if (kind === "heading") open = null;
    }
  }
  return elements;
}

function isFloat(element: Element): boolean {
  return "box" in element || element.kind === "caption";
}

/** Turns lines into text with looks, and joins the words that a line cuts. */
class Writer {
  readonly #vocabulary: Vocabulary;
  readonly #notes: ReadonlyMap<string, number>;
  readonly #started = new Set<number>();

  constructor(vocabulary: Vocabulary, notes: ReadonlyMap<string, number>) {
    this.#vocabulary = vocabulary;
    this.#notes = notes;
  }

  /** Writes the lines of a paragraph. The first text of a page has the mark of the page. */
  write(parts: readonly Pick<Paragraph, "lines" | "page">[], isNote = false): Inline[] {
    const content: Inline[] = [];
    let text = "";
    for (const { lines, page } of parts) {
      for (const line of lines) {
        const next = textOf(line);
        if (text) {
          const seam = seamOf(text, next, this.#vocabulary);
          removeEnd(content, seam.removed);
          if (seam.between) addWords(content, seam.between);
        }
        if (!isNote && !this.#started.has(page)) {
          this.#started.add(page);
          content.push({ kind: "page", page });
        }
        this.#writeLine(content, line, page);
        text = next;
      }
    }
    removeEnd(content, text.length - text.trimEnd().length);
    return content;
  }

  #writeLine(content: Inline[], line: Line, page: number): void {
    for (const piece of line.pieces) {
      const label = raisedLabel(piece);
      const note = label === null ? undefined : this.#notes.get(noteKey(page, label));
      if (label !== null && note !== undefined) {
        content.push({ kind: "note", text: label, note });
        if (/\s$/.test(piece.text)) addWords(content, " ");
        continue;
      }
      const { text, isBold, isItalic, shift } = piece;
      const last = content.at(-1);
      if (
        last?.kind === "words" &&
        last.isBold === isBold &&
        last.isItalic === isItalic &&
        last.shift === shift
      ) {
        content[content.length - 1] = { ...last, text: last.text + text };
      } else content.push({ kind: "words", text, isBold, isItalic, shift });
    }
  }
}

function noteKey(page: number, label: string): string {
  return `${String(page)} ${label}`;
}

/** Adds text with the look of the text before it. */
function addWords(content: Inline[], text: string): void {
  const last = content.at(-1);
  if (last?.kind === "words") content[content.length - 1] = { ...last, text: last.text + text };
  else content.push({ kind: "words", text, isBold: false, isItalic: false, shift: null });
}

/** Removes letters from the end of the text. */
function removeEnd(content: Inline[], count: number): void {
  const last = content.at(-1);
  if (count > 0 && last?.kind === "words") {
    content[content.length - 1] = { ...last, text: last.text.slice(0, -count) };
  }
}

/** Gives each heading a level from its size, and joins a number of a chapter with its title. */
function withLevels(elements: readonly Element[], style: Style): Map<Whole, number> {
  const headings = elements.filter(
    (element): element is Whole => "kind" in element && element.kind === "heading",
  );
  const sizeOf = ({ parts: [first] }: Whole) => Math.round((first?.size ?? 0) * 2) / 2;
  const sizes = [...new Set(headings.map(sizeOf).filter((size) => size > LARGER * style.size))]
    .sort((a, b) => b - a)
    .slice(0, 3);
  return new Map(
    headings.map((heading) => {
      const size = sizeOf(heading);
      const found = sizes.findIndex((known) => size >= known);
      return [heading, found < 0 ? Math.min(4, sizes.length + 1) : found + 1];
    }),
  );
}

function joinTitles(blocks: readonly Block[]): Block[] {
  const joined: Block[] = [];
  for (const block of blocks) {
    const before = joined.at(-1);
    if (before?.kind === "heading" && block.kind === "heading") {
      const text = before.content.map((part) => (part.kind === "words" ? part.text : "")).join("");
      if (CHAPTER.test(text.trim())) {
        const between = /[.:]$/.test(text.trim()) ? " " : ". ";
        const content = [...before.content];
        addWords(content, between);
        joined[joined.length - 1] = {
          kind: "heading",
          level: Math.min(before.level, block.level),
          content: [...content, ...block.content],
        };
        continue;
      }
    }
    joined.push(block);
  }
  return joined;
}

/** @returns The lines that are not inside a box. */
function withoutBoxes(lines: readonly Line[], boxes: readonly Box[]): Line[] {
  return lines.filter((line) => !boxes.some((box) => isInside(line, box)));
}

/**
 * Reads the text of a PDF file in the order of a person.
 *
 * @param contents - What each page has. The order of the items does not matter.
 * @returns The paragraphs, the headings, the pictures and the notes.
 */
export function toFlow(contents: readonly PageContent[]): Flow {
  const unreadable = contents.map(isUnreadable);
  const readable = withEvenScans(
    contents.map((page, index) => (unreadable[index] ? { ...page, items: [], shapes: [] } : page)),
  );
  const size = commonSize(readable.flatMap(({ items }) => items)) ?? 10;
  const illustrated = findFigures(readable, size);
  const drawn = illustrated.map(({ items }) => toLines(items));
  const tables = findTables(readable, drawn, size);
  const text = drawn.map((inside, page) => withoutBoxes(inside, tables[page] ?? []));
  const formulas = text.map((inside, page) =>
    contents[page]?.isScan ? [] : findFormulas(inside, size),
  );
  const lines = withoutRepeats(
    text.map((inside, page) => withoutBoxes(inside, formulas[page] ?? [])),
    contents.map(({ height }) => height),
    size,
  );
  const pictures = illustrated.map(({ figures }, page) => [
    ...figures,
    ...(tables[page] ?? []),
    ...(formulas[page] ?? []),
  ]);
  const columns = toColumns(
    lines.map((inside, page) => [...inside, ...(pictures[page] ?? []).map(pictureLine)]),
    size,
  );
  const separated = separateNotes(columns, readable, size);
  const style = styleOf(separated.pages.flat(), size);
  const vocabulary = new Vocabulary();
  for (const line of lines.flat()) vocabulary.add(line);
  const notes = new Map(
    separated.notes.map(({ page, label }, index) => [noteKey(page, label), index] as const),
  );
  const writer = new Writer(vocabulary, notes);
  const elements = assemble(toParagraphs(separated.pages, style), style);
  const levels = withLevels(elements, style);
  const blocks = elements.map((element): Block => {
    if ("box" in element) {
      const { left, top, right, bottom } = element.box;
      return { kind: "picture", page: element.page, box: { left, top, right, bottom } };
    }
    const { kind, parts } = element;
    return {
      kind,
      level: levels.get(element) ?? 0,
      content: writer.write(parts),
    } satisfies TextBlock;
  });
  return {
    size: style.size,
    blocks: withWholePages(joinTitles(blocks), unreadable),
    notes: separated.notes.map(({ label, lines: inside, page }): Note => ({
      label,
      content: writer.write([{ lines: inside, page }], true),
    })),
  };
}

/** The page where a block starts, or `null` when it goes on from the one before. */
function pageOf(block: Block): number | null {
  if (!("content" in block)) return block.page;
  const start = block.content.find((part) => part.kind === "page");
  return start?.page ?? null;
}

/** Puts the pages without readable text in their place. */
function withWholePages(blocks: readonly Block[], unreadable: readonly boolean[]): Block[] {
  const waiting = unreadable.flatMap((is, page) => (is ? [page] : []));
  const result: Block[] = [];
  for (const block of blocks) {
    const page = pageOf(block);
    while (page !== null && waiting[0] !== undefined && waiting[0] < page) {
      result.push({ kind: "whole-page", page: waiting.shift() ?? 0 });
    }
    result.push(block);
  }
  return [...result, ...waiting.map((page): Block => ({ kind: "whole-page", page }))];
}
