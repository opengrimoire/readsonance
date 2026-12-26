import type { Column } from "./columns.ts";
import type { Line, Piece } from "./lines.ts";
import { textOf } from "./lines.ts";
import type { PageContent } from "./page.ts";
import { around } from "./page.ts";

/** A note as the page has it. */
export interface PageNote {
  readonly label: string;
  /** The page of its mark. */
  readonly page: number;
  readonly lines: readonly Line[];
}

/** What stays of the pages after the notes have their own place. */
export interface Separated {
  readonly pages: readonly (readonly Column[])[];
  /** The notes of the book in their order. */
  readonly notes: readonly PageNote[];
}

/** The size of the text of a note against the book. */
const SMALLER = 0.95;
/** A space before the notes larger than this, in lines, separates them from the text. */
const APART = 1.45;
const LABEL = /^\s*[[(]?(\d{1,3}|[*†‡§¶]{1,3}|[a-z])[.)\]]?(?=\s|\p{Lu}|["“«—¡¿']|$)/u;
const RAISED_LABEL = /^[[(]?(\d{1,3}|[*†‡§¶]{1,3}|[a-z])[)\]]?$/;

/** @returns The sign of a note in raised text, such as `12` or `*`. */
export function raisedLabel(piece: Piece): string | null {
  if (piece.shift !== "up") return null;
  return RAISED_LABEL.exec(piece.text.trim())?.[1] ?? null;
}

/** The sign at the start of a line, if it has one. */
function labelOf(line: Line): { label: string; isRaised: boolean } | null {
  const [first] = line.pieces;
  if (!first) return null;
  const raised = raisedLabel(first);
  if (raised !== null) return { label: raised, isRaised: true };
  const label = LABEL.exec(textOf(line))?.[1];
  return label === undefined ? null : { label, isRaised: false };
}

function withoutLabel(line: Line): Line {
  const [first, ...rest] = line.pieces;
  if (!first) return line;
  if (raisedLabel(first) !== null) return { ...line, pieces: rest };
  return {
    ...line,
    pieces: [{ ...first, text: first.text.replace(LABEL, "").trimStart() }, ...rest],
  };
}

/** The small lines at the end of a column, and the rest. */
function tailOf({ lines }: Column, size: number): number {
  let start = lines.length;
  while (start > 0) {
    const line = lines[start - 1];
    if (!line || line.isPicture || line.size >= SMALLER * size) break;
    start -= 1;
  }
  return start;
}

/**
 * Takes the notes from the end of the pages.
 *
 * @param pages - The columns of each page.
 * @param contents - The pages, for the lines that separate the notes.
 * @param size - The size of the text of the book.
 * @returns The columns without notes, and the notes.
 */
export function separateNotes(
  pages: readonly (readonly Column[])[],
  contents: readonly PageContent[],
  size: number,
): Separated {
  const notes: { label: string; page: number; lines: Line[] }[] = [];
  /** Whether the last note can go on in the next column or page. */
  let isOpen = false;
  /** The marks of the page before that have no note yet. */
  let waiting = new Set<string>();
  const rest = pages.map((columns, page) => {
    const tails = columns.map((column) => tailOf(column, size));
    const own = new Set(
      columns.flatMap(({ lines }, index) =>
        lines
          .slice(0, tails[index])
          .flatMap(({ pieces }) => pieces.map(raisedLabel).filter((label) => label !== null)),
      ),
    );
    const [late, found] = [waiting, new Set<string>()];
    let hasNotes = false;
    const kept = columns.map((column, index) => {
      const from = tails[index] ?? column.lines.length;
      const tail = column.lines.slice(from);
      const [first] = tail;
      if (!first) return column;
      const isMarked = (line: Line) => {
        const label = labelOf(line)?.label;
        return label !== undefined && (own.has(label) || late.has(label));
      };
      const start = tail.findIndex(isMarked);
      const before = column.lines[from - 1];
      const isApart =
        !before ||
        before.isPicture ||
        first.baseline - before.baseline > APART * 1.2 * first.size ||
        hasRule(contents[page], before, first);
      const continues =
        isOpen && !hasNotes && isApart && (start > 0 || start < 0) && notes.length > 0;
      const isFirstPart =
        continues && (before !== undefined || hasRule(contents[page], null, first));
      if (start < 0 && !isFirstPart) return column;
      const cut = isFirstPart ? 0 : start;
      hasNotes = true;
      for (const line of tail.slice(cut)) {
        const label = isMarked(line) ? labelOf(line) : null;
        if (label) {
          // A note that did not fit on its page is at the start of the notes of the next one.
          const isLate = late.has(label.label) && !found.has(label.label);
          notes.push({
            label: label.label,
            page: isLate ? page - 1 : page,
            lines: [withoutLabel(line)],
          });
          if (isLate) late.delete(label.label);
          else found.add(label.label);
        } else notes.at(-1)?.lines.push(line);
      }
      const lines = column.lines.slice(0, from + cut);
      return { ...(lines.length > 0 ? around(lines) : column), lines };
    });
    isOpen = hasNotes;
    waiting = new Set([...own].filter((label) => !found.has(label)));
    return kept.filter(({ lines }) => lines.length > 0);
  });
  return { pages: rest, notes };
}

/** Whether a line is drawn between the text and the notes. */
function hasRule(page: PageContent | undefined, before: Line | null, first: Line): boolean {
  const top = before ? before.baseline : first.top - 2 * first.size;
  return (
    page?.shapes.some(
      ({ kind, top: at, left, right }) =>
        kind === "rule" &&
        at > top &&
        at < first.baseline &&
        right - left > 2 * first.size &&
        left < first.right &&
        right > first.left,
    ) ?? false
  );
}
