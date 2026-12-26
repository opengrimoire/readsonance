import type { Phone } from "./types.ts";

/** The fake phone. The tests press its button and read what the app asked for. */
export class FixturePhone implements Phone {
  readonly #listeners = new Set<() => void>();
  /** The last color of the bars. */
  bars: { readonly color: string; readonly isDark: boolean } | null = null;
  /** How many times the app went to the background. */
  left = 0;

  onBack = (listener: () => void): Promise<() => void> => {
    this.#listeners.add(listener);
    return Promise.resolve(() => {
      this.#listeners.delete(listener);
    });
  };

  /** Presses the back button. */
  pressBack(): void {
    for (const listener of this.#listeners) listener();
  }

  leave = (): Promise<void> => {
    this.left += 1;
    return Promise.resolve();
  };

  paintBars = (color: string, isDark: boolean): Promise<void> => {
    this.bars = { color, isDark };
    return Promise.resolve();
  };
}
