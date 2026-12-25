import { describe, expect, it } from "vitest";

import { videosIn } from "./links.ts";

describe("videosIn", () => {
  it("reads every kind of link of a video", () => {
    const links = [
      "https://www.youtube.com/watch?v=AAAAAAAAAA1&list=PL1&t=30s",
      "youtu.be/AAAAAAAAAA2?si=x",
      "https://m.youtube.com/shorts/AAAAAAAAAA3",
      "http://music.youtube.com/watch?v=AAAAAAAAAA4",
      "https://youtube.com/live/AAAAAAAAAA5?feature=share",
      "https://www.youtube-nocookie.com/embed/AAAAAAAAAA6",
    ];
    const ids = [1, 2, 3, 4, 5, 6].map((number) => `AAAAAAAAAA${String(number)}`);
    expect(videosIn(links.join("\n")).videos).toEqual(ids);
    expect(videosIn(links.join(", ")).videos).toEqual(ids);
  });

  it("gives a repeated video only once", () => {
    const text = "youtu.be/AAAAAAAAAA1 https://www.youtube.com/watch?v=AAAAAAAAAA1";
    expect(videosIn(text)).toEqual({ videos: ["AAAAAAAAAA1"], hasPlaylist: false });
  });

  it("recognizes a playlist without a video", () => {
    const text = "https://www.youtube.com/playlist?list=PL1";
    expect(videosIn(text)).toEqual({ videos: [], hasPlaylist: true });
  });

  it("refuses other pages and other text", () => {
    for (const text of [
      "",
      "AAAAAAAAAA1",
      "https://example.com/watch?v=AAAAAAAAAA1",
      "https://youtube.com.example.com/watch?v=AAAAAAAAAA1",
      "https://www.youtube.com/watch?v=short",
      "https://www.youtube.com/@somebody",
      "javascript:alert(1)",
      "https://[",
    ]) {
      expect(videosIn(text), text).toEqual({ videos: [], hasPlaylist: false });
    }
  });
});
