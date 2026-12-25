import type { Locator } from "../reader/locator.ts";
import { FixtureCharacters } from "./characters-fixture.ts";
import { FIXTURE_TRACKS } from "./music-fixtures.ts";
import type {
  BookChoice,
  Control,
  NowPlaying,
  Player,
  PlayerStatus,
  Reason,
  Sound,
} from "./player.ts";
import type { FixtureSections } from "./scenes-fixture.ts";
import { FixtureScenes, keptOf } from "./scenes-fixture.ts";

const ALBUM = "Lanterns of the Deep Original Soundtrack";
const FITS: readonly Reason[] = [
  { why: "fits", what: { kind: "mood", tag: "low" } },
  { why: "fits", what: { kind: "function", tag: "mystery" } },
  { why: "fits", what: { kind: "setting", tag: "sea" } },
];
const FIRST: NowPlaying = {
  play: 1,
  track: `${ALBUM}/The drowned king`,
  source: { file: 1 },
  reasons: FITS,
  sound: "sounding",
};

function online(sound: Sound): PlayerStatus {
  return { state: "playing", ...FIRST, source: { youtube: "AAAAAAAAAA2" }, sound };
}

/** The states that `?player=` can choose. */
const STATES: Readonly<Record<string, PlayerStatus>> = {
  playing: { state: "playing", ...FIRST },
  planned: { state: "planned", ...FIRST },
  paused: { state: "paused", ...FIRST },
  theme: { state: "playing", ...FIRST, reasons: [{ why: "theme", what: "tense" }, ...FITS] },
  youtube: online("sounding"),
  ad: online("holding"),
  blocked: online("blocked"),
  reading: { state: "waiting", silence: "reading" },
  "no-fit": { state: "waiting", silence: "no-fit" },
  "no-tracks": { state: "waiting", silence: "no-tracks" },
  taken: { state: "unavailable", trouble: "taken" },
  lost: { state: "unavailable", trouble: "lost" },
};

/** Something that looks like the player, without any sound. */
export class FixturePlayer {
  /** The scenes of the open book. */
  scenes: FixtureScenes | null = null;
  /** The characters of the open book. */
  characters: FixtureCharacters | null = null;
  /** Where the person reads. */
  place: Locator | null = null;
  #player: Player;
  readonly #listeners = new Set<(player: Player) => void>();
  readonly #isBlocked: (track: string) => boolean;

  /**
   * @param state - The name of the first state.
   * @param isBlocked - Whether the person never wants to hear a track.
   */
  constructor(state: string | null, isBlocked: (track: string) => boolean) {
    this.#isBlocked = isBlocked;
    this.#player = {
      status: STATES[state ?? ""] ?? { state: "off" },
      track: null,
      theme: state === "theme" ? "Alice" : null,
      volume: 0.7,
      available: ["files"],
      wanted: ["files", "youtube"],
      book: null,
    };
  }

  /** What the player says, with the names of its track. */
  get player(): Player {
    const { status } = this.#player;
    const track = "track" in status ? FIXTURE_TRACKS.find(({ id }) => id === status.track) : null;
    return { ...this.#player, track: track ?? null };
  }

  /**
   * Changes a part of the state, as the real player does.
   *
   * @param change - The new values.
   */
  tell(change: Partial<Player>): void {
    this.#player = { ...this.#player, ...change };
    for (const listener of this.#listeners) listener(this.player);
  }

  /** @param listener - Gets every new state until the caller stops it. */
  listen(listener: (player: Player) => void): () => void {
    this.#listeners.add(listener);
    return () => {
      this.#listeners.delete(listener);
    };
  }

  /**
   * Opens a book.
   *
   * @param id - The book.
   * @param sections - Its text.
   * @param place - Where the person reads.
   */
  open(id: string, sections: FixtureSections, place: Locator): void {
    this.scenes = new FixtureScenes(sections, place);
    this.characters = new FixtureCharacters();
    this.place = place;
    const scene = this.scenes.now;
    this.tell({ book: { id, revision: 1, style: null, lyrics: false, lock: null, scene } });
  }

  /** Closes the book. */
  close(): void {
    this.scenes = null;
    this.characters = null;
    this.tell({ book: null });
  }

  /**
   * Follows the person to another page.
   *
   * @param id - The book.
   * @param place - The first text on the page.
   */
  move(id: string, place: Locator): void {
    const { book } = this.#player;
    if (book?.id !== id) return;
    this.place = place;
    if (!this.scenes?.move(place)) return;
    this.tell({ book: { ...book, scene: this.scenes.now } });
  }

  /** @param control - What the person does. */
  control(control: Control): void {
    const { status } = this.#player;
    switch (control.action) {
      case "music":
        if (!control.value) this.tell({ status: { state: "off" } });
        else if ("track" in status) this.tell({ status: { ...status, state: "playing" } });
        else this.tell({ status: { state: "playing", ...FIRST } });
        break;
      case "pause":
        if ("track" in status) this.tell({ status: { ...status, state: "paused" } });
        break;
      case "resume":
        if ("track" in status) this.tell({ status: { ...status, state: "playing" } });
        break;
      case "skip":
        this.next();
        break;
      case "listen":
        this.tell({
          status: {
            state: "playing",
            ...FIRST,
            play: "track" in status ? status.play + 1 : 1,
            track: control.value,
            reasons: [{ why: "listen" }],
          },
          theme: null,
        });
        break;
      case "volume":
        this.tell({ volume: control.value });
        break;
      case "sources":
        this.tell({ wanted: control.value });
        break;
    }
  }

  /** Goes on with another track. */
  next(): void {
    const { status } = this.#player;
    if (!("track" in status)) return;
    const now = FIXTURE_TRACKS.findIndex(({ id }) => id === status.track);
    const others = [...FIXTURE_TRACKS.slice(now + 1), ...FIXTURE_TRACKS.slice(0, now)];
    const track = others.find(({ id }) => !this.#isBlocked(id));
    if (!track) return;
    const play = status.play + 1;
    this.tell({ status: { state: "playing", ...FIRST, play, track: track.id } });
  }

  /** Stops the track of the moment when the person blocked it. */
  leaveBlocked(): void {
    const { status } = this.#player;
    if ("track" in status && this.#isBlocked(status.track)) this.next();
  }

  /**
   * @param id - The book.
   * @param choice - What the person chose for it.
   */
  choose(id: string, choice: BookChoice): void {
    const { book } = this.#player;
    if (book?.id !== id) return;
    switch (choice.field) {
      case "style":
        this.tell({ book: { ...book, style: choice.value } });
        break;
      case "lyrics":
        this.tell({ book: { ...book, lyrics: choice.value } });
        break;
      case "lock":
        this.tell({ book: { ...book, lock: keptOf(choice.value) } });
        break;
      case "scene-lock":
      case "scene-tags":
        this.scenes?.choose(choice);
        this.tell({ book: { ...book, scene: this.scenes?.now ?? null } });
        break;
      case "theme":
      case "join":
      case "separate":
        this.characters?.choose(choice);
        break;
    }
    this.#changeRevision();
    this.#explainLocks();
  }

  #changeRevision(): void {
    const { book } = this.#player;
    if (book) this.tell({ book: { ...book, revision: book.revision + 1 } });
  }

  /** A lock is always the first reason of its track. */
  #explainLocks(): void {
    const { status, book } = this.#player;
    if (!("track" in status)) return;
    const reasons: Reason[] = [];
    if (book?.scene?.lock?.track === status.track) reasons.push({ why: "scene-lock" });
    if (book?.lock?.track === status.track) reasons.push({ why: "book-lock" });
    this.tell({ status: { ...status, reasons: [...reasons, ...FITS] } });
  }
}
