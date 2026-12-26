import { afterEach, beforeEach, expect, test, vi } from "vitest";

import { FalseBrowser, TAB, type FalsePort } from "../tests/browser.ts";
import { serveButton } from "./add.ts";
import { LONGEST_TITLE, PROTOCOL } from "./messages.ts";
import { serve } from "./session.ts";

const FOUND = { video: "AAAAAAAAAAA", title: "The sea" };

let browser: FalseBrowser;

/** Presses the button, and gives the new connection with the app. */
async function press(): Promise<FalsePort | undefined> {
  const before = browser.hosts.length;
  browser.action.onClicked.happen({ id: TAB });
  await vi.advanceTimersByTimeAsync(0);
  return browser.hosts[before];
}

async function shows(text: string, title: string): Promise<void> {
  await vi.advanceTimersByTimeAsync(0);
  expect(browser.button).toEqual({ text, title });
}

beforeEach(() => {
  vi.useFakeTimers();
  browser = new FalseBrowser();
  browser.found = FOUND;
  serve(browser);
  serveButton(browser);
});

afterEach(() => {
  vi.useRealTimers();
});

test("adds the video of the tab", async () => {
  const app = await press();
  expect(app?.said).toEqual([{ type: "add", protocol: PROTOCOL, ...FOUND }]);
  await shows("", "");
  app?.hears({ type: "added" });
  await shows("✓", "added");
  expect(app?.isClosed).toBe(true);
  await vi.advanceTimersByTimeAsync(5_000);
  await shows("", "add");

  (await press())?.hears({ type: "known" });
  await shows("✓", "known");
});

test("says what is wrong", async () => {
  (await press())?.hears({ type: "refused", reason: "failed" });
  await shows("!", "failed");
  (await press())?.hears({ type: "play" });
  await shows("!", "failed");
  (await press())?.close();
  await shows("!", "noApp");
  for (const found of [undefined, {}, { ...FOUND, video: "../watch" }, { video: FOUND.video }]) {
    browser.found = found;
    expect(await press()).toBeUndefined();
    await shows("!", "noVideo");
  }
  expect(browser.reloads).toBe(0);
});

test("loads the version of the app when its own is another one", async () => {
  (await press())?.hears({ type: "refused", reason: "version" });
  await shows("", "");
  expect(browser.reloads).toBe(1);
});

test("cuts a long title between two characters", async () => {
  browser.found = { ...FOUND, title: "🎵".repeat(LONGEST_TITLE + 5) };
  expect((await press())?.said).toMatchObject([{ title: "🎵".repeat(LONGEST_TITLE) }]);
});

test("does not disturb the session", async () => {
  const { page, app } = await browser.begins();
  const before = app.said.length;
  (await press())?.hears({ type: "added" });
  await shows("✓", "added");
  expect(app.isClosed || page.isClosed).toBe(false);
  expect(app.said).toHaveLength(before);
  expect(browser.stored).toEqual({ tab: TAB });
});
