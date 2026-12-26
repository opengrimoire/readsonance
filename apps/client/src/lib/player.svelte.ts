import type { Control, MusicPlace, NowPlaying, Player, Stage } from "./backend/player.ts";
import type { Backend } from "./backend/types.ts";

const SILENT: Player = {
  status: { state: "off" },
  track: null,
  theme: null,
  volume: 0,
  available: [],
  wanted: [],
  book: null,
};
const QUIET: Stage = { player: SILENT, place: { state: "here", notice: null } };

/** What the interface knows about the music that plays. */
export class PlayerView {
  readonly #backend: Backend;
  readonly #fail: (reason: unknown) => void;
  #stage = $state.raw<Stage>(QUIET);

  /**
   * @param backend - Where the player runs.
   * @param fail - Gets the errors of the commands.
   */
  constructor(backend: Backend, fail: (reason: unknown) => void) {
    this.#backend = backend;
    this.#fail = fail;
  }

  /** What the player says now. */
  get player(): Player {
    return this.#stage.player;
  }

  /** Where the music plays. */
  get place(): MusicPlace {
    return this.#stage.place;
  }

  /** Whether another device plays the music of the open book. */
  get isElsewhere(): boolean {
    return this.place.state === "there";
  }

  /** The track that plays or is paused. */
  get track(): NowPlaying | null {
    return "track" in this.player.status ? this.player.status : null;
  }

  /** Follows the changes until the caller stops it. */
  follow(): () => void {
    let isFollowing = true;
    const show = (stage: Stage): void => {
      if (isFollowing) this.#stage = stage;
    };
    const changes = this.#backend.onStageChanged(show);
    // The first state comes after the subscription, so no change is lost between them.
    changes
      .then(() => this.#backend.stage())
      .then(show)
      .catch(this.#fail);
    return () => {
      isFollowing = false;
      changes
        .then((stop) => {
          stop();
        })
        .catch(this.#fail);
    };
  }

  /** Uses the player. */
  readonly control = (control: Control): void => {
    this.#backend.controlPlayer(control).catch(this.#fail);
  };
}
