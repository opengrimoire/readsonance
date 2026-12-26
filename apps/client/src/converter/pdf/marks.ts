/** The marks that the converter of PDF files leaves where each page of the original starts. */

const MARK = /^p-([1-9]\d{0,5})$/;
const MARK_IN_TEXT = /\sid="p-([1-9]\d{0,5})"/g;

/** @param page - A page, from 0. @returns The ID of the place where it starts. */
export function pageId(page: number): string {
  return `p-${String(page + 1)}`;
}

/** @param id - The ID of an element. @returns The page that starts there, from 0, or `null`. */
export function pageOf(id: string): number | null {
  const number = MARK.exec(id)?.[1];
  return number === undefined ? null : Number(number) - 1;
}

/** @param text - A document of a book. @returns The last page that starts in it, or `null`. */
export function lastPage(text: string): number | null {
  const number = Array.from(text.matchAll(MARK_IN_TEXT)).at(-1)?.[1];
  return number === undefined ? null : Number(number) - 1;
}
