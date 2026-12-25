import type { TrackEntry } from "../backend/types.ts";

/** Tracks with the same album, in the order of the album. */
export interface Album {
  /** The name, or `null` for the tracks without an album. */
  readonly name: string | null;
  readonly tracks: readonly TrackEntry[];
}

/** Writes a text without capital letters and accents, so that a search finds more. */
function simple(text: string): string {
  return text
    .normalize("NFD")
    .replace(/\p{Mn}/gu, "")
    .toLowerCase();
}

function compareTracks(first: TrackEntry, second: TrackEntry): number {
  const last = Number.MAX_SAFE_INTEGER;
  return (
    (first.number ?? last) - (second.number ?? last) ||
    first.title.localeCompare(second.title, undefined, { numeric: true })
  );
}

/**
 * Puts the tracks in their albums. The ones without an album come last.
 *
 * @param tracks - All tracks, in any order.
 */
export function albumsOf(tracks: readonly TrackEntry[]): readonly Album[] {
  const groups = Map.groupBy(tracks, (track) => track.album);
  return [...groups]
    .map(([name, members]) => ({ name, tracks: members.toSorted(compareTracks) }))
    .toSorted((first, second) => {
      if (first.name === null || second.name === null) return first.name === null ? 1 : -1;
      return first.name.localeCompare(second.name, undefined, { numeric: true });
    });
}

/**
 * Keeps the tracks that have every word of a search in their title, artist or album.
 *
 * @param tracks - All tracks.
 * @param query - What the person typed.
 */
export function findTracks(tracks: readonly TrackEntry[], query: string): readonly TrackEntry[] {
  const words = simple(query).split(/\s+/).filter(Boolean);
  if (words.length === 0) return tracks;
  return tracks.filter(({ title, artist, album }) => {
    const text = simple([title, artist, album].filter(Boolean).join(" "));
    return words.every((word) => text.includes(word));
  });
}
