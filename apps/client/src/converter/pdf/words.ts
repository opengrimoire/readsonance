import type { Line } from "./lines.ts";
import { textOf } from "./lines.ts";

const CUT_WORD = /(\p{L}[\p{L}\p{M}'’]*)([-\u2010\u00ad])\s*$/u;
const NEXT_WORD = /^\s*(\p{Ll}[\p{L}\p{M}'’]*(?:[-\u2010]\p{L}+)*)/u;
const WIDE_LETTER = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u;

/** The words of a book, which say whether a hyphen at the end of a line is a real one. */
export class Vocabulary {
  readonly #counts = new Map<string, number>();

  /** Adds the words of a line that are complete. */
  add(line: Line): void {
    const text = textOf(line).normalize("NFC").toLowerCase();
    const words = [...text.matchAll(/\p{L}[\p{L}\p{M}'’]*(?:[-\u2010]\p{L}[\p{L}\p{M}'’]*)*/gu)];
    for (const { 0: word, index } of words) {
      // A word at an edge of the line can be a part of a longer one.
      if (/^[-\u2010\u00ad]/.test(text.slice(index + word.length))) continue;
      const key = word.replaceAll("\u2010", "-");
      this.#counts.set(key, (this.#counts.get(key) ?? 0) + 1);
    }
  }

  /** @returns Whether two halves are one word, without the hyphen between them. */
  isOne(first: string, second: string): boolean {
    const [start, end] = [first, second].map((half) => half.normalize("NFC").toLowerCase());
    const joined = this.#counts.get(`${start ?? ""}${end ?? ""}`) ?? 0;
    const apart = this.#counts.get(`${start ?? ""}-${end ?? ""}`) ?? 0;
    return joined >= apart;
  }
}

/** How the text of two lines goes together. */
export interface Seam {
  /** The letters to remove from the end of the first line. */
  readonly removed: number;
  /** What goes between them. */
  readonly between: "" | " ";
}

/**
 * Decides how two lines of a paragraph go together.
 *
 * @param before - The text until the end of a line.
 * @param after - The text of the next line.
 * @param vocabulary - The words of the book.
 * @returns What to remove and what to add.
 */
export function seamOf(before: string, after: string, vocabulary: Vocabulary): Seam {
  const trimmed = before.trimEnd();
  const spaces = before.length - trimmed.length;
  if (trimmed.endsWith("\u00ad")) return { removed: spaces + 1, between: "" };
  const cut = CUT_WORD.exec(trimmed);
  const next = NEXT_WORD.exec(after);
  if (cut?.[1] !== undefined && next?.[1] !== undefined) {
    const isOne = vocabulary.isOne(cut[1], next[1]);
    return { removed: spaces + (isOne ? 1 : 0), between: "" };
  }
  const isTight =
    /[\p{L}\p{P}][—–]$/u.test(trimmed) ||
    (/[-\u2010/]$/.test(trimmed) && /^\p{L}/u.test(after) && /\p{L}[-\u2010/]$/u.test(trimmed)) ||
    (WIDE_LETTER.test(trimmed.slice(-1)) && WIDE_LETTER.test(after.trimStart().slice(0, 1)));
  return { removed: spaces, between: isTight ? "" : " " };
}
