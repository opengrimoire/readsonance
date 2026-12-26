import type { SceneChoice } from "./backend/player.ts";
import type { BookScenes, SceneDetails } from "./backend/scenes.ts";
import type { SceneCorrection } from "./backend/tags.ts";
import type { Backend } from "./backend/types.ts";
import type { Locator } from "./reader/locator.ts";
import { isBefore } from "./reader/progress.ts";
import { Reloader } from "./reloader.ts";

/** The scenes of the open book, and the one that the person looks at. */
export class ScenesView {
  readonly #backend: Backend;
  readonly #book: string;
  readonly #reloader: Reloader;
  #plan = $state.raw<BookScenes | null>(null);
  #shown = $state.raw<SceneDetails | null>(null);
  /** The start of the scene that the person chose, or `null` to follow the reading. */
  #chosen = $state.raw<Locator | null>(null);

  /**
   * @param backend - Where the scenes are.
   * @param book - The ID of the open book.
   * @param fail - Gets the errors of the commands.
   */
  constructor(backend: Backend, book: string, fail: (reason: unknown) => void) {
    this.#backend = backend;
    this.#book = book;
    this.#reloader = new Reloader((isCurrent) => this.#load(isCurrent), fail);
  }

  /** Every scene, or `null` before the first answer. */
  get plan(): BookScenes | null {
    return this.#plan;
  }

  /** The scene that the person looks at. */
  get shown(): SceneDetails | null {
    return this.#shown;
  }

  /** The number of the scene that the person looks at, or `null` when there is none. */
  get index(): number | null {
    return this.#plan && indexOf(this.#plan, this.#chosen);
  }

  /** Reads the scenes again. */
  refresh(): void {
    this.#reloader.refresh();
  }

  /** Drops the answers that are still on their way. */
  close(): void {
    this.#reloader.close();
  }

  /**
   * Looks at another scene. A scene that is ahead of the person cannot be chosen.
   *
   * @param index - Its number.
   */
  readonly choose = (index: number): void => {
    const start = this.#plan?.scenes[index]?.start;
    if (!start) return;
    this.#chosen = index === this.#plan?.here ? null : start;
    this.#reloader.restart();
  };

  /**
   * Keeps a track for the scene.
   *
   * @param track - The ID of the track, or `null` to let the app choose.
   */
  readonly keep = (track: string | null): void => {
    if (!this.#shown) return;
    const { start, end, place } = this.#shown;
    this.#save({ field: "scene-lock", value: { start, end, place, track } });
  };

  /** Corrects a tag of the scene, and shows it at once. */
  readonly correct = (correction: SceneCorrection): void => {
    if (!this.#shown) return;
    const { start, end, place, tags } = this.#shown;
    if (correction.value !== null) {
      const part = { value: correction.value, chosen: true };
      this.#shown = { ...this.#shown, tags: { ...tags, [correction.field]: part } };
    }
    this.#save({ field: "scene-tags", value: { start, end, place, correction } });
  };

  #save(choice: SceneChoice): void {
    this.#reloader.save(() => this.#backend.chooseForBook(this.#book, choice));
  }

  async #load(isCurrent: () => boolean): Promise<void> {
    const plan = await this.#backend.bookScenes(this.#book);
    if (!isCurrent()) return;
    const index = plan && indexOf(plan, this.#chosen);
    const start = index === null ? null : (plan?.scenes[index]?.start ?? null);
    const shown = start && (await this.#backend.sceneDetails(this.#book, start));
    if (!isCurrent()) return;
    // The person went back in the book, or reached the scene, so the panel follows the reading.
    if (index === plan?.here) this.#chosen = null;
    this.#plan = plan;
    this.#shown = shown;
  }
}

/**
 * Finds the scene to show. The scenes can change while the analysis goes on, so a place says which
 * one the person chose.
 */
function indexOf({ scenes, here }: BookScenes, chosen: Locator | null): number | null {
  if (!chosen) return here;
  const index = scenes.findLastIndex(({ start }) => start !== null && !isBefore(chosen, start));
  return index < 0 ? here : index;
}
