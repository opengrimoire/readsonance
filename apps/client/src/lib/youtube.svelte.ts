import type { Backend, BrowserKind, YoutubeOverview, YoutubeStatus } from "./backend/types.ts";

/** What the interface knows about YouTube in the browser of the person. */
export class YoutubeView {
  readonly #backend: Backend;
  readonly #fail: (reason: unknown) => void;
  #overview = $state.raw<YoutubeOverview | null>(null);
  #status = $state.raw<YoutubeStatus>("idle");

  /**
   * @param backend - Where the session with the browser runs.
   * @param fail - Gets the errors of the commands.
   */
  constructor(backend: Backend, fail: (reason: unknown) => void) {
    this.#backend = backend;
    this.#fail = fail;
  }

  /** The browsers and the choice, or `null` before the answer and where YouTube cannot work. */
  get overview(): YoutubeOverview | null {
    return this.#overview;
  }

  /** What the session does now. */
  get status(): YoutubeStatus {
    return this.#status;
  }

  /** Whether the extension worked before, so the person needs no steps. */
  get isSetUp(): boolean {
    return this.#overview?.connected_before === true || this.#status === "connected";
  }

  /** Follows the changes until the caller stops it. */
  follow(): () => void {
    let isFollowing = true;
    const changes = this.#backend.onYoutubeChanged((status) => {
      if (isFollowing) this.#status = status;
    });
    // The first status comes after the subscription, so no change is lost between them.
    changes.then(() => this.#read()).catch(this.#fail);
    return () => {
      isFollowing = false;
      changes
        .then((stop) => {
          stop();
        })
        .catch(this.#fail);
    };
  }

  /** Uses another browser. */
  readonly choose = (kind: BrowserKind): void => {
    this.#backend
      .chooseBrowser(kind)
      .then(() => this.#read())
      .catch(this.#fail);
  };

  /** Opens a tab for the music. */
  readonly start = (): void => {
    this.#backend.startYoutube().catch(this.#fail);
  };

  /** Shows the folder of the extension. */
  readonly showFolder = (): void => {
    this.#backend.showExtension().catch(this.#fail);
  };

  async #read(): Promise<void> {
    const overview = await this.#backend.youtubeOverview();
    this.#overview = overview;
    if (overview) this.#status = overview.status;
  }
}
