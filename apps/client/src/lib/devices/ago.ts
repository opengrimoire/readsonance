const MINUTE_MS = 60_000;
/** How many of a unit make one of the next. The last one has no end. */
const UNITS = [
  { unit: "minute", most: 60 },
  { unit: "hour", most: 24 },
  { unit: "day", most: Infinity },
] as const;

/**
 * Writes how long ago something was, such as "3 minutes ago".
 *
 * @param then - When it was, in milliseconds since 1970.
 * @param now - The time now.
 * @param language - The language of the text.
 * @returns The text, or `null` when it was less than a minute ago.
 */
export function ago(then: number, now: number, language: string): string | null {
  let count = Math.floor((now - then) / MINUTE_MS);
  if (count < 1) return null;
  const format = new Intl.RelativeTimeFormat(language, { numeric: "always" });
  for (const { unit, most } of UNITS) {
    if (count < most) return format.format(-count, unit);
    count = Math.floor(count / most);
  }
  return null;
}
