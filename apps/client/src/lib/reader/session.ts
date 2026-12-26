/**
 * Numbers for each time that the reader opens a book. A later one is always larger, also after the
 * page of the app loads again, so the backend can ignore a command that arrives late.
 */
let last = 0;

/** @returns A number that is larger than all the numbers before. */
export function newSession(): number {
  last = Math.max(last + 1, Date.now());
  return last;
}
