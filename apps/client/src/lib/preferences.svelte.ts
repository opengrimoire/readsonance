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
    await this.#paintBars();
  }

  /**
   * Changes a part of the style and keeps it.
   *
   * @param change - The new values.
   */
  async change(change: Partial<ReadingStyle>): Promise<void> {
    const before = this.#style;
    const style = { ...before, ...change };
    this.#show(style);
    await this.#backend.saveSetting("reading", style);
    if (style.theme !== before.theme) await this.#paintBars();
  }

  #show(style: ReadingStyle): void {
    document.documentElement.dataset["theme"] = style.theme;
    this.#style = style;
  }

  async #paintBars(): Promise<void> {
    await this.#backend.phone?.paintBars(pageColors().surface, this.#style.theme === "dark");
  }
}

/** Reads the colors of the current theme, for the pages of a book. */
export function pageColors(): PageColors {
  const tokens = getComputedStyle(document.documentElement);
  const read = (name: string): string => tokens.getPropertyValue(name).trim();
  return { text: read("--text"), surface: read("--surface"), accent: read("--accent") };
}
