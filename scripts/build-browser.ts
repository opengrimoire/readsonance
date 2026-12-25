/**
 * Builds the two parts that connect the app with a browser: the native host and the extension.
 *
 * Usage: `pnpm run build:browser`. The files go to `apps/client/src-tauri/browser`, which Git
 * ignores. The app of a debug build reads them from there, and the installer includes them.
 */

import { execFileSync } from "node:child_process";
import { copyFileSync, cpSync, mkdirSync, rmSync } from "node:fs";
import { join, resolve } from "node:path";

const PACKAGE = "readsonance-browser";
const HOST =
  process.platform === "win32" ? "readsonance-browser-host.exe" : "readsonance-browser-host";

const root = resolve(import.meta.dirname, "..");
const target = process.env["CARGO_TARGET_DIR"] ?? join(root, "target");
const output = join(root, "apps/client/src-tauri/browser");

const cargo = ["build", "--release", "--locked", "--package", PACKAGE, "--bins"];
execFileSync("cargo", cargo, { cwd: root, stdio: "inherit" });
execFileSync(process.execPath, [join(root, "extensions/chromium/scripts/build.ts")], {
  cwd: join(root, "extensions/chromium"),
  stdio: "inherit",
});

rmSync(output, { recursive: true, force: true });
mkdirSync(output, { recursive: true });
copyFileSync(join(target, "release", HOST), join(output, HOST));
cpSync(join(root, "extensions/chromium/dist"), join(output, "extension"), { recursive: true });
console.log(`The native host and the extension are in ${output}`);
