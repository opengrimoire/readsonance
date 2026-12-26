/** Small changes that every text of a book needs. */

/** Characters that XML does not allow, also when they are written as numbers. */
const WRONG =
  // eslint-disable-next-line no-control-regex -- These characters are what it looks for.
  /[\0-\x08\x0b\x0c\x0e-\x1f\ufffe\uffff]|&#(?:x0*(?:[0-8bcef]|1[0-9a-f])|0*(?:[0-8]|1[124-9]|2\d|3[01]));/gi;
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

/** @param xml - Markup. @returns It without the characters that XML does not allow. */
export function validXml(xml: string): string {
  return xml.replace(WRONG, "").toWellFormed();
}

/** @param text - Any text. @returns It as the content of an element or of an attribute. */
export function escapeXml(text: string): string {
  return text.replace(/[&<>"]/g, (sign) => ESCAPES[sign] ?? sign);
}
