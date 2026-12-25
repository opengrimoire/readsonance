import { spawn, type ChildProcessWithoutNullStreams } from "node:child_process";
import { chmod, mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

import {
  chromium,
  test as base,
  expect,
  type BrowserContext,
  type CDPSession,
  type Page,
  type Worker,
} from "@playwright/test";

import english from "../public/_locales/en/messages.json" with { type: "json" };
import { PROGRAMS } from "./build.ts";
import { PAGE } from "./youtube.ts";

const EXTENSION = fileURLToPath(new URL("../dist", import.meta.url));

/** The texts of the extension in the language of the test browser. */
export const TEXTS = {
  added: english.added.message,
  known: english.known.message,
  noVideo: english.noVideo.message,
  noApp: english.noApp.message,
};

/** What Playwright turns off, although a normal browser has it. */
const NORMAL = [
  "--disable-back-forward-cache",
  "--disable-background-timer-throttling",
  "--disable-backgrounding-occluded-windows",
  "--disable-renderer-backgrounding",
];

/** The name of an example program, and what it needs to know. */
type Program = [name: string, ...rest: string[]];

/** The false app, which has the real connection with the extension. */
export class App {
  readonly lines: string[] = [];
  readonly #process: ChildProcessWithoutNullStreams;
  #read = 0;

  /** Starts one of the example programs. The rest of `program` goes after the paths. */
  constructor(home: string, [name, ...rest]: Program) {
    const host = join(PROGRAMS, "readsonance-browser-host");
    this.#process = spawn(join(PROGRAMS, "examples", name), [home, host, EXTENSION, ...rest]);
    createInterface(this.#process.stdout).on("line", (line) => this.lines.push(line));
    this.#process.stderr.on("data", (text: Buffer) => {
      process.stderr.write(text);
    });
  }

  say(order: string): void {
    this.#process.stdin.write(`${order}\n`);
  }

  /** Waits for a line that comes after the last one that a test waited for. */
  async hears(line: string | RegExp): Promise<string> {
    let found = "";
    await expect(() => {
      const index = this.lines.findIndex(
        (own, at) => at >= this.#read && (typeof line === "string" ? own === line : line.test(own)),
      );
      expect(index, `${String(line)} in ${JSON.stringify(this.lines)}`).toBeGreaterThanOrEqual(0);
      found = this.lines[index] ?? "";
      this.#read = index + 1;
    }).toPass({ timeout: 25_000, intervals: [50] });
    return found;
  }

  hearsSignal(play: number, signal: string): Promise<string> {
    return this.hears(`Signal { play: ${play}, signal: ${signal} }`);
  }

  kill(): void {
    this.#process.kill("SIGKILL");
  }
}

/** What a tab does. */
export interface Look {
  isPaused: boolean;
  volume: number;
  time: number;
  address: string;
  log: string[];
}

/** A tab of the browser. */
export class Tab {
  readonly page: Page;
  readonly #session: CDPSession;

  constructor(page: Page, session: CDPSession) {
    this.page = page;
    this.#session = session;
  }

  /** Runs a script in the page. The one of Playwright counts as a click of the person. */
  async run<Value>(script: string): Promise<Value> {
    const { result } = await this.#session.send("Runtime.evaluate", {
      expression: script,
      returnByValue: true,
      userGesture: false,
    });
    return result.value as Value;
  }

  look(): Promise<Look> {
    return this.run(`(() => {
      const video = document.querySelector("video");
      return {
        isPaused: video.paused,
        volume: video.volume,
        time: video.currentTime,
        address: location.pathname + location.search,
        log: window.log,
      };
    })()`);
  }

  async isPaused(expected: boolean): Promise<void> {
    await expect.poll(async () => (await this.look()).isPaused).toBe(expected);
  }

  async hasVolume(expected: number): Promise<void> {
    await expect.poll(async () => (await this.look()).volume).toBeCloseTo(expected, 2);
  }
}

/** Everything that a test needs. */
export class Stage {
  readonly app: App;
  readonly context: BrowserContext;

  constructor(app: App, context: BrowserContext) {
    this.app = app;
    this.context = context;
  }

  async open(address: string): Promise<Tab> {
    const page = await this.context.newPage();
    const tab = new Tab(page, await this.context.newCDPSession(page));
    await page.goto(address);
    return tab;
  }

  /**
   * Presses the button of the extension for the tab in front. No test can reach the toolbar, so the
   * event of the browser stands in for the press.
   */
  async press(): Promise<void> {
    const worker = await this.#worker();
    await worker.evaluate(`(async () => {
      const [tab] = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
      chrome.action.onClicked.dispatch(tab);
    })()`);
  }

  /** What the button shows for the tab in front. */
  async button(): Promise<{ text: string; title: string }> {
    const worker = await this.#worker();
    return worker.evaluate(`(async () => {
      const [{ id: tabId }] = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
      const { getBadgeText, getTitle } = chrome.action;
      return { text: await getBadgeText({ tabId }), title: await getTitle({ tabId }) };
    })()`);
  }

  async #worker(): Promise<Worker> {
    return this.context.serviceWorkers()[0] ?? this.context.waitForEvent("serviceworker");
  }

  /** Opens the tab of a session, as the app does. */
  async begin(): Promise<Tab> {
    this.app.say("begin");
    const line = await this.app.hears(/^Mark /);
    const tab = await this.open(`https://www.youtube.com/#readsonance=${line.slice(5)}`);
    await this.app.hears("Connected");
    return tab;
  }
}

/** Options of a test. */
export interface Options {
  /** Whether a page can play sound before a click. */
  canPlay: boolean;
  /** The false app. */
  program: Program;
}

/** A test with its own browser profile, app and home folder. */
export const test = base.extend<Options & { stage: Stage }>({
  canPlay: [true, { option: true }],
  // The outer list has the options of Playwright.
  program: [["app"], { option: true }],
  stage: async ({ canPlay, program }, use) => {
    const home = await mkdtemp(join(tmpdir(), "rs-ext-"));
    const profile = join(home, "config", "chromium");
    await mkdir(profile, { recursive: true });
    await mkdir(join(home, "bin"));
    // The setup looks for both before it writes in a profile.
    await writeFile(join(profile, "Local State"), "{}");
    await writeFile(join(home, "bin", "chromium"), "");
    await chmod(join(home, "bin", "chromium"), 0o700);
    const app = new App(home, program);
    await app.hears("Ready");
    const policy = canPlay ? "no-user-gesture-required" : "document-user-activation-required";
    const context = await chromium.launchPersistentContext(profile, {
      channel: "chromium",
      headless: true,
      ignoreDefaultArgs: NORMAL,
      args: [
        `--disable-extensions-except=${EXTENSION}`,
        `--load-extension=${EXTENSION}`,
        `--autoplay-policy=${policy}`,
        // No name leads anywhere, so a mistake can never reach the real site.
        "--host-resolver-rules=MAP * ~NOTFOUND",
      ],
    });
    await context.route("**/*", (route) =>
      route.request().url().startsWith("https://www.youtube.com/")
        ? route.fulfill({ contentType: "text/html", body: PAGE })
        : route.abort(),
    );
    await use(new Stage(app, context));
    await context.close();
    app.kill();
    await rm(home, { recursive: true, force: true, maxRetries: 5 });
  },
});

export { expect };
