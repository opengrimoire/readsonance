/**
 * Stable positions in a book, counted in the same way as in Rust.
 *
 * A position counts the characters of a section that carry meaning. White space, soft hyphens and
 * invisible joiners do not count. A character is a Unicode scalar value, not a UTF-16 unit. The
 * tests of both sides use the same fixtures.
 */

/** How many counted characters the context hash covers. */
export const CONTEXT_CHARACTERS = 32;

/** A place in a book that survives a new layout, another device and most changes of the file. */
export interface Locator {
  /** Index in the reading order of the book. */
  readonly section: number;
  /** Counted characters before the place, in that section. */
  readonly offset: number;
  /** Hash of the text around the place. */
  readonly context: number;
}

/**
 * Says whether a character counts for a position.
 *
 * @param code - The code point of the character.
 */
export function isCounted(code: number): boolean {
  if (code > 0xff) {
    return !(
      code === 0x1680 ||
      (code >= 0x2000 && code <= 0x200d) ||
      code === 0x2028 ||
      code === 0x2029 ||
      code === 0x202f ||
      code === 0x205f ||
      code === 0x2060 ||
      code === 0x3000 ||
      code === 0xfeff
    );
  }
  return !(
    code === 0x20 ||
    (code >= 0x09 && code <= 0x0d) ||
    code === 0x85 ||
    code === 0xa0 ||
    code === 0xad
  );
}

/** FNV-1a over the code points, as 32-bit numbers in little-endian order. */
function hashContext(codes: Uint32Array, start: number, end: number): number {
  let hash = 0x811c9dc5;
  for (let index = start; index < end; index += 1) {
    const code = codes[index] ?? 0;
    for (let shift = 0; shift < 32; shift += 8) {
      hash = Math.imul(hash ^ ((code >>> shift) & 0xff), 0x01000193);
    }
  }
  return hash >>> 0;
}

/**
 * Gives the hash of the text around a place. Near the end, the window moves back so that it keeps
 * its length.
 *
 * @param codes - All counted characters of the section.
 * @param offset - The place.
 */
export function contextAt(codes: Uint32Array, offset: number): number {
  const start = Math.min(offset, Math.max(0, codes.length - CONTEXT_CHARACTERS));
  return hashContext(codes, start, Math.min(start + CONTEXT_CHARACTERS, codes.length));
}

/**
 * Finds the offset of a context, as near as possible to where it was.
 *
 * @param codes - All counted characters of the section.
 * @param context - The hash to find.
 * @param near - Where it was.
 * @returns The offset, or `null` when the section does not have that text.
 */
export function findContext(codes: Uint32Array, context: number, near: number): number | null {
  const from = Math.min(near, codes.length);
  if (contextAt(codes, from) === context) return from;
  const last = Math.max(0, codes.length - CONTEXT_CHARACTERS);
  const furthest = Math.max(from, last);
  for (let distance = 0; distance <= furthest; distance += 1) {
    for (const start of [from - distance, from + distance]) {
      if (start >= 0 && start <= last && contextAt(codes, start) === context) return start;
    }
  }
  return null;
}
