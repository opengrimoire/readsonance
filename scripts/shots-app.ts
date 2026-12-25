/**
 * Saves pictures of the real app on a virtual display.
 *
 * Usage: `pnpm run shots:app [BOOK.epub]`. It needs `Xvfb` and `ffmpeg`, and a build of the app:
 * `pnpm --filter @readsonance/client tauri build --debug --no-bundle`. The app gets an empty data
 * folder, so it never touches the library of the person.
 */

import type { ChildProcess } from "node:child_process";
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as wait } from "node:timers/promises";

const SIZE = "1180x820";
/** Seconds after the start of the app for each picture. The first one shows how fast it opens. */
const MOMENTS = [1, 2, 5];
const DISPLAY_TIMEOUT_MS = 10_000;

const root = resolve(import.meta.dirname, "..");
const target = process.env["CARGO_TARGET_DIR"] ?? join(root, "target");
const app = join(target, "debug", "readsonance");
const output = join(root, "apps/client/dist-shots");

/** Starts a virtual display with a free number, which `Xvfb` writes to its third stream. */
async function startDisplay(): Promise<{ server: ChildProcess; name: string }> {
  const server = spawn("Xvfb", ["-displayfd", "3", "-screen", "0", `${SIZE}x24`], {
    stdio: ["ignore", "ignore", "ignore", "pipe"],
  });
  const number = await new Promise<string>((found, failed) => {
    const timer = setTimeout(() => {
      failed(new Error("Xvfb did not start"));
    }, DISPLAY_TIMEOUT_MS);
    server.once("error", failed);
    server.stdio[3]?.once("data", (data: Buffer) => {
      clearTimeout(timer);
      found(data.toString().trim());
    });
  });
  return { server, name: `:${number}` };
}

function takePicture(display: string, file: string): void {
  const input = ["-f", "x11grab", "-draw_mouse", "0", "-video_size", SIZE, "-i", display];
  execFileSync("ffmpeg", ["-v", "error", "-y", ...input, "-frames:v", "1", file]);
}

async function main(): Promise<void> {
  if (!existsSync(app)) throw new Error(`Build the app first. There is no ${app}`);
  const book = process.argv[2];
  mkdirSync(output, { recursive: true });
  const data = mkdtempSync(join(tmpdir(), "readsonance-shots-"));
  const { server, name } = await startDisplay();
  const running = spawn(app, book ? [resolve(book)] : [], {
    env: {
      ...process.env,
      DISPLAY: name,
      WAYLAND_DISPLAY: "",
      GDK_BACKEND: "x11",
      // GTK waits for services of the desktop, which a computer without a display does not have.
      DBUS_SESSION_BUS_ADDRESS: "disabled:",
      XDG_DATA_HOME: data,
    },
    stdio: "inherit",
  });
  try {
    let passed = 0;
    for (const moment of MOMENTS) {
      await wait((moment - passed) * 1000);
      passed = moment;
      if (running.exitCode !== null) throw new Error("The app stopped");
      const file = join(output, `app-${String(moment)}s.png`);
      takePicture(name, file);
      console.log(file);
    }
  } finally {
    running.kill();
    server.kill();
    rmSync(data, { recursive: true, force: true });
  }
}

await main();
