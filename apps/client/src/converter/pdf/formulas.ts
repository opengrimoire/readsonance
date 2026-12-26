import type { Line } from "./lines.ts";
import { lettersOf, textOf } from "./lines.ts";
import type { Box } from "./page.ts";
import { around, shared, withMargin } from "./page.ts";

/** The share of the signs of a formula, against all its letters. */
const LEAST_SIGNS = 0.3;
/** The letters of a formula on one line. */
const MOST_LETTERS = 90;
/** The number at the side of a formula, such as (12) or (3a). */
const NUMBER = /^[([]\s*(?:[A-Z]\.?)?\d{1,3}(?:\.\d{1,3})*[a-z]?\s*[)\]]$/;
/** Three letters in a row with the look of the text are a word. */
const WORD = /\p{L}{4,}/gu;
/** Names that are common in formulas. */
const NAMES =
  /^(?:sinh?|cosh?|tanh?|logs?|exp|lim|max|min|mean|with|where|donde|para|else|otherwise)$/i;
/** How far the parts of a formula are from each other, in sizes of the text. */
const BESIDE = 4;
/** The widest space inside a line of text, in sizes of the text. A gutter is wider. */
const WIDE_SPACE = 1.5;
const REACH = 0.7;
/** Two lines with edges nearer than this, in points, start at the same place. */
const SAME_EDGE = 1.5;
/** The largest distance between two lines of a paragraph, for a size of 1. */
const USUAL_LEADING = 1.4;
/** The free space around a formula, for letters that lean out of their place. */
const MARGIN = 0.2;

function signsOf({ pieces }: Line): number {
  return pieces
    .filter(({ isMath, shift }) => isMath || shift !== null)
    .reduce((sum, { text }) => sum + text.replace(/\s/g, "").length, 0);
}

function hasWords(line: Line): boolean {
  return (textOf(line).match(WORD) ?? []).some((word) => !NAMES.test(word));
}

function isSameRow(first: Line, second: Line): boolean {
  return Math.abs(first.baseline - second.baseline) <= 0.6 * Math.max(first.size, second.size);
}

/** Whether a line has mostly signs, or an equal sign and a number at its side. */
function isFormula(line: Line, lines: readonly Line[], size: number): boolean {
  const text = textOf(line).trim();
  const isNumber = NUMBER.test(text);
  if (line.isPicture || isNumber || lettersOf(text) > MOST_LETTERS || hasWords(line)) return false;
  const beside = lines.filter((other) => other !== line && isSameRow(line, other));
  // A wide space can cut a line of normal text just before a sign.
  const isInText = beside.some(
    (other) =>
      hasWords(other) &&
      other.left < line.right + WIDE_SPACE * size &&
      other.right > line.left - WIDE_SPACE * size,
  );
  if (isInText) return false;
  const hasNumber = beside.some((other) => NUMBER.test(textOf(other).trim()));
  if (hasNumber && /[=<>≤≥≈∼∝→⇌≡]/.test(text)) return true;
  // A line of numbers in the middle of a paragraph starts where the line over it starts.
  const goesOn = lines.some(
    (other) =>
      hasWords(other) &&
      Math.abs(other.left - line.left) <= SAME_EDGE &&
      Math.abs(other.baseline - line.baseline) <= USUAL_LEADING * line.size &&
      other !== line,
  );
  if (goesOn) return false;
  const signs = signsOf(line);
  return (
    signs >= 2 &&
    signs > LEAST_SIGNS * text.replace(/\s/g, "").length &&
    /[^\p{N}\s.,()]/u.test(text)
  );
}

function isNear(first: Box, second: Box, across: number, down: number): boolean {
  const { left, top, right, bottom } = shared(first, second);
  return right - left >= -across && bottom - top >= -down;
}

/**
 * Finds the formulas that are outside the lines of the text. They stay as pictures, because their
 * letters say nothing without their places.
 *
 * @param lines - The lines of a page, cut at each wide space.
 * @param size - The size of the text of the book.
 * @returns The places of the formulas, with their numbers.
 */
export function findFormulas(lines: readonly Line[], size: number): Box[] {
  const groups: Line[][] = [];
  for (const line of lines.filter((candidate) => isFormula(candidate, lines, size))) {
    const near = groups.filter((group) => isNear(around(group), line, BESIDE * size, 0.3 * size));
    for (const group of near) groups.splice(groups.indexOf(group), 1);
    groups.push([...near.flat(), line]);
  }
  return groups.flatMap((group) => {
    const parts = [...group];
    // Limits and the parts of a fraction are small pieces over and under the rest.
    for (let isGrowing = true; isGrowing;) {
      const box = around(parts);
      const more = lines.filter(
        (line) =>
          !parts.includes(line) &&
          !line.isPicture &&
          !hasWords(line) &&
          lettersOf(textOf(line)) <= MOST_LETTERS / 3 &&
          (isNear(box, line, 0, -0.2 * size) || isNear(box, line, REACH * size, -0.5 * size)),
      );
      parts.push(...more);
      isGrowing = more.length > 0;
    }
    if (parts.length === 1 && lettersOf(textOf(group[0] as Line)) < 2) return [];
    const place = around(parts);
    const isInText = lines.some(
      (line) =>
        hasWords(line) &&
        line.baseline > place.top &&
        line.baseline < place.bottom &&
        line.left < place.right + WIDE_SPACE * size &&
        line.right > place.left - WIDE_SPACE * size,
    );
    if (isInText) return [];
    const numbers = lines.filter(
      (line) =>
        !parts.includes(line) &&
        NUMBER.test(textOf(line).trim()) &&
        group.some((part) => isSameRow(part, line)),
    );
    return [withMargin(around([...parts, ...numbers]), MARGIN * size)];
  });
}
