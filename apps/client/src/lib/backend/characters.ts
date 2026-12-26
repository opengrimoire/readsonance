import type { Locator } from "../reader/locator.ts";
import type { ThemeVersion } from "./player.ts";
import type { TrackNames } from "./types.ts";

/** Who decides the theme of a character. With `automatic`, most characters have none. */
export type ThemeState = "automatic" | "chosen" | "off";

/** A track that is a part of a theme, or that can be. */
export interface CharacterTrack {
  readonly id: string;
  /** `null` when this device does not know the track. */
  readonly names: Pick<TrackNames, "title" | "artist" | "album"> | null;
  /** The side of a character that it shows. */
  readonly version: ThemeVersion | null;
  readonly can_play: boolean;
}

/** A character whom the person has met. */
export interface BookCharacter {
  /** The first place that names them. The choices about them belong there. */
  readonly place: Locator;
  readonly name: string;
  /** The other names that the person has read. */
  readonly more_names: readonly string[];
  /** Whether the person joined names into this character. */
  readonly is_joined: boolean;
  readonly theme: ThemeState;
  readonly tracks: readonly CharacterTrack[];
}

/** What became of the search for the characters of a book. `failed` means that its text is damaged. */
export type CharacterSearch = "running" | "done" | "failed";

/** The characters of the open book. */
export interface BookCharacters {
  readonly search: CharacterSearch;
  /** The ones that the person has met, the most named first. */
  readonly list: readonly BookCharacter[];
}
