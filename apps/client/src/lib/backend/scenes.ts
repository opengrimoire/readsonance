import type { Locator } from "../reader/locator.ts";
import type { Kept, Reason } from "./player.ts";
import type { SharedDimension, TagsSummary } from "./tags.ts";

/** What can be told about any scene, also about one that the person did not reach. */
export interface PlannedScene {
  /** Its number of words. */
  readonly words: number;
  /** From -1, dark, to 1, bright. */
  readonly mood: number | null;
  /** From 0 to 1. */
  readonly energy: number | null;
  /** Whether a track can play in it. */
  readonly has_music: boolean;
  /** Whether the person chose its track. */
  readonly is_kept: boolean;
  /** Where it starts, or `null` when it is ahead of the person. */
  readonly start: Locator | null;
}

/** The scenes of a book, in order. */
export interface BookScenes {
  /** Whether the whole book is analyzed. */
  readonly complete: boolean;
  /** The number of the scene that the person reads, or `null` when it is not known. */
  readonly here: number | null;
  readonly scenes: readonly PlannedScene[];
}

/** The tags of a scene. */
export type SceneTags = Pick<TagsSummary, SharedDimension>;

/** One scene that is not ahead, and its music. */
export interface SceneDetails {
  readonly start: Locator;
  readonly end: Locator;
  /** The middle of the scene. A choice for the scene belongs there. */
  readonly place: Locator;
  /** Its first words. */
  readonly words: string;
  /** Whether the person reads it now. */
  readonly is_here: boolean;
  readonly tags: SceneTags;
  /** The track that the person chose for it. */
  readonly lock: Kept | null;
  /** What plays in it. */
  readonly track: {
    readonly title: string;
    readonly artist: string | null;
    readonly album: string | null;
  } | null;
  /** The character whose theme plays in it. */
  readonly theme: string | null;
  readonly reasons: readonly Reason[];
}

/** A track that the person can choose for a scene. */
export interface SceneTrack {
  readonly id: string;
  readonly title: string;
  readonly artist: string | null;
  readonly album: string | null;
  /** Whether the app would choose it. */
  readonly fits: boolean;
}
