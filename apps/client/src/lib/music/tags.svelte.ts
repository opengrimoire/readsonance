import type { Correction, TagsSummary } from "../backend/tags.ts";
import type { Backend } from "../backend/types.ts";

/** The tags of some tracks, and the way to correct them. */
export class TagsView {
  readonly #backend: Backend;
  readonly #tracks: () => readonly string[];
  readonly #fail: (reason: unknown) => void;
  #shown = $state.raw<TagsSummary | null>(null);
  /** It grows with each request and each correction, so an answer from before them is not shown. */
  #last = 0;
  /** The corrections that the backend still stores. */
  #saving = 0;
  /** The tags must be read again when the last correction is stored. */
  #isStale = false;

  /**
   * @param backend - Where the tags are.
   * @param tracks - The IDs of the tracks. Every correction is about all of them.
   * @param fail - Gets the errors of the commands.
   */
  constructor(backend: Backend, tracks: () => readonly string[], fail: (reason: unknown) => void) {
    this.#backend = backend;
    this.#tracks = tracks;
    this.#fail = fail;
  }

  /** The tags, or `null` before the first answer. */
  get shown(): TagsSummary | null {
    return this.#shown;
  }

  /** Reads the tags again after each change, until the caller stops it. */
  follow(): () => void {
    this.#read(this.#tracks());
    const changes = this.#backend.onTracksChanged(() => {
      if (this.#saving > 0) this.#isStale = true;
      else this.#read(this.#tracks());
    });
    return () => {
      changes.then((stop) => {
        stop();
      }, this.#fail);
    };
  }

  /** Shows the correction at once. The new tags of the backend come a moment later. */
  readonly correct = (correction: Correction): void => {
    if (this.#shown && correction.field === "blocked") {
      this.#shown = { ...this.#shown, blocked: correction.value };
    } else if (this.#shown && correction.value !== null) {
      this.#shown = {
        ...this.#shown,
        [correction.field]: { value: correction.value, chosen: true },
      };
    }
    this.#last += 1;
    this.#saving += 1;
    this.#backend
      .correctTracks(this.#tracks(), [correction])
      .catch((reason: unknown) => {
        this.#isStale = true;
        this.#fail(reason);
      })
      .finally(() => {
        this.#saving -= 1;
        if (this.#saving > 0 || !this.#isStale) return;
        this.#isStale = false;
        this.#read(this.#tracks());
      });
  };

  #read(tracks: readonly string[]): void {
    this.#last += 1;
    const request = this.#last;
    this.#backend.trackTags(tracks).then((tags) => {
      if (request === this.#last) this.#shown = tags;
    }, this.#fail);
  }
}
