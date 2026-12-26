import { afterEach, beforeEach, expect, test, vi } from "vitest";

import { FalseBrowser, FalsePort, TAB } from "../tests/browser.ts";
import { PAGE, START } from "./browser.ts";
import { PROTOCOL } from "./messages.ts";
import { serve } from "./session.ts";

const VIDEO = "AAAAAAAAAAA";
const OTHER = "BBBBBBBBBBB";

function play(number: number, video: string): unknown {
  return { type: "play", play: number, video, from: 0 };
}

function signal(number: number, name: string): unknown {
  return { type: "signal", play: number, signal: name };
}

function watch(video: string): FalsePort {
  return new FalsePort(PAGE, TAB, `https://www.youtube.com/watch?v=${video}`);
}

let browser: FalseBrowser;

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal("navigator", { onLine: true });
  browser = new FalseBrowser();
  serve(browser);
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

test("shows the mark, and controls the tab only after the welcome", async () => {
  const page = browser.opens(new FalsePort(`${START}mark`));
  const [app] = browser.hosts;
  expect(app?.said).toEqual([{ type: "hello", protocol: PROTOCOL, mark: "mark" }]);
  app?.hears(play(1, VIDEO));
  expect(app?.isClosed).toBe(true);
  expect(page.isClosed).toBe(true);
  expect(browser.addresses).toEqual([]);

  const next = await browser.begins();
  expect(browser.stored).toEqual({ tab: TAB });
  expect(next.page.said).toEqual([{ type: "attach", volume: 1, wanted: undefined }]);
});

test("a mark that the app refuses does not disturb the session", async () => {
  const { page, app } = await browser.begins();
  const stranger = browser.opens(new FalsePort(`${START}other`, 9));
  browser.hosts.at(-1)?.hears({ type: "refused", reason: "mark" });
  expect(stranger.isClosed).toBe(true);
  expect(page.isClosed || app.isClosed).toBe(false);
  expect(browser.reloads).toBe(0);
  expect(browser.stored).toEqual({ tab: TAB });
});

test("loads the version of the app when its own is another one", () => {
  browser.opens(new FalsePort(`${START}mark`));
  browser.hosts[0]?.hears({ type: "refused", reason: "version" });
  expect(browser.reloads).toBe(1);
});

test("a page of another tab stays alone", async () => {
  await browser.begins();
  const other = browser.opens(new FalsePort(PAGE, 9));
  expect(other.isClosed).toBe(true);
  expect(other.said).toEqual([]);
});

test("keeps what the app asks for while a page loads", async () => {
  const { page, app } = await browser.begins();
  app.hears(play(1, VIDEO));
  page.hears({ type: "left" });
  app.hears(play(2, OTHER));
  app.hears({ type: "volume", volume: 0.5 });
  app.hears({ type: "pause", play: 2 });
  app.hears({ type: "resume", play: 1 });
  page.close();
  // The page of the first choice still arrives.
  expect(browser.opens(watch(VIDEO)).said).toEqual([]);
  const wanted = { play: 2, video: OTHER, from: 0, state: "paused" };
  expect(browser.opens(watch(OTHER)).said).toEqual([{ type: "attach", volume: 0.5, wanted }]);
  expect(app.said).toHaveLength(1);
});

test("opens the next video when a page does not answer", async () => {
  const { app } = await browser.begins();
  app.hears(play(1, VIDEO));
  expect(browser.addresses).toEqual([]);
  vi.advanceTimersByTime(3000);
  expect(browser.addresses).toEqual([`https://www.youtube.com/watch?v=${VIDEO}&t=0s`]);
});

test("says that the person must look at a page that does not come", async () => {
  const { page, app } = await browser.begins();
  app.hears(play(1, VIDEO));
  page.hears({ type: "left" });
  page.close();
  vi.advanceTimersByTime(15_000);
  expect(app.said.at(-1)).toEqual(signal(1, "blocked"));
  // The person answered the question, and YouTube goes on.
  const late = browser.opens(watch(VIDEO));
  expect(late.said).toHaveLength(1);
  late.hears(signal(1, "sounding"));
  expect(app.said.at(-1)).toEqual(signal(1, "sounding"));
});

test("gives up on a page that nobody looks at, and keeps it quiet", async () => {
  const { page, app } = await browser.begins();
  app.hears(play(1, VIDEO));
  page.hears({ type: "left" });
  page.close();
  vi.advanceTimersByTime(60_000);
  expect(app.said.at(-1)).toEqual(signal(1, "failed"));
  // The app plays something else now.
  const wanted = { play: 1, video: VIDEO, from: 0, state: "stopped" };
  expect(browser.opens(watch(VIDEO)).said).toEqual([{ type: "attach", volume: 1, wanted }]);
});

test("waits for an ad before the next video", async () => {
  const { page, app } = await browser.begins();
  app.hears(play(1, VIDEO));
  page.hears({ type: "ad" });
  expect(app.said.at(-1)).toEqual(signal(1, "holding"));
  vi.advanceTimersByTime(60_000);
  expect(browser.addresses).toEqual([]);
  app.hears({ type: "pause", play: 1 });
  expect(page.said.at(-1)).toEqual({ type: "pause", play: 1 });
  app.hears(play(2, OTHER));
  expect(page.said.at(-1)).toEqual({ type: "leave" });
  page.hears({ type: "left" });
  expect(browser.addresses).toEqual([`https://www.youtube.com/watch?v=${OTHER}&t=0s`]);
});

test("a computer without network is not a page that waits", async () => {
  vi.stubGlobal("navigator", { onLine: false });
  const { page, app } = await browser.begins();
  app.hears(play(1, VIDEO));
  page.hears({ type: "left" });
  vi.advanceTimersByTime(15_000);
  expect(app.said.at(-1)).toEqual(signal(1, "failed"));
});

test("does not fight for a tab that the person leaves during the fade", async () => {
  const { page, app } = await browser.begins();
  app.hears(play(1, VIDEO));
  page.close();
  expect(app.said.at(-1)).toEqual(signal(1, "taken"));
  vi.advanceTimersByTime(60_000);
  expect(browser.addresses).toEqual([]);
  expect(browser.stored).toEqual({});
});

test("lets go of the page when the app closes or says something unknown", async () => {
  const first = await browser.begins();
  first.app.close();
  expect(first.page.isClosed).toBe(true);
  expect(browser.stored).toEqual({});

  const second = await browser.begins();
  second.app.hears({ type: "open", url: "https://example.org" });
  expect(second.page.isClosed && second.app.isClosed).toBe(true);
  expect(browser.addresses).toEqual([]);
});

test("ignores a page that says something unknown", async () => {
  const { page, app } = await browser.begins();
  page.hears({ type: "hello", protocol: PROTOCOL, mark: "again" });
  page.hears(null);
  expect(app.said).toHaveLength(1);
});
