import type { DeviceTrouble } from "./devices.ts";
import type { Locator } from "../reader/locator.ts";
import type {
  Color,
  LevelName,
  SceneCorrection,
  SceneFunction,
  Setting,
  Step,
  Style,
} from "./tags.ts";

/** Where the music can play. */
export type SourceKind = "files" | "youtube";

/** Something that a track shares with a scene. */
export type Aspect =
  | { readonly kind: LevelName; readonly tag: Step }
  | { readonly kind: "function"; readonly tag: SceneFunction }
  | { readonly kind: "setting"; readonly tag: Setting }
  | { readonly kind: "color"; readonly tag: Color };

/** One side of the theme of a character. */
export type ThemeVersion = "calm" | "lively" | "tense" | "sad";

/** Why a track plays. */
export type Reason =
  | {
      readonly why:
        | "listen"
        | "scene-lock"
        | "book-lock"
        | "stand-in"
        | "loop"
        | "same-soundtrack"
        | "peak-in-time"
        | "to-its-end"
        | "only-this-fits";
    }
  | { readonly why: "theme"; readonly what: ThemeVersion }
  | { readonly why: "fits"; readonly what: Aspect };

/** What the player does with a track. `holding` is an ad or a slow network. */
export type Sound = "starting" | "sounding" | "holding" | "blocked";

/** Why there is no music, when it can start by itself. */
export type Silence = "reading" | "analysis" | "no-fit" | "no-tracks" | "idle";

/** Why there is no music until the person does something. */
export type Trouble = "taken" | "lost" | "failing";

/** The track of the moment. */
export interface NowPlaying {
  readonly play: number;
  /** The ID of the track. */
  readonly track: string;
  readonly source: { readonly file: number } | { readonly youtube: string };
  /** The most important one first. */
  readonly reasons: readonly Reason[];
  readonly sound: Sound;
}

/** What the player does. In `planned`, the scene changed and another track follows soon. */
export type PlayerStatus =
  | { readonly state: "off" }
  | { readonly state: "waiting"; readonly silence: Silence }
  | ({ readonly state: "playing" | "planned" | "paused" } & NowPlaying)
  | { readonly state: "unavailable"; readonly trouble: Trouble };

/** A track that the person keeps for a scene or a book. */
export interface Kept {
  readonly track: string;
  /** `null` when this device does not know the track. */
  readonly title: string | null;
  /** Whether this device has the track. */
  readonly is_here: boolean;
}

/** The music of the open book. */
export interface BookMusic {
  readonly id: string;
  /** It grows when the scenes, the choices or the tracks change. */
  readonly revision: number;
  /** The only style that plays, or `null` for all. */
  readonly style: Style | null;
  /** Whether songs with words can play. */
  readonly lyrics: boolean;
  readonly lock: Kept | null;
  /** The scene that the person reads, or `null` before its analysis. */
  readonly scene: {
    readonly start: Locator;
    readonly end: Locator;
    readonly lock: Kept | null;
  } | null;
}

/** All that the player says. */
export interface Player {
  readonly status: PlayerStatus;
  /** The names of the track that plays or is paused. */
  readonly track: {
    readonly title: string;
    readonly artist: string | null;
    readonly album: string | null;
  } | null;
  /** The character whose theme plays, or `null` when no theme plays or the name is still ahead. */
  readonly theme: string | null;
  /** From 0 to 1. */
  readonly volume: number;
  /** The players that work now. */
  readonly available: readonly SourceKind[];
  /** The players that the person wants to use. */
  readonly wanted: readonly SourceKind[];
  readonly book: BookMusic | null;
}

/** Why the music does not play on the other device any more. */
export type ReturnReason =
  /** It plays for another one, which the person can replace. */
  | { readonly kind: "busy" | "lost" | "taken" }
  | { readonly kind: "failed"; readonly trouble: DeviceTrouble };

/** Where the music of the open book plays. A device is its ID. */
export type MusicPlace =
  | {
      readonly state: "here";
      readonly notice: { readonly device: string; readonly why: ReturnReason } | null;
    }
  | { readonly state: "joining"; readonly device: string }
  /** The other device plays. */
  | { readonly state: "there"; readonly device: string; readonly is_connected: boolean }
  /** This device plays for a book on the other one. */
  | { readonly state: "serving"; readonly device: string; readonly is_connected: boolean };

/** What plays, and where. */
export interface Stage {
  readonly player: Player;
  readonly place: MusicPlace;
}

/** What the person does with the player. */
export type Control =
  | { readonly action: "pause" | "resume" | "skip" }
  | { readonly action: "music"; readonly value: boolean }
  | { readonly action: "volume"; readonly value: number }
  | { readonly action: "listen"; readonly value: string }
  | { readonly action: "sources"; readonly value: readonly SourceKind[] };

/** The theme that the person wants for a character. */
export type BookTheme = "automatic" | "off" | { readonly tracks: readonly string[] };

/** What the person wants to hear in a book. A lock of `null` keeps no track. */
export type BookChoice =
  | { readonly field: "style"; readonly value: Style | null }
  | { readonly field: "lyrics"; readonly value: boolean }
  | { readonly field: "lock"; readonly value: string | null }
  | {
      readonly field: "scene-lock";
      readonly value: {
        readonly start: Locator;
        readonly end: Locator;
        /** A place inside it. The lock stays there when the borders of the scene move. */
        readonly place: Locator;
        readonly track: string | null;
      };
    }
  | {
      readonly field: "scene-tags";
      readonly value: {
        readonly start: Locator;
        readonly end: Locator;
        /** A place inside it. The tags stay there when the borders of the scene move. */
        readonly place: Locator;
        readonly correction: SceneCorrection;
      };
    }
  | {
      readonly field: "theme";
      readonly value: { readonly place: Locator; readonly theme: BookTheme };
    }
  | {
      readonly field: "join";
      readonly value: { readonly one: Locator; readonly other: Locator };
    }
  | { readonly field: "separate"; readonly value: { readonly place: Locator } };

/** A choice about one scene. */
export type SceneChoice = Extract<BookChoice, { field: "scene-lock" | "scene-tags" }>;

/** A choice about the characters. */
export type CharacterChoice = Extract<BookChoice, { field: "theme" | "join" | "separate" }>;
