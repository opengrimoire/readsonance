import type { Locator } from "../reader/locator.ts";
import { isBefore } from "../reader/progress.ts";
import { FIXTURE_TRACKS } from "./music-fixtures.ts";
import type { BookMusic, Kept, NowPlaying, Reason, SceneChoice } from "./player.ts";
import type { BookScenes, SceneDetails, SceneTags, SceneTrack } from "./scenes.ts";
import type { SceneCorrection } from "./tags.ts";

/** The sections of a fixture, with the place of each paragraph. */
export type FixtureSections = readonly {
  readonly length: number;
  readonly paragraphs: readonly {
    readonly offset: number;
    readonly context: number;
    readonly start: string;
  }[];
}[];

interface FixtureScene {
  readonly start: Locator;
  readonly end: Locator;
  readonly place: Locator;
  readonly words: string;
  /** How much text it has. */
  readonly length: number;
  readonly guessed: SceneTags;
  readonly said: readonly SceneCorrection[];
  readonly lock: string | null;
}

/** The shortest invented scene, in characters. */
const SHORTEST = 900;
/** One scene of this number has no track that fits. */
const SILENT_ONE_IN = 7;
/** The longest list of tracks. */
const MOST_TRACKS = 50;

/** Invented tags, which change from scene to scene like waves. */
function guess(index: number): SceneTags {
  const chosen = false;
  return {
    mood: { value: Math.sin(index * 0.9), chosen },
    energy: { value: (1 + Math.sin(index * 1.7)) / 2, chosen },
    tension: { value: (1 - Math.sin(index * 0.9)) / 2, chosen },
    functions: { value: ["mystery", "travel"], chosen },
    settings: { value: ["sea"], chosen },
    colors: { value: [], chosen },
  };
}

function split(sections: FixtureSections): FixtureScene[] {
  const scenes: FixtureScene[] = [];
  sections.forEach(({ length, paragraphs }, section) => {
    const starts: (typeof paragraphs)[number][] = [];
    for (const paragraph of paragraphs) {
      const last = starts.at(-1);
      const isLong = !last || paragraph.offset - last.offset >= SHORTEST;
      if (isLong) starts.push(paragraph);
    }
    starts.forEach(({ offset, context, start }, number) => {
      const end = starts[number + 1]?.offset ?? length;
      const at = (place: number): Locator => ({ section, offset: place, context: 0 });
      scenes.push({
        start: { section, offset, context },
        end: at(end),
        place: at(Math.floor((offset + end) / 2)),
        words: start,
        length: end - offset,
        guessed: guess(scenes.length),
        said: [],
        lock: null,
      });
    });
  });
  return scenes;
}

/** Names a track that the person keeps. */
export function keptOf(track: string | null): Kept | null {
  if (track === null) return null;
  const title = FIXTURE_TRACKS.find(({ id }) => id === track)?.title ?? null;
  return { track, title, is_here: title !== null };
}

/** The invented scenes of a fixture. They follow the rules of the real ones. */
export class FixtureScenes {
  #scenes: readonly FixtureScene[];
  #here: number;

  /**
   * @param sections - The text of the book.
   * @param place - Where the person reads.
   */
  constructor(sections: FixtureSections, place: Locator) {
    this.#scenes = split(sections);
    this.#here = this.#find(place);
  }

  /** The scene that the person reads, as the player says it. */
  get now(): BookMusic["scene"] {
    const scene = this.#scenes[this.#here];
    return scene ? { start: scene.start, end: scene.end, lock: keptOf(scene.lock) } : null;
  }

  /**
   * Follows the person.
   *
   * @returns Whether the scene is another one.
   */
  move(place: Locator): boolean {
    const before = this.#here;
    this.#here = this.#find(place);
    return this.#here !== before;
  }

  /** Every scene, without anything that tells the story in advance. */
  all(): BookScenes {
    return {
      complete: true,
      here: this.#here < 0 ? null : this.#here,
      scenes: this.#scenes.map((scene, index) => {
        const tags = tagsOf(scene);
        return {
          words: scene.length,
          mood: tags.mood.value,
          energy: tags.energy.value,
          has_music: this.#track(index) !== null,
          is_kept: scene.lock !== null,
          start: index <= this.#here ? scene.start : null,
        };
      }),
    };
  }

  /**
   * The scene that contains a place, or `null` when it is ahead.
   *
   * @param place - The place.
   * @param playing - The track of the moment, which is the one of the scene that the person reads.
   */
  details(place: Locator, playing: NowPlaying | null): SceneDetails | null {
    const index = this.#find(place);
    const scene = this.#scenes[index];
    if (!scene || index > this.#here) return null;
    const isHere = index === this.#here;
    const id = isHere && playing ? playing.track : this.#track(index);
    const reasons: readonly Reason[] = isHere && playing ? playing.reasons : reasonsOf(scene);
    return {
      start: scene.start,
      end: scene.end,
      place: scene.place,
      words: scene.words,
      is_here: isHere,
      tags: tagsOf(scene),
      lock: keptOf(scene.lock),
      track: FIXTURE_TRACKS.find((track) => track.id === id) ?? null,
      theme: null,
      reasons: id === null ? [] : reasons,
    };
  }

  /**
   * The tracks for the scene that contains a place.
   *
   * @param place - The place.
   * @param query - Words of their names, or nothing for the first ones.
   */
  tracks(place: Locator, query: string): readonly SceneTrack[] {
    if (this.#find(place) > this.#here) return [];
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    return FIXTURE_TRACKS.map(({ id, title, artist, album, vocals }) => ({
      id,
      title,
      artist,
      album,
      fits: vocals !== "lyrics",
    }))
      .filter(({ title, artist, album }) => {
        const names = [title, artist, album].join(" ").toLowerCase();
        return words.every((word) => names.includes(word));
      })
      .sort((one, other) => Number(other.fits) - Number(one.fits))
      .slice(0, MOST_TRACKS);
  }

  /** Keeps what the person says about a scene. */
  choose({ field, value }: SceneChoice): void {
    const chosen = this.#find(value.place);
    this.#scenes = this.#scenes.map((scene, index) => {
      if (index !== chosen) return scene;
      return field === "scene-lock"
        ? { ...scene, lock: value.track }
        : { ...scene, said: [...scene.said, value.correction] };
    });
  }

  #find(place: Locator): number {
    return this.#scenes.findLastIndex(({ start }) => !isBefore(place, start));
  }

  #track(index: number): string | null {
    const lock = this.#scenes[index]?.lock ?? null;
    if (lock !== null) return lock;
    if (index % SILENT_ONE_IN === SILENT_ONE_IN - 1) return null;
    return FIXTURE_TRACKS[index % FIXTURE_TRACKS.length]?.id ?? null;
  }
}

function tagsOf({ guessed, said }: FixtureScene): SceneTags {
  return said.reduce<SceneTags>(
    (tags, { field, value }) => ({
      ...tags,
      [field]: value === null ? guessed[field] : { value, chosen: true },
    }),
    guessed,
  );
}

function reasonsOf({ lock }: FixtureScene): readonly Reason[] {
  if (lock !== null) return [{ why: "scene-lock" }];
  return [
    { why: "fits", what: { kind: "function", tag: "mystery" } },
    { why: "fits", what: { kind: "setting", tag: "sea" } },
  ];
}
