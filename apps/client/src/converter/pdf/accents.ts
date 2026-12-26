/** Signs that some old fonts of formulas give under the code of another letter. */
const OLD_SIGNS: ReadonlyMap<string, string> = new Map([
  ["ð", "("],
  ["Þ", ")"],
  ["¼", "="],
  ["þ", "+"],
  ["À", "−"],
  ["Â", "×"],
]);

/** Accents that stand alone, with the ones that go over a letter. */
const ACCENTS: ReadonlyMap<string, string> = new Map([
  ["\u00a8", "\u0308"],
  ["\u00b4", "\u0301"],
  ["`", "\u0300"],
  ["\u02c6", "\u0302"],
  ["\u02dc", "\u0303"],
  ["\u00b8", "\u0327"],
  ["\u02c7", "\u030c"],
  ["\u02da", "\u030a"],
]);
const ALONE =
  /(\p{L}?)( ?)([\u00a8\u00b4`\u02c6\u02dc\u00b8\u02c7\u02da]|[\u0300-\u030c\u0327])( ?)(\p{L}?)/gu;
/** The letters that take an accent in the languages of most books. */
const TAKES_ACCENT = /^[aeiouyncszgrlt\u0131]$/i;
const TAKES_DOTS = /^[aeiouy\u0131]$/i;

/** @returns The signs that a person sees, for text in a font of formulas. */
export function readSigns(text: string): string {
  return text.replace(/[ðÞ¼þÀÂ]/g, (sign) => OLD_SIGNS.get(sign) ?? sign);
}

function put(letter: string, accent: string): string | null {
  const takes = accent === "\u0308" ? TAKES_DOTS : TAKES_ACCENT;
  if (!takes.test(letter)) return null;
  // An accent goes over an "i" without a dot.
  const joined = `${letter === "\u0131" ? "i" : letter}${accent}`.normalize("NFC");
  return joined.length === 1 ? joined : null;
}

/**
 * Joins the letters and the accents that a file draws one over the other.
 *
 * @param text - The text of a line.
 * @returns The text with whole letters, such as "ü".
 */
export function joinAccents(text: string): string {
  return text.replace(
    ALONE,
    (all, before: string, gap: string, sign: string, space: string, after: string) => {
      const accent = ACCENTS.get(sign) ?? sign;
      const [first, second] = [before && put(before, accent), after && put(after, accent)];
      // The space after the accent is only the room that it takes.
      if (first && !gap && (space || !second)) return `${first}${after}`;
      if (second) return `${before}${gap}${second}`;
      return first ? `${first}${after}` : all;
    },
  );
}
