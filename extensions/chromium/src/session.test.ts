import { afterEach, beforeEach, expect, test, vi } from "vitest";

import { PAGE, START, type Browser, type Happening, type Port } from "./browser.ts";
import { serve } from "./session.ts";

const TAB = 5;
const VIDEO = "AAAAAAAAAAA";
const OTHER = "BBBBBBBBBBB";

class Event<Values extends unknown[]> implements Happening<Values> {
  readonly #listeners: ((...values: Values) => void)[] = [];

  addListener(listener: (...values: Values) => void): void {
    this.#listeners.push(listener);
  }

  happen(...values: Values): void {
    for (const listener of this.#listeners) listener(...values);
  }
}

/** One end of a connection. The test is the other end. */
class FalsePort implements Port {
  readonly name: string;
  readonly sender: { tab: { id: number }; url: string };
  readonly onMessage = new Event<[unknown]>();
  readonly onDisconnect = new Event<[]>();
  readonly said: unknown[] = [];
  isClosed = false;

  constructor(name: string, tab = TAB, url = "https://www.youtube.com/") {
    this.name = name;
    this.sender = { tab: { id: tab }, url };
  }

  postMessage(message: unknown): void {
    if (this.isClosed) throw new Error("The connection is closed.");
    this.said.push(message);
  }

  disconnect(): void {
    this.isClosed = true;
  }

  hears(message: unknown): void {
    this.onMessage.happen(message);
  }

  /** The other side closes. */
  close(): void {
    this.isClosed = true;
    this.onDisconnect.happen();
  }
}

class FalseBrowser implements Browser {
  readonly hosts: FalsePort[] = [];
  readonly addresses: (string | undefined)[] = [];
  readonly stored: Record<string, unknown> = {};
  reloads = 0;

  readonly runtime = {
    onConnect: new Event<[Port]>(),
    connect: (): Port => {
      throw new Error("Only a page connects to the worker.");
    },
    connectNative: (name: string): Port => {
      const host = new FalsePort(name);
      this.hosts.push(host);
      return host;
    },
    reload: (): void => {
      this.reloads += 1;
    },
  };

  readonly storage = {
    session: {
      get: (): Promise<Record<string, unknown>> => Promise.resolve(this.stored),
      set: (values: Record<string, unknown>): Promise<void> => {
        Object.assign(this.stored, values);
        return Promise.resolve();
      },
      remove: (key: string): Promise<void> => {
        Reflect.deleteProperty(this.stored, key);
        return Promise.resolve();
      },
      setAccessLevel: (): Promise<void> => Promise.resolve(),
    },
  };

  readonly tabs = {
    onRemoved: new Event<[number]>(),
    update: (_tab: number, change: { url?: string }): Promise<unknown> => {
      if (change.url !== undefined) this.addresses.push(change.url);
      return Promise.resolve();
    },
  };

  opens(page: FalsePort): FalsePort {
    this.runtime.onConnect.happen(page);
    return page;
  }

  /** The tab of a new session, and the app. */
  async begins(): Promise<{ page: FalsePort; app: FalsePort }> {
    const page = this.opens(new FalsePort(`${START}mark`));
    const app = this.hosts.at(-1);
    if (!app) throw new Error("The worker did not start the host.");
    app.hears({ type: "welcome" });
    await Promise.resolve();
    return { page, app };
  }
}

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
  expect(app?.said).toEqual([{ type: "hello", protocol: 1, mark: "mark" }]);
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
  page.hears({ type: "hello", protocol: 1, mark: "again" });
  page.hears(null);
  expect(app.said).toHaveLength(1);
});
