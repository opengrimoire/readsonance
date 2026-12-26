/** Small changes that every text of a book needs. */

/** Characters that XML does not allow. */
// eslint-disable-next-line no-control-regex -- These characters are what it looks for.
const WRONG = /[\0-\x08\x0b\x0c\x0e-\x1f\ufffe\uffff]/g;
const ESCAPES: Readonly<Record<string, string>> = {
  "&": "&amp;",
  "<": "&lt;",
  ">": "&gt;",
  '"': "&quot;",
};

/** @param text - A text of the original. @returns It on one line, or `null` when it is empty. */
export function oneLine(text: string | null | undefined): string | null {
  return text?.replace(/\s+/g, " ").trim() || null;
}

/**
 * @param text - A text, never markup: without a character, other markup can appear.
 * @returns It without the characters that XML does not allow.
 */
export function validText(text: string): string {
  return text.replace(WRONG, "").toWellFormed();
}

/** @param text - Any text. @returns It as the content of an element or of an attribute. */
export function escapeXml(text: string): string {
  return validText(text).replace(/[&<>"]/g, (sign) => ESCAPES[sign] ?? sign);
}
