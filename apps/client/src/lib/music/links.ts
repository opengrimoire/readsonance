/** The sites that show a YouTube video. */
const SITES = [
  "youtube.com",
  "www.youtube.com",
  "m.youtube.com",
  "music.youtube.com",
  "www.youtube-nocookie.com",
];
const SHORT_SITE = "youtu.be";
/** The paths with the ID of a video in their second part. */
const PATHS = ["shorts", "embed", "live", "v"];
const VIDEO = /^[\w-]{11}$/;

/** What a text with links has. */
export interface Links {
  /** The IDs of the videos, each one only once. */
  readonly videos: readonly string[];
  /** It has a link of a playlist that names no video. */
  readonly hasPlaylist: boolean;
}

function toUrl(word: string): URL | null {
  const address = /^https?:\/\//i.test(word) ? word : `https://${word}`;
  return URL.canParse(address) ? new URL(address) : null;
}

function videoOf(url: URL): string | null {
  const [, first = "", second = ""] = url.pathname.split("/");
  let id: string | null = null;
  if (url.hostname === SHORT_SITE) id = first;
  else if (first === "watch") id = url.searchParams.get("v");
  else if (PATHS.includes(first)) id = second;
  return id !== null && VIDEO.test(id) ? id : null;
}

/**
 * Finds the videos in a text. It reads only the links, and asks YouTube nothing.
 *
 * @param text - What the person pasted.
 */
export function videosIn(text: string): Links {
  const urls = text
    .split(/[\s,<>"]+/)
    .map(toUrl)
    .filter((url) => url !== null && [...SITES, SHORT_SITE].includes(url.hostname));
  const videos = urls.flatMap((url) => (url && videoOf(url)) ?? []);
  return {
    videos: [...new Set(videos)],
    hasPlaylist: urls.some((url) => url?.pathname.startsWith("/playlist")),
  };
}
