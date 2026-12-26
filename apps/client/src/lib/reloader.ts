/**
 * Keeps something from the backend new. Only one read runs at a time, and only one more waits. An
 * answer from before the last action of the person is never shown.
 */
export class Reloader {
  readonly #load: (isCurrent: () => boolean) => Promise<void>;
  readonly #failed: (reason: unknown) => void;
  #isLoading = false;
  /** Something changed after the start of the last read. */
  #isStale = false;
  /** It changes with each action of the person. */
  #actions = 0;
  /** The choices that the backend still stores. */
  #saving = 0;
  #lastSave: Promise<void> = Promise.resolve();
  #isClosed = false;

  /**
   * @param load - Reads everything. After each answer, it asks whether the answer can be shown.
   * @param failed - Gets the errors of reads and saves.
   */
  constructor(
    load: (isCurrent: () => boolean) => Promise<void>,
    failed: (reason: unknown) => void,
  ) {
    this.#load = load;
    this.#failed = failed;
  }

  /** Reads everything again. */
  refresh(): void {
    this.#isStale = true;
    if (!this.#isLoading) void this.#loadAll();
  }

  /** Drops the answers that are on their way, because the person did something, and reads again. */
  restart(): void {
    this.#actions += 1;
    this.refresh();
  }

  /**
   * Stores a choice. The next one waits for it, so the last one always wins. Everything is read again
   * after it.
   *
   * @param save - Starts to store it.
   */
  save(save: () => Promise<void>): void {
    this.#actions += 1;
    this.#saving += 1;
    this.#lastSave = this.#lastSave
      .then(save)
      .catch(this.#failed)
      .finally(() => {
        this.#saving -= 1;
        this.refresh();
      });
  }

  /** Drops the answers that are still on their way. */
  close(): void {
    this.#isClosed = true;
  }

  async #loadAll(): Promise<void> {
    this.#isLoading = true;
    try {
      while (this.#isStale && !this.#isClosed) {
        this.#isStale = false;
        const actions = this.#actions;
        // The last choice reads everything again when it is stored.
        try {
          await this.#load(
            () => !this.#isClosed && this.#saving === 0 && actions === this.#actions,
          );
        } catch (reason) {
          // A change that came during this read still needs the next one.
          this.#failed(reason);
        }
      }
    } finally {
      this.#isLoading = false;
    }
  }
}
