import type { Catalog, TextKey } from "./catalog.ts";
import { en } from "./en.ts";
import { es } from "./es.ts";

/** The languages of the interface. */
export const LANGUAGES = ["en", "es"] as const;

/** A language of the interface. */
export type Language = (typeof LANGUAGES)[number];

const CATALOGS: Readonly<Record<Language, Catalog>> = { en, es };

/**
 * Chooses the first language of a list that the interface has.
 *
 * @param preferred - Language tags, such as the ones of the browser, best first.
 */
export function chooseLanguage(preferred: readonly string[]): Language {
  for (const tag of preferred) {
    const base = tag.toLowerCase().split("-")[0];
    const found = LANGUAGES.find((language) => language === base);
    if (found) return found;
  }
  return "en";
}

class Interface {
  language = $state<Language>("en");
}

/** The language that the interface shows now. */
export const current = new Interface();

/**
 * Gives a text in the current language.
 *
 * @param key - The key of the text.
 * @param values - What replaces each `{name}` of the text.
 */
export function t(key: TextKey, values: Readonly<Record<string, string | number>> = {}): string {
  return CATALOGS[current.language][key].replace(/\{(\w+)\}/g, (whole, name: string) => {
    const value = values[name];
    return value === undefined ? whole : String(value);
  });
}
