/** Invented music for the tests and the screenshots. No file belongs to it. */
import type { Correction, TagsSummary } from "./tags.ts";
import type { MusicFolder, TrackEntry } from "./types.ts";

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

/**
 * Applies what the person said. It takes the last word about each dimension.
 *
 * @param said - The corrections of each track. The first track stands for all of them.
 */
export function tagsOf(said: readonly (readonly Correction[])[]): TagsSummary {
  return (said[0] ?? []).reduce<TagsSummary>((tags, { field, value }) => {
    if (field === "blocked") return { ...tags, blocked: value };
    return { ...tags, [field]: value === null ? GUESSED[field] : { value, chosen: true } };
  }, GUESSED);
}
