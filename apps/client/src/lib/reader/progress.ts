import type { Chapter, SectionEntry } from "../backend/types.ts";
import type { Locator } from "./locator.ts";

/** Says whether a place comes before another one. */
export function isBefore(one: Locator, other: Locator): boolean {
  return (
    one.section < other.section || (one.section === other.section && one.offset < other.offset)
  );
}

/** Says whether two places are the same one. */
export function isSamePlace(one: Locator, other: Locator): boolean {
  return one.section === other.section && one.offset === other.offset;
}

/**
 * Finds the chapter of a place.
 *
 * @param chapters - The chapters, in the order of the text.
 * @param place - The place.
 * @returns The index of the last chapter that starts at the place or before it, or -1.
 */
export function chapterAt(chapters: readonly Chapter[], place: Locator): number {
  return chapters.findLastIndex((chapter) => !isBefore(place, chapter.start));
}

/**
 * Says how much of the text comes before a place, from 0 to 1.
 *
 * @param sections - The sections of the book.
 * @param section - The section of the place.
 * @param offset - Counted characters before the place, in its section.
 */
export function progressAt(
  sections: readonly SectionEntry[],
  section: number,
  offset: number,
): number {
  let before = offset;
  let total = 0;
  sections.forEach(({ length }, index) => {
    if (index < section) before += length;
    total += length;
  });
  return total === 0 ? 0 : Math.min(1, before / total);
}
