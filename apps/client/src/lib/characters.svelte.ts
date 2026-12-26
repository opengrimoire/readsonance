import type {
  BookCharacter,
  CharacterSearch,
  CharacterTrack,
  ThemeState,
} from "./backend/characters.ts";
import type { BookTheme, CharacterChoice } from "./backend/player.ts";
import type { Backend } from "./backend/types.ts";
import type { Locator } from "./reader/locator.ts";
import { isBefore, isSamePlace } from "./reader/progress.ts";
import { Reloader } from "./reloader.ts";

/** The characters of the open book whom the person has met, and their themes. */
export class CharactersView {
  readonly #backend: Backend;
  readonly #book: string;
  readonly #reloader: Reloader;
  #list = $state.raw<readonly BookCharacter[] | null>(null);
  #search = $state.raw<CharacterSearch | null>(null);

  /**
   * @param backend - Where the characters are.
   * @param book - The ID of the open book.
   * @param fail - Gets the errors of the commands.
   */
  constructor(backend: Backend, book: string, fail: (reason: unknown) => void) {
    this.#backend = backend;
    this.#book = book;
    this.#reloader = new Reloader(async (isCurrent) => {
      const characters = await backend.bookCharacters(book);
      if (!isCurrent()) return;
      this.#list = characters?.list ?? null;
      this.#search = characters?.search ?? null;
    }, fail);
  }

  /** The characters, the most named first, or `null` before the player knows the book. */
  get list(): readonly BookCharacter[] | null {
    return this.#list;
  }

  /** What became of the search for them, or `null` before the player knows the book. */
  get search(): CharacterSearch | null {
    return this.#search;
  }

  /** Reads the characters again. */
  refresh(): void {
    this.#reloader.refresh();
  }

  /** Drops the answers that are still on their way. */
  close(): void {
    this.#reloader.close();
  }

  /** Adds a track to the theme of a character, or takes it away. A theme without tracks is off. */
  toggle(place: Locator, track: CharacterTrack): void {
    const character = this.#list?.find((one) => isSamePlace(one.place, place));
    if (!character) return;
    const rest = character.tracks.filter(({ id }) => id !== track.id);
    const tracks = rest.length < character.tracks.length ? rest : [...rest, track];
    if (tracks.length === 0) this.turnOff(place);
    else this.#setTheme(place, { tracks: tracks.map(({ id }) => id) }, "chosen", tracks);
  }

  /** Leaves a character without a theme. */
  turnOff(place: Locator): void {
    this.#setTheme(place, "off", "off", []);
  }

  /** Lets the app choose the theme of a character. */
  release(place: Locator): void {
    this.#save({ field: "theme", value: { place, theme: "automatic" } });
  }

  /**
   * Says that two names are of one character.
   *
   * @param one - The place of one of them.
   * @param other - The place of the other one.
   * @returns The place of the new character.
   */
  join(one: Locator, other: Locator): Locator {
    this.#save({ field: "join", value: { one, other } });
    return isBefore(one, other) ? one : other;
  }

  /** Says that the names that the person joined are of different characters. */
  separate(place: Locator): void {
    this.#save({ field: "separate", value: { place } });
  }

  /** Shows the theme at once, so that the next change starts from it. */
  #setTheme(
    place: Locator,
    theme: BookTheme,
    state: ThemeState,
    tracks: readonly CharacterTrack[],
  ): void {
    this.#list =
      this.#list?.map((one) =>
        isSamePlace(one.place, place) ? { ...one, theme: state, tracks } : one,
      ) ?? null;
    this.#save({ field: "theme", value: { place, theme } });
  }

  #save(choice: CharacterChoice): void {
    this.#reloader.save(() => this.#backend.chooseForBook(this.#book, choice));
  }
}
