import type { AddedFile, ErrorCode } from "./backend/types.ts";
import { BackendError } from "./backend/types.ts";
import { t } from "./i18n/index.svelte.ts";

/** A short message that stays until the person closes it. */
export interface Notice {
  readonly id: number;
  readonly text: string;
}

/** The messages on the screen. */
export class Notices {
  #next = 0;
  #all = $state.raw<readonly Notice[]>([]);

  /** The messages, oldest first. */
  get all(): readonly Notice[] {
    return this.#all;
  }

  /** @param text - What to say. The same text does not appear two times. */
  add(text: string): void {
    this.#next += 1;
    this.#all = [...this.#all.filter((notice) => notice.text !== text), { id: this.#next, text }];
  }

  /** @param id - The message to close. */
  close(id: number): void {
    this.#all = this.#all.filter((notice) => notice.id !== id);
  }

  /**
   * Explains an error to the person, and keeps its details in the console.
   *
   * @param reason - What a command threw.
   * @param name - The file or the book that it is about. A phone cannot always name it.
   */
  explain(reason: unknown, name = ""): void {
    console.error(reason);
    const code: ErrorCode = reason instanceof BackendError ? reason.code : "internal";
    this.add(t(`error.${code}`, { name: name || t("library.thatFile") }));
  }

  /** @param files - Files that the person added. Only the ones without a new book need a text. */
  explainFiles(files: readonly AddedFile[]): void {
    for (const { name, error, new: isNew, warnings } of files) {
      for (const { kind, count } of warnings) this.add(t(`converted.${kind}`, { name, count }));
      // The person stopped this one, so there is nothing to explain.
      if (error?.code === "stopped") continue;
      if (error) this.explain(new BackendError(error.code, error.detail), name);
      else if (!isNew) this.add(t("library.alreadyThere", { name }));
    }
  }
}
