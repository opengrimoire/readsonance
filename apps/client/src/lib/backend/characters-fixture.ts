import type { Locator } from "../reader/locator.ts";
import { isBefore, isSamePlace } from "../reader/progress.ts";
import type { BookCharacter, CharacterTrack, ThemeState } from "./characters.ts";
import { FIXTURE_TRACKS } from "./music-fixtures.ts";
import type { CharacterChoice, ThemeVersion } from "./player.ts";

interface FixtureCharacter {
  readonly place: Locator;
  readonly names: readonly string[];
  readonly theme: ThemeState;
  readonly tracks: readonly string[];
}

const LANTERNS = "Lanterns of the Deep Original Soundtrack";
const VERSIONS: readonly ThemeVersion[] = ["calm", "lively", "tense", "sad"];

function named(section: number, offset: number, name: string, tracks: string[] = []) {
  const place: Locator = { section, offset, context: 0 };
  return { place, names: [name], theme: "automatic", tracks } as const;
}

/** Characters of the sample books, the most important first. Their places are invented. */
const CHARACTERS: readonly FixtureCharacter[] = [
  named(0, 0, "Alice", [
    `${LANTERNS}/Main theme`,
    `${LANTERNS}/Below the tide`,
    `${LANTERNS}/What the water keeps, and what it returns to those who wait for it`,
  ]),
  named(1, 100, "The White Rabbit"),
  named(1, 300, "Mary Ann"),
  named(2, 0, "The Queen of Hearts", ["Paper Moon Academy OST/Rooftop"]),
];

/** The invented characters of a fixture. They follow the rules of the real ones. */
export class FixtureCharacters {
  #said: readonly CharacterChoice[] = [];

  /** @param here - Where the person reads. */
  all(here: Locator): readonly BookCharacter[] {
    return this.#characters()
      .filter(({ place }) => !isBefore(here, place))
      .map(({ place, names: [name = "", ...more], theme, tracks }) => ({
        place,
        name,
        more_names: more,
        is_joined: more.length > 0,
        theme,
        tracks: tracks.map(trackOf),
      }));
  }

  /**
   * The tracks for the theme of a character.
   *
   * @param place - The place of the character.
   * @param query - Words of their names, or nothing for all tracks.
   */
  tracks(place: Locator, query: string): readonly CharacterTrack[] {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    const theme = this.#characters().find((one) => isSamePlace(one.place, place))?.tracks ?? [];
    return FIXTURE_TRACKS.filter(({ title, artist, album }) => {
      const names = [title, artist, album].join(" ").toLowerCase();
      return words.every((word) => names.includes(word));
    })
      .map(({ id }) => trackOf(id))
      .sort((one, other) => Number(theme.includes(other.id)) - Number(theme.includes(one.id)));
  }

  /** Keeps what the person says about the characters. */
  choose(choice: CharacterChoice): void {
    this.#said = [...this.#said, choice];
  }

  #characters(): readonly FixtureCharacter[] {
    return this.#said.reduce(applied, CHARACTERS);
  }
}

function applied(
  characters: readonly FixtureCharacter[],
  { field, value }: CharacterChoice,
): readonly FixtureCharacter[] {
  switch (field) {
    case "theme":
      return characters.flatMap((one) => {
        if (!isSamePlace(one.place, value.place)) return one;
        const { theme } = value;
        if (theme === "off") return { ...one, theme, tracks: [] };
        if (theme !== "automatic") return { ...one, theme: "chosen", tracks: theme.tracks };
        const guessed = CHARACTERS.find(({ place }) => isSamePlace(place, one.place));
        return { ...one, theme, tracks: guessed?.tracks ?? [] };
      });
    case "join": {
      const [first, second] = characters.filter(
        ({ place }) => isSamePlace(place, value.one) || isSamePlace(place, value.other),
      );
      if (!first || !second) return characters;
      const place = isBefore(first.place, second.place) ? first.place : second.place;
      const whole = { ...first, place, names: [...first.names, ...second.names] };
      return characters.flatMap((one) => (one === first ? whole : one === second ? [] : one));
    }
    case "separate":
      return characters.flatMap((one) =>
        isSamePlace(one.place, value.place)
          ? CHARACTERS.filter(({ names }) => names.some((name) => one.names.includes(name)))
          : one,
      );
  }
}

function trackOf(id: string): CharacterTrack {
  const index = FIXTURE_TRACKS.findIndex((track) => track.id === id);
  const names = FIXTURE_TRACKS[index] ?? null;
  return {
    id,
    names,
    version: names && (VERSIONS[index % VERSIONS.length] ?? null),
    can_play: names !== null,
  };
}
