import { expect, test } from "vitest";

import { addressOf, videoIn } from "./address.ts";
import { readFromApp, readFromPage } from "./messages.ts";

const VIDEO = "AAAAAAA-_09";

test("reads the orders of the app", () => {
  for (const message of [
    { type: "welcome" },
    { type: "refused", reason: "version" },
    { type: "play", play: 3, video: VIDEO, from: 12.5 },
    { type: "pause", play: 3 },
    { type: "volume", volume: 0 },
  ]) {
    expect(readFromApp(message)).toEqual(message);
  }
});

test("refuses damaged and hostile orders", () => {
  for (const message of [
    undefined,
    null,
    "play",
    [],
    {},
    { type: "open", url: "https://example.org" },
    { type: "refused", reason: "other" },
    { type: "play", play: 3, video: "https://example.org", from: 0 },
    { type: "play", play: 3, video: "../../watch", from: 0 },
    { type: "play", play: 3, video: `${VIDEO}\n`, from: 0 },
    { type: "play", play: 3, video: VIDEO, from: -1 },
    { type: "play", play: 3, video: VIDEO, from: Number.NaN },
    { type: "play", play: 3, video: VIDEO, from: "0" },
    { type: "play", play: 1.5, video: VIDEO, from: 0 },
    { type: "pause" },
    { type: "volume", volume: 1.1 },
    { type: "volume", volume: Infinity },
  ]) {
    expect(readFromApp(message), JSON.stringify(message)).toBeUndefined();
  }
});

test("keeps only the known parts of a message", () => {
  const message = { type: "signal", play: 1, signal: "ended", more: "text" };
  expect(readFromPage(message)).toEqual({ type: "signal", play: 1, signal: "ended" });
  expect(readFromPage({ ...message, signal: "other" })).toBeUndefined();
  expect(readFromPage({ ...message, play: -1 })).toBeUndefined();
  expect(readFromPage({ type: "hello" })).toBeUndefined();
});

test("knows the video of an address", () => {
  expect(videoIn(addressOf(VIDEO, 12.7))).toBe(VIDEO);
  expect(addressOf(VIDEO, 12.7)).toBe(`https://www.youtube.com/watch?v=${VIDEO}&t=12s`);
  for (const address of [
    undefined,
    "",
    "https://www.youtube.com/",
    `https://www.youtube.com/shorts/${VIDEO}`,
    `https://example.org/watch?v=${VIDEO}`,
    `http://www.youtube.com/watch?v=${VIDEO}`,
    "https://www.youtube.com/watch?v=short",
  ]) {
    expect(videoIn(address), address).toBeUndefined();
  }
});
