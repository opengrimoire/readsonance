/**
 * Tries the Android package in an emulator or a phone, as a person does: it adds music and a book
 * with the windows of the system, reads, plays a track and uses the media controls.
 *
 * Usage: `node scripts/try-android.ts APP.apk`. `adb` must see one device that speaks English. It
 * needs `zip`. The pictures and the log go to `apps/client/dist-shots/android`. The app on the
 * device loses its data.
 */

import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as wait } from "node:timers/promises";

const APP = "org.opengrimoire.readsonance.test";
const ACTIVITY = `${APP}/org.opengrimoire.readsonance.MainActivity`;
/** An emulator that translates the code of another processor is slow. */
const PATIENCE_MS = 180_000;
const PAUSE_MS = 1500;
/** How long a new device can be busy, and the load of a calm one, in waiting processes. */
const CALM_MS = 480_000;
const CALM_LOAD = 2;
/** Longer than a phone keeps a sound without a service. */
const DARK_MS = 15_000;
/** How long the music can take to start, and how often something is touched that did nothing. */
const START_MS = 30_000;
const ATTEMPTS = 3;
const LARGEST_ANSWER = 64 * 1024 * 1024;

const TRACK = "Quiet village";
const ALBUM = "Village songs";
const TRACK_SECONDS = 300;
const TRACK_RATE = 8000;
const TONE = 220;

const root = resolve(import.meta.dirname, "..");
const output = join(root, "apps/client/dist-shots/android");

/** Something on the screen, as a screen reader gets it. */
interface Item {
  readonly text: string;
  readonly x: number;
  readonly y: number;
}

function adb(...command: readonly string[]): Buffer {
  return execFileSync("adb", command, {
    maxBuffer: LARGEST_ANSWER,
    stdio: ["ignore", "pipe", "inherit"],
  });
}

function shell(command: string): string {
  return adb("shell", command).toString();
}

let pictures = 0;

function takePicture(name: string): void {
  pictures += 1;
  const file = `${String(pictures).padStart(2, "0")}-${name}.png`;
  writeFileSync(join(output, file), adb("exec-out", "screencap", "-p"));
}

function plain(text: string): string {
  return text
    .replaceAll("&lt;", "<")
    .replaceAll("&gt;", ">")
    .replaceAll("&quot;", '"')
    .replaceAll("&apos;", "'")
    .replaceAll("&amp;", "&");
}

function readScreen(): readonly Item[] {
  let dump: string;
  try {
    dump = adb("exec-out", "uiautomator", "dump", "/dev/tty").toString();
  } catch {
    // It fails while something moves on the screen.
    return [];
  }
  return [...dump.matchAll(/<node [^>]*>/g)].flatMap(([node]) => {
    const read = (name: string): string =>
      plain(new RegExp(` ${name}="([^"]*)"`).exec(node)?.[1] ?? "").trim();
    const bounds = /^\[(\d+),(\d+)\]\[(\d+),(\d+)\]$/.exec(read("bounds"));
    const text = read("text") || read("content-desc");
    if (!bounds || text === "") return [];
    const [left = 0, top = 0, right = 0, bottom = 0] = bounds.slice(1).map(Number);
    // The page also lists what is under the edge of the screen, with no size.
    if (right <= left || bottom <= top) return [];
    return [{ text, x: Math.round((left + right) / 2), y: Math.round((top + bottom) / 2) }];
  });
}

function isRunning(): boolean {
  try {
    return shell(`pidof ${APP}`).trim() !== "";
  } catch {
    return false;
  }
}

/**
 * Waits until the device has little to do. A new one works for minutes after it starts, and the
 * system closes an app that has to wait for the processor.
 */
async function waitForCalm(): Promise<void> {
  const end = Date.now() + CALM_MS;
  for (;;) {
    const load = Number(shell("cat /proc/loadavg").split(" ")[0]);
    console.log(`load ${String(load)}`);
    if (load < CALM_LOAD) return;
    if (Date.now() > end) {
      console.warn("The device is still busy, so the next steps can fail.");
      return;
    }
    await wait(10 * PAUSE_MS);
  }
}

/** Asks again until there is an answer. */
async function until<Answer>(what: string, ask: () => Answer | undefined): Promise<Answer> {
  const end = Date.now() + PATIENCE_MS;
  for (;;) {
    const answer = ask();
    if (answer !== undefined) return answer;
    if (!isRunning()) throw new Error(`The app stopped before this: ${what}`);
    if (Date.now() > end) throw new Error(`This did not happen: ${what}`);
    await wait(PAUSE_MS);
  }
}

const find = (text: RegExp): Promise<Item> =>
  until(`${String(text)} is on the screen`, () =>
    readScreen().find((item) => text.test(item.text)),
  );

const press = (key: string): string => shell(`input keyevent KEYCODE_${key}`);

/**
 * Touches something until the next thing shows. A slow device loses a touch while a window opens,
 * and a person touches again.
 */
async function tap(text: RegExp, next: RegExp): Promise<void> {
  await until(`touching ${String(text)} shows ${String(next)}`, () => {
    const items = readScreen();
    if (items.some((item) => next.test(item.text))) return true;
    const item = items.find((each) => text.test(each.text));
    if (item) shell(`input tap ${String(item.x)} ${String(item.y)}`);
    return undefined;
  });
}

/**
 * Touches something that a second touch would undo, such as a choice. The texts of the page can
 * come late, so it looks for the result in another way before it touches again.
 */
async function tapOnce(text: RegExp, isDone: () => Promise<boolean>): Promise<void> {
  for (let attempt = 1; attempt <= ATTEMPTS; attempt += 1) {
    const { x, y } = await find(text);
    shell(`input tap ${String(x)} ${String(y)}`);
    await wait(PAUSE_MS * 2);
    if (await isDone()) return;
    console.warn(`Touch ${String(attempt)} of ${String(text)} did nothing.`);
  }
  throw new Error(`Touching ${String(text)} did nothing`);
}

/** The state of the media controls, such as `PLAYING`, when they belong to the app. */
function mediaState(): string | undefined {
  const sessions = shell("dumpsys media_session");
  const start = sessions.indexOf(`package=${APP}`);
  if (start === -1) return undefined;
  return /state=PlaybackState \{state=(\w+)/.exec(sessions.slice(start))?.[1];
}

const waitForMedia = (state: string): Promise<true> =>
  until(`the media controls say ${state}`, () => (mediaState() === state ? true : undefined));

/** Waits until the system plays sound of the app. The media controls show only what the app says. */
const waitForSound = (): Promise<true> =>
  until("the app gives sound to the system", () => {
    const process = shell(`pidof ${APP}`).trim();
    return new RegExp(`u/pid:\\d+/${process} state:started`).test(shell("dumpsys audio"))
      ? true
      : undefined;
  });

/** Makes a quiet tone. The words of its name are its only tags. */
function makeTrack(file: string): void {
  const samples = TRACK_SECONDS * TRACK_RATE;
  const sound = Buffer.alloc(44 + samples * 2);
  sound.write("RIFF", 0);
  sound.writeUInt32LE(36 + samples * 2, 4);
  sound.write("WAVEfmt ", 8);
  sound.writeUInt32LE(16, 16);
  sound.writeUInt16LE(1, 20);
  sound.writeUInt16LE(1, 22);
  sound.writeUInt32LE(TRACK_RATE, 24);
  sound.writeUInt32LE(TRACK_RATE * 2, 28);
  sound.writeUInt16LE(2, 32);
  sound.writeUInt16LE(16, 34);
  sound.write("data", 36);
  sound.writeUInt32LE(samples * 2, 40);
  for (let sample = 0; sample < samples; sample += 1) {
    const level = Math.sin((2 * Math.PI * TONE * sample) / TRACK_RATE);
    sound.writeInt16LE(Math.round(level * 6000), 44 + sample * 2);
  }
  writeFileSync(file, sound);
}

function copyFiles(): void {
  const folder = mkdtempSync(join(tmpdir(), "readsonance-android-"));
  try {
    const book = join(folder, "alice.epub");
    const parts = ["mimetype", "META-INF", "OEBPS"];
    execFileSync("zip", ["-q", "-X", "-r", book, ...parts], {
      cwd: join(root, "fixtures/books/alice"),
    });
    adb("push", book, "/sdcard/Download/alice.epub");
    const track = join(folder, `${TRACK}.wav`);
    makeTrack(track);
    shell(`mkdir -p '/sdcard/Music/${ALBUM}'`);
    adb("push", track, `/sdcard/Music/${ALBUM}/${TRACK}.wav`);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

async function addMusic(): Promise<void> {
  await tap(/^Music$/, /^Add folder$/);
  await tap(/^Add folder$/, /^use this folder$/i);
  takePicture("folder-window");
  await tap(/^use this folder$/i, /^allow$/i);
  await tap(/^allow$/i, new RegExp(ALBUM));
  takePicture("music");
  press("BACK");
}

async function addBook(): Promise<void> {
  await tap(/^Add books$/, /^Show roots$/);
  await wait(PAUSE_MS);
  if (!readScreen().some(({ text }) => text === "alice.epub")) {
    await tap(/^Show roots$/, /^Downloads$/);
    await tap(/^Downloads$/, /^alice\.epub$/);
  }
  takePicture("book-window");
  await tap(/^alice\.epub$/, /Alice.s Adventures in Wonderland/);
  takePicture("library");
}

/** How far the reader is. Without its bars the page says it in one text with the chapter. */
const percent = (): number | undefined => {
  for (const { text } of readScreen()) {
    const found = /(\d+)%$/.exec(text)?.[1];
    if (found !== undefined) return Number(found);
  }
  return undefined;
};

async function read(): Promise<void> {
  await tap(/Alice.s Adventures in Wonderland/, /^\d+%$/);
  const start = await until("the book shows a place", percent);
  takePicture("book");
  const [width = 0, height = 0] = (/(\d+)x(\d+)/.exec(shell("wm size"))?.slice(1) ?? []).map(
    Number,
  );
  await until("touching the side turns the page", () => {
    shell(`input tap ${String(Math.round(width * 0.92))} ${String(Math.round(height / 2))}`);
    return (percent() ?? 0) > start ? true : undefined;
  });
  takePicture("next-page");
  shell("settings put system accelerometer_rotation 0");
  shell("settings put system user_rotation 1");
  await wait(PAUSE_MS * 2);
  takePicture("sideways");
  shell("settings put system user_rotation 0");
  await wait(PAUSE_MS * 2);
  // A touch in the middle shows the bars.
  await until("touching the middle shows the bars", () => {
    if (readScreen().some(({ text }) => /^Music$/.test(text))) return true;
    shell(`input tap ${String(Math.round(width / 2))} ${String(Math.round(height / 2))}`);
    return undefined;
  });
}

/** Plays the track as the theme of a character, which needs no model. */
async function play(): Promise<void> {
  // The name alone, because the text of the page is on the screen too.
  const alice = new RegExp(`^Alice\\s*(Without a theme|${ALBUM}.*)?$`);
  const listen = new RegExp(`^Listen to ${TRACK}$`);
  await tap(/^Music$/, /^Characters$/);
  takePicture("panel");
  await tap(/^Characters$/, alice);
  await tap(alice, /^Choose tracks$/);
  await tap(/^Choose tracks$/, new RegExp(`^${TRACK}`));
  await tapOnce(new RegExp(`^${TRACK}`), async () => {
    press("BACK");
    await find(/^Scenes of the book$/);
    await tap(/^Characters$/, alice);
    await tap(alice, /^Choose tracks$/);
    if (readScreen().some((item) => listen.test(item.text))) return true;
    await tap(/^Choose tracks$/, new RegExp(`^${TRACK}`));
    return false;
  });
  await tapOnce(listen, async () => {
    const end = Date.now() + START_MS;
    while (mediaState() !== "PLAYING") {
      if (Date.now() > end) return false;
      await wait(PAUSE_MS);
    }
    return true;
  });
  await waitForSound();
  takePicture("playing");
}

async function useControls(): Promise<void> {
  press("MEDIA_PAUSE");
  await waitForMedia("PAUSED");
  press("MEDIA_PLAY");
  await waitForMedia("PLAYING");
  await waitForSound();
  shell("cmd statusbar expand-notifications");
  await wait(PAUSE_MS * 2);
  takePicture("notification");
  shell("cmd statusbar collapse");
  press("SLEEP");
  await wait(DARK_MS);
  if (mediaState() !== "PLAYING") throw new Error("The music stopped with the screen off");
  press("WAKEUP");
  shell("wm dismiss-keyguard");
}

/** Each press leaves one thing. The last one shows the screen of the phone, and the music goes on. */
async function goBack(): Promise<void> {
  await find(/^Characters$/);
  press("BACK");
  // While a track plays, the panel is longer than the screen, and only its first part is listed.
  await find(/^Never play it$/);
  press("BACK");
  await wait(PAUSE_MS);
  press("BACK");
  // The label of an icon that only the library has.
  await find(/^Devices$/);
  press("BACK");
  await until("the app leaves the screen", () =>
    shell("dumpsys activity activities").includes(`ResumedActivity: ActivityRecord{`) &&
    !/ResumedActivity:.*readsonance/.test(shell("dumpsys activity activities"))
      ? true
      : undefined,
  );
  if (mediaState() !== "PLAYING") throw new Error("The music stopped when the app left the screen");
  await waitForSound();
  shell(`am start -W -n ${ACTIVITY}`);
  await find(/^Devices$/);
  takePicture("again");
}

/** What the system says about the app, and the files where it goes. */
const SERVICES = {
  media_session: "media-session.txt",
  audio: "audio.txt",
  [`activity services ${APP}`]: "services.txt",
  [`meminfo ${APP}`]: "memory.txt",
};

/** Keeps something that helps to understand a failure. It never hides that failure. */
function note(what: string, keep: () => void): void {
  try {
    keep();
  } catch (error) {
    console.error(`This cannot be kept: ${what}`, error);
  }
}

async function main(): Promise<void> {
  const file = process.argv[2];
  if (file === undefined) throw new Error("Give the path of the package");
  mkdirSync(output, { recursive: true });
  // The emulator is slow when it starts. Without this, the system covers the app to say that some
  // other app does not answer.
  shell("settings put global hide_error_dialogs 1");
  // Without this, a notification of the system can cover a button and take the touch.
  shell("settings put global heads_up_notifications_enabled 0");
  adb("install", "-r", file);
  shell(`pm clear ${APP}`);
  copyFiles();
  await waitForCalm();
  adb("logcat", "-c");
  try {
    shell(`am start -W -n ${ACTIVITY}`);
    await find(/^Add books$/);
    takePicture("empty-library");
    for (const step of [addMusic, addBook, read, play, useControls, goBack]) {
      console.log(step.name);
      await step();
    }
  } catch (error) {
    note("the picture", () => {
      takePicture("failed");
    });
    note("the texts of the screen", () => {
      writeFileSync(
        join(output, "screen.txt"),
        readScreen()
          .map(({ text, x, y }) => `${String(x)},${String(y)} ${text}`)
          .join("\n"),
      );
    });
    throw error;
  } finally {
    note("the log", () => {
      writeFileSync(join(output, "log.txt"), adb("logcat", "-d"));
    });
    for (const [service, name] of Object.entries(SERVICES)) {
      note(name, () => {
        writeFileSync(join(output, name), shell(`dumpsys ${service}`));
      });
    }
  }
}

await main();
