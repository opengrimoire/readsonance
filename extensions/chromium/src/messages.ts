/**
 * What the app, the worker and the page say to each other. The first part is the same as in
 * `crates/readsonance-browser/src/message.rs`.
 */

/** The version of the messages. The app and the extension must have the same one. */
export const PROTOCOL = 2;

/** What the app asks for. */
export type Order =
  | { type: "play"; play: number; video: string; from: number }
  | { type: "pause"; play: number }
  | { type: "resume"; play: number }
  | { type: "stop"; play: number }
  | { type: "volume"; volume: number };

/** A message from the app. */
export type FromApp = Order | { type: "welcome" } | { type: "refused"; reason: "mark" | "version" };

const SIGNALS = [
  "sounding",
  "holding",
  "blocked",
  "ended",
  "unavailable",
  "failed",
  "paused",
  "resumed",
  "taken",
] as const;

/** What happened to a video. The Rust side explains each one. */
export type Signal = (typeof SIGNALS)[number];

/** A message to the app. */
export type ToApp =
  | { type: "hello"; protocol: number; mark: string }
  | { type: "signal"; play: number; signal: Signal }
  | { type: "strange" }
  | { type: "add"; protocol: number; video: string; title: string };

/** What the app says about a video that the person adds. */
export type Answer = "added" | "known" | "version" | "failed";

/** The video of a page, for the person who adds it. */
export interface Found {
  video: string;
  title: string;
}

/** The question of the worker to the page. */
export const WHICH = "which-video";

/** The app refuses a title with more characters. */
export const LONGEST_TITLE = 300;

/** A video that the app wants in the tab. */
export interface Wanted {
  play: number;
  video: string;
  /** Where it starts, in seconds. */
  from: number;
  /** What it must do when it is there. */
  state: "playing" | "paused" | "stopped";
}

/** A message from the worker to the page. */
export type ToPage =
  | { type: "attach"; volume: number; wanted?: Wanted | undefined }
  | { type: "leave" }
  | Exclude<Order, { type: "play" }>;

/** A message from the page to the worker. */
export type FromPage =
  | { type: "left" }
  /** An ad must end before the page can go. */
  | { type: "ad" }
  | { type: "strange" }
  | { type: "signal"; play: number; signal: Signal };

type Fields = Record<string, unknown>;

function fields(value: unknown): Fields | undefined {
  return typeof value === "object" && value !== null ? (value as Fields) : undefined;
}

function isPlay(value: unknown): value is number {
  return Number.isSafeInteger(value) && (value as number) >= 0;
}

function isBetween(value: unknown, low: number, high: number): value is number {
  return typeof value === "number" && value >= low && value <= high;
}

const VIDEO = /^[\w-]{11}$/;
/** No video is longer than this, in seconds. */
const LONGEST = 7 * 24 * 3600;

/** Whether this is the ID of a video. It cannot name another address. */
export function isVideo(value: unknown): value is string {
  return typeof value === "string" && VIDEO.test(value);
}

/** Checks a message from the app. It gives nothing when the message is not in the list. */
export function readFromApp(value: unknown): FromApp | undefined {
  const message = fields(value);
  switch (message?.["type"]) {
    case "welcome":
      return { type: "welcome" };
    case "refused": {
      const reason = message["reason"];
      return reason === "mark" || reason === "version" ? { type: "refused", reason } : undefined;
    }
    case "play": {
      const { play, video, from } = message;
      const isRight = isPlay(play) && isVideo(video) && isBetween(from, 0, LONGEST);
      return isRight ? { type: "play", play, video, from } : undefined;
    }
    case "pause":
    case "resume":
    case "stop": {
      const { type, play } = message;
      return isPlay(play) ? { type, play } : undefined;
    }
    case "volume": {
      const { volume } = message;
      return isBetween(volume, 0, 1) ? { type: "volume", volume } : undefined;
    }
    default:
      return undefined;
  }
}

/** Checks the answer of the app about a new video. */
export function readAnswer(value: unknown): Answer | undefined {
  const message = fields(value);
  switch (message?.["type"]) {
    case "added":
    case "known":
      return message["type"];
    case "refused": {
      const reason = message["reason"];
      return reason === "version" || reason === "failed" ? reason : undefined;
    }
    default:
      return undefined;
  }
}

/** Checks what a page says about its video. */
export function readFound(value: unknown): Found | undefined {
  const { video, title } = fields(value) ?? {};
  if (!isVideo(video) || typeof title !== "string") return undefined;
  const characters = Array.from(title.toWellFormed());
  return { video, title: characters.slice(0, LONGEST_TITLE).join("") };
}

/** Checks a message from the page, which is the part that a hostile site could reach. */
export function readFromPage(value: unknown): FromPage | undefined {
  const message = fields(value);
  switch (message?.["type"]) {
    case "ad":
      return { type: "ad" };
    case "left":
      return { type: "left" };
    case "strange":
      return { type: "strange" };
    case "signal": {
      const { play } = message;
      const signal = SIGNALS.find((known) => known === message["signal"]);
      return isPlay(play) && signal ? { type: "signal", play, signal } : undefined;
    }
    default:
      return undefined;
  }
}
