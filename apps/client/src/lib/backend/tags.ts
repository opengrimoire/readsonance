/** What a scene can be about. The names are the ones of the vocabulary in Rust. */
export const FUNCTIONS = [
  "combat",
  "chase",
  "danger",
  "mystery",
  "grief",
  "romance",
  "wonder",
  "triumph",
  "travel",
  "rest",
  "daily_life",
  "comedy",
  "ceremony",
] as const;

/** Where a scene can be. */
export const SETTINGS = [
  "tavern",
  "town",
  "castle",
  "forest",
  "sea",
  "mountain",
  "desert",
  "snow",
  "ruins",
  "sacred_place",
  "night",
  "rain",
  "technology",
] as const;

/** The periods and cultures that music can suggest. */
export const COLORS = [
  "medieval",
  "classical",
  "modern",
  "futuristic",
  "east_asian",
  "nordic",
  "celtic",
  "middle_eastern",
  "western_frontier",
] as const;

/** How a track uses voices. */
export const VOCALS = ["none", "wordless", "lyrics", "speech"] as const;

/** Where a track comes from. */
export const STYLES = ["anime", "game", "ambient"] as const;

/** One of the {@link FUNCTIONS}. */
export type SceneFunction = (typeof FUNCTIONS)[number];
/** One of the {@link SETTINGS}. */
export type Setting = (typeof SETTINGS)[number];
/** One of the {@link COLORS}. */
export type Color = (typeof COLORS)[number];
/** One of the {@link VOCALS}. */
export type Vocals = (typeof VOCALS)[number];
/** One of the {@link STYLES}. */
export type Style = (typeof STYLES)[number];

/** One dimension of some tracks. */
export interface Part<Value> {
  /** What counts now. */
  readonly value: Value;
  /** Whether the person said it about every track. */
  readonly chosen: boolean;
}

/** The tags of one track, or what several tracks have in common. */
export interface TagsSummary {
  /** From -1, dark, to 1, bright. */
  readonly mood: Part<number | null>;
  /** From 0 to 1. */
  readonly energy: Part<number | null>;
  /** From 0 to 1. */
  readonly tension: Part<number | null>;
  readonly functions: Part<readonly SceneFunction[]>;
  readonly settings: Part<readonly Setting[]>;
  readonly colors: Part<readonly Color[]>;
  readonly vocals: Part<Vocals | null>;
  readonly style: Part<Style | null>;
  /** Whether none of them ever plays. */
  readonly blocked: boolean;
}

/** The dimensions that go back to the choice of the app with `null`. */
export type Dimension = Exclude<keyof TagsSummary, "blocked">;

/** The dimensions that the scenes of a book have too. */
export type SharedDimension = Exclude<Dimension, "vocals" | "style">;

/** What a person says about one of some dimensions. */
export type CorrectionOf<Name extends Dimension> = {
  [Field in Name]: {
    readonly field: Field;
    readonly value: TagsSummary[Field]["value"] | null;
  };
}[Name];

/** What a person says about one dimension of a track. */
export type Correction =
  CorrectionOf<Dimension> | { readonly field: "blocked"; readonly value: boolean };

/** What a person says about one dimension of a scene. */
export type SceneCorrection = CorrectionOf<SharedDimension>;

/** The dimensions with a number. */
export type LevelName = "mood" | "energy" | "tension";

/** The three steps that a person chooses from, instead of a number. */
export const STEPS = ["low", "middle", "high"] as const;

/** One of the {@link STEPS}. */
export type Step = (typeof STEPS)[number];

/** Where each dimension starts, and how long it is. */
const RANGES: Readonly<Record<LevelName, { readonly start: number; readonly length: number }>> = {
  mood: { start: -1, length: 2 },
  energy: { start: 0, length: 1 },
  tension: { start: 0, length: 1 },
};

/**
 * Finds the third of a dimension that has a level.
 *
 * @param name - The dimension.
 * @param level - The level, or `null` when nobody knows it.
 */
export function stepOf(name: LevelName, level: number | null): Step | null {
  if (level === null) return null;
  const { start, length } = RANGES[name];
  const third = Math.floor(((level - start) / length) * STEPS.length);
  return STEPS[Math.min(Math.max(third, 0), STEPS.length - 1)] ?? null;
}

/**
 * Gives the middle of a third of a dimension.
 *
 * @param name - The dimension.
 * @param step - The third.
 */
export function levelOf(name: LevelName, step: Step): number {
  const { start, length } = RANGES[name];
  return start + (length * (STEPS.indexOf(step) + 0.5)) / STEPS.length;
}
