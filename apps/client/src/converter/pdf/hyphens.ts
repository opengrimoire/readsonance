import { OPS } from "pdfjs-dist/legacy/build/pdf.mjs";

const SOFT_HYPHEN = "\u00ad";
/** What the text of a page does not have, or has in other places than its drawing. */
const UNSEEN = /[\s\p{Cf}]/gu;
/** How many letters before a hyphen must be the same in the text and in the drawing. */
const SAME = 8;
/** The parts of an em in the widths of a font. */
const EM = 1000;

/** A hyphen that the text of the page lacks. */
interface Missing {
  /** The letters before it. */
  readonly before: string;
  /** Its width, for a size of 1. */
  readonly width: number;
}

interface Glyph {
  readonly unicode: string;
  readonly width: number;
}

function isGlyph(value: unknown): value is Glyph {
  return (
    typeof value === "object" &&
    value !== null &&
    "unicode" in value &&
    typeof value.unicode === "string" &&
    "width" in value &&
    typeof value.width === "number"
  );
}

/**
 * Finds the hyphens that a file calls soft ones. PDF.js draws them, but it leaves them out of the
 * text. Some programs give that name to all the hyphens of a font.
 */
export class SoftHyphens {
  /** By how many letters there are before it on the page. */
  readonly #missing = new Map<number, Missing>();
  #count = 0;

  /**
   * @param operators - What the page draws.
   */
  constructor(operators: {
    readonly fnArray: readonly number[];
    readonly argsArray: readonly unknown[];
  }) {
    let count = 0;
    let before = "";
    operators.fnArray.forEach((operator, index) => {
      if (operator !== OPS.showText) return;
      const args = operators.argsArray[index];
      const glyphs: unknown = Array.isArray(args) ? args[0] : null;
      if (!Array.isArray(glyphs)) return;
      for (const { unicode, width } of glyphs.filter(isGlyph)) {
        if (unicode === SOFT_HYPHEN) this.#missing.set(count, { before, width: width / EM });
        const letters = unicode.replace(UNSEEN, "");
        count += letters.length;
        before = (before + letters).slice(-SAME);
      }
    });
  }

  /**
   * Looks for a hyphen after a piece of text. The pieces come in their order.
   *
   * @param text - The next piece of the page, as PDF.js gives it.
   * @returns The width of the hyphen for a size of 1, or `null` without one.
   */
  after(text: string): number | null {
    const letters = text.replace(UNSEEN, "");
    this.#count += letters.length;
    const missing = this.#missing.get(this.#count);
    const same = Math.min(letters.length, missing?.before.length ?? 0);
    const isSame = same > 0 && missing?.before.slice(-same) === letters.slice(-same);
    return isSame ? missing.width : null;
  }
}
