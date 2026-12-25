/** Work on the text of styles that a book brings. A hostile style must not make it slow. */

/** A real address never has this many spaces together. The loader is very slow with them. */
const LONG_SPACE = /\s{9}/;

/** The rest of `url(`, up to its end. Each part ends at a character that it cannot have. */
const ADDRESS = /\s{0,8}(?:"([^"\n]*)"|'([^'\n]*)'|([^\s"'()]*))\s{0,8}\)/y;

/**
 * Removes the addresses that are not allowed from a style. It also removes the ones without an end.
 *
 * The time grows only with the length of the text, whatever it contains.
 *
 * @param text - The style.
 * @param isAllowed - Says whether an address can stay.
 */
export function filterAddresses(text: string, isAllowed: (address: string) => boolean): string {
  const opening = /url\(/gi;
  let result = "";
  let copied = 0;
  for (let found = opening.exec(text); found; found = opening.exec(text)) {
    ADDRESS.lastIndex = opening.lastIndex;
    const parts = ADDRESS.exec(text);
    const end = parts ? ADDRESS.lastIndex : opening.lastIndex;
    const address = parts?.[1] ?? parts?.[2] ?? parts?.[3] ?? "";
    opening.lastIndex = end;
    if (parts && !hasLongSpace(address) && isAllowed(address)) continue;
    result += `${text.slice(copied, found.index)}none`;
    copied = end;
  }
  return copied === 0 ? text : result + text.slice(copied);
}

/** @param text - An address, or a list of them. */
export function hasLongSpace(text: string): boolean {
  return LONG_SPACE.test(text);
}
