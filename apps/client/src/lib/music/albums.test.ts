import { describe, expect, it } from "vitest";

import type { TrackEntry } from "../backend/types.ts";
import { albumsOf, findTracks } from "./albums.ts";

function track(title: string, album: string | null, number: number | null = null): TrackEntry {
  return {
    id: title,
    title,
    album,
    number,
    artist: "Somebody",
    vocals: null,
    tags_from: null,
    blocked: false,
  };
}

const TRACKS = [
  track("Loose", null),
  track("Second", "The sea", 2),
  track("Without number", "The sea"),
  track("First", "The sea", 1),
  track("Canción", "Another"),
];

describe("the albums", () => {
  it("have their tracks in order, and the loose ones come last", () => {
    const albums = albumsOf(TRACKS).map(({ name, tracks }) => [name, tracks.map(({ id }) => id)]);
    expect(albums).toEqual([
      ["Another", ["Canción"]],
      ["The sea", ["First", "Second", "Without number"]],
      [null, ["Loose"]],
    ]);
  });
});

describe("the search", () => {
  it("needs every word, in any field and without accents", () => {
    expect(findTracks(TRACKS, "SEA first").map(({ id }) => id)).toEqual(["First"]);
    expect(findTracks(TRACKS, "cancion").map(({ id }) => id)).toEqual(["Canción"]);
    expect(findTracks(TRACKS, "first another")).toEqual([]);
  });

  it("shows everything without a text", () => {
    expect(findTracks(TRACKS, "  ")).toHaveLength(TRACKS.length);
  });
});
