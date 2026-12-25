import type { Control, NowPlaying, Player } from "./backend/player.ts";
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

/** What the interface knows about the music that plays. */
export class PlayerView {
  readonly #backend: Backend;
  readonly #fail: (reason: unknown) => void;
  #player = $state.raw<Player>(SILENT);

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
    return this.#player;
  }

  /** The track that plays or is paused. */
  get track(): NowPlaying | null {
    return "track" in this.#player.status ? this.#player.status : null;
  }

  /** Follows the changes until the caller stops it. */
  follow(): () => void {
    let isFollowing = true;
    const show = (player: Player): void => {
      if (isFollowing) this.#player = player;
    };
    const changes = this.#backend.onPlayerChanged(show);
    // The first state comes after the subscription, so no change is lost between them.
    changes
      .then(() => this.#backend.player())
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
