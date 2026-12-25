import type { Backend } from "./backend/types.ts";
import type { PageColors, ReadingStyle } from "./reader/style.ts";
import { DEFAULT_STYLE, readStyle } from "./reader/style.ts";

/** The choices of the person about how the app looks. It is the only owner of them. */
export class Preferences {
  readonly #backend: Backend;
  #style = $state<ReadingStyle>(DEFAULT_STYLE);

  /** @param backend - Where the choices stay. */
  constructor(backend: Backend) {
    this.#backend = backend;
  }

  /** How the person wants to read. */
  get style(): ReadingStyle {
    return this.#style;
  }

  /** Reads the choices of the last session. */
  async load(): Promise<void> {
    this.#show(readStyle(await this.#backend.readSetting("reading")));
  }

  /**
   * Changes a part of the style and keeps it.
   *
   * @param change - The new values.
   */
  async change(change: Partial<ReadingStyle>): Promise<void> {
    const style = { ...this.#style, ...change };
    this.#show(style);
    await this.#backend.saveSetting("reading", style);
  }

  #show(style: ReadingStyle): void {
    document.documentElement.dataset["theme"] = style.theme;
    this.#style = style;
  }
}

/** Reads the colors of the current theme, for the pages of a book. */
export function pageColors(): PageColors {
  const tokens = getComputedStyle(document.documentElement);
  const read = (name: string): string => tokens.getPropertyValue(name).trim();
  return { text: read("--text"), surface: read("--surface"), accent: read("--accent") };
}
