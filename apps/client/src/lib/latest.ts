/**
 * Saves a value that changes often. Only one save runs at a time, so an older value never comes
 * after a newer one. While it runs, only the newest value waits.
 */
export class Latest<Value extends object> {
  readonly #save: (value: Value) => Promise<void>;
  readonly #failed: (reason: unknown) => void;
  #waiting: Value | null = null;
  #isSaving = false;

  /**
   * @param save - Saves one value.
   * @param failed - Gets the reason when a value was not saved.
   */
  constructor(save: (value: Value) => Promise<void>, failed: (reason: unknown) => void) {
    this.#save = save;
    this.#failed = failed;
  }

  /** @param value - The newest value. */
  set(value: Value): void {
    this.#waiting = value;
    if (!this.#isSaving) void this.#saveAll();
  }

  async #saveAll(): Promise<void> {
    this.#isSaving = true;
    while (this.#waiting) {
      const value = this.#waiting;
      this.#waiting = null;
      try {
        await this.#save(value);
      } catch (reason) {
        this.#failed(reason);
      }
    }
    this.#isSaving = false;
  }
}
