/** Invented music for the tests and the screenshots. No file belongs to it. */
import type { Correction, TagsSummary } from "./tags.ts";
import type { MusicFolder, NewVideo, TrackEntry, TrackNames, VideoEntry } from "./types.ts";

/** The folders of an invented person. */
export const FIXTURE_FOLDERS: readonly MusicFolder[] = [
  { id: 1, path: "/home/ana/Music" },
  { id: 2, path: "/media/ana/Archive/Soundtracks" },
];

const ALBUMS: Readonly<Record<string, readonly string[]>> = {
  "Lanterns of the Deep Original Soundtrack": [
    "Main theme",
    "The harbor at dawn",
    "Below the tide",
    "The drowned king",
    "What the water keeps, and what it returns to those who wait for it",
  ],
  "Paper Moon Academy OST": ["Opening", "First day", "Rooftop", "Rain on the last train"],
  "Quiet rooms": ["Room one", "Room two"],
};

const VOCALS: Readonly<Record<string, TrackEntry["vocals"]>> = {
  Opening: "lyrics",
  "The drowned king": "wordless",
};

function track(title: string, album: string | null, number: number | null): TrackEntry {
  return {
    id: `${album ?? ""}/${title}`,
    title,
    album,
    number,
    artist: "Ana and the invented orchestra",
    vocals: VOCALS[title] ?? "none",
    tags_from: "sound",
    blocked: false,
  };
}

/** The tracks of that person. */
export const FIXTURE_TRACKS: readonly TrackEntry[] = [
  ...Object.entries(ALBUMS).flatMap(([album, titles]) =>
    titles.map((title, index) => track(title, album, index + 1)),
  ),
  track("Recording 12", null, null),
];

/** What the app says about every invented track. */
const GUESSED: TagsSummary = {
  mood: { value: -0.4, chosen: false },
  energy: { value: 0.3, chosen: false },
  tension: { value: 0.5, chosen: false },
  functions: { value: ["mystery", "travel"], chosen: false },
  settings: { value: ["sea", "night"], chosen: false },
  colors: { value: [], chosen: false },
  vocals: { value: "none", chosen: false },
  style: { value: "game", chosen: false },
  blocked: false,
};

const NOBODY = { value: null, chosen: false } as const;
const NOTHING = { value: [], chosen: false } as const;

/** What the app says about a new video. */
export const UNKNOWN: TagsSummary = {
  mood: NOBODY,
  energy: NOBODY,
  tension: NOBODY,
  functions: NOTHING,
  settings: NOTHING,
  colors: NOTHING,
  vocals: NOBODY,
  style: NOBODY,
  blocked: false,
};

/**
 * Applies what the person said. It takes the last word about each dimension.
 *
 * @param said - The corrections of each track. The first track stands for all of them.
 * @param guessed - What the app says about the first track.
 */
export function tagsOf(
  said: readonly (readonly Correction[])[],
  guessed: TagsSummary = GUESSED,
): TagsSummary {
  return (said[0] ?? []).reduce<TagsSummary>((tags, { field, value }) => {
    if (field === "blocked") return { ...tags, blocked: value };
    return { ...tags, [field]: value === null ? guessed[field] : { value, chosen: true } };
  }, guessed);
}

/** What the person knows about an invented video. */
export interface FixtureVideo extends NewVideo {
  /** The ID of a track with the same recording. The app asks about it while there is no answer. */
  readonly offer?: string;
  /** The answer of the person. `null` means that no track is the same. */
  readonly twin?: string | null;
}

/** The videos of that person, the newest first. */
export const FIXTURE_VIDEOS: readonly FixtureVideo[] = [
  { video: "AAAAAAAAAA1", title: "Snow over the old capital, Mirel Oda" },
  {
    video: "AAAAAAAAAA2",
    title: "Below the tide (Lanterns of the Deep OST)",
    offer: "Lanterns of the Deep Original Soundtrack/Below the tide",
  },
  {
    video: "AAAAAAAAAA3",
    title: "First day (Paper Moon Academy)",
    twin: "Paper Moon Academy OST/First day",
  },
];

function twinOf(id: string | null | undefined): TrackNames | null {
  return FIXTURE_TRACKS.find((track) => track.id === id) ?? null;
}

/**
 * Shows a video as the app does.
 *
 * @param own - The video.
 * @param said - What the person said about each track.
 */
export function entryOf(
  own: FixtureVideo,
  said: ReadonlyMap<string, readonly Correction[]>,
): VideoEntry {
  const twin = twinOf(own.twin);
  const track = twin?.id ?? own.video;
  const tags = tagsOf([said.get(track) ?? []], twin ? GUESSED : UNKNOWN);
  return {
    video: own.video,
    title: own.title,
    track,
    vocals: tags.vocals.value,
    needs_tags: tags.vocals.value === null || tags.functions.value.length === 0,
    blocked: tags.blocked,
    twin,
    offer: own.twin === undefined ? twinOf(own.offer) : null,
  };
}
