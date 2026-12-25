/**
 * Tries the Android package in an emulator or a phone: it opens, shows the empty library and does
 * not stop.
 *
 * Usage: `node scripts/try-android.ts APP.apk`. `adb` must see one device. The pictures and the log
 * go to `apps/client/dist-shots/android`. The app on the device loses its data.
 */

import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { setTimeout as wait } from "node:timers/promises";

const APP = "org.opengrimoire.readsonance.test";
const ACTIVITY = `${APP}/org.opengrimoire.readsonance.MainActivity`;
/** An emulator that translates the code of another processor is slow. */
const PATIENCE_MS = 180_000;
const PAUSE_MS = 2000;
const LARGEST_ANSWER = 64 * 1024 * 1024;

const output = resolve(import.meta.dirname, "../apps/client/dist-shots/android");

function adb(...command: readonly string[]): Buffer {
  return execFileSync("adb", command, {
    maxBuffer: LARGEST_ANSWER,
    stdio: ["ignore", "pipe", "inherit"],
  });
}

function shell(...command: readonly string[]): string {
  return adb("shell", ...command).toString();
}

function takePicture(name: string): void {
  writeFileSync(join(output, `${name}.png`), adb("exec-out", "screencap", "-p"));
}

/** The texts on the screen, as a screen reader gets them. */
function readScreen(): string {
  try {
    return adb("exec-out", "uiautomator", "dump", "/dev/tty").toString();
  } catch {
    // It fails while something moves on the screen.
    return "";
  }
}

function isRunning(): boolean {
  try {
    return shell("pidof", APP).trim() !== "";
  } catch {
    return false;
  }
}

/** Waits until a text is on the screen. */
async function find(text: string): Promise<void> {
  const end = Date.now() + PATIENCE_MS;
  while (!readScreen().includes(`"${text}"`)) {
    if (!isRunning()) throw new Error("The app stopped");
    if (Date.now() > end) throw new Error(`“${text}” is not on the screen`);
    await wait(PAUSE_MS);
  }
}

async function main(): Promise<void> {
  const file = process.argv[2];
  if (file === undefined) throw new Error("Give the path of the package");
  mkdirSync(output, { recursive: true });
  adb("install", "-r", file);
  shell("pm", "clear", APP);
  adb("logcat", "-c");
  try {
    shell("am", "start", "-W", "-n", ACTIVITY);
    await find("Add books");
    takePicture("library");
  } catch (error) {
    takePicture("failed");
    throw error;
  } finally {
    writeFileSync(join(output, "log.txt"), adb("logcat", "-d"));
  }
}

await main();
