/**
 * Gets the official ONNX Runtime library for this computer, which runs the models.
 *
 * Usage: `pnpm run fetch:runtime`. The files go to `apps/client/src-tauri/runtime`, which Git
 * ignores. The app of a debug build reads them from there, and the installer includes them.
 */

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const VERSION = "1.32.0";
const RELEASES = "https://github.com/microsoft/onnxruntime/releases/download";

interface Release {
  /** Name of the archive without its extension. It is also its only folder. */
  readonly name: string;
  readonly extension: ".tgz" | ".zip";
  /** SHA-256 of the archive. */
  readonly sha256: string;
  readonly library: string;
}

/** The archives by platform and processor, as Node.js names them. */
const ARCHIVES: Readonly<Record<string, Release>> = {
  "linux-x64": {
    name: `onnxruntime-linux-x64-${VERSION}`,
    extension: ".tgz",
    sha256: "bb169b7e374731730d2ae406fb39de7be4b315f413a9132efe896261c31bb503",
    library: "libonnxruntime.so",
  },
  "linux-arm64": {
    name: `onnxruntime-linux-aarch64-${VERSION}`,
    extension: ".tgz",
    sha256: "81a46251dd90da4122f4b9ceb4433f836fbc79ee1eddffca7c09033af81a1939",
    library: "libonnxruntime.so",
  },
  "win32-x64": {
    name: `onnxruntime-win-x64-${VERSION}`,
    extension: ".zip",
    sha256: "aaa1d04fcf86bd31e84b90bc0cbde80e632bd0720dcc5d8ba05c4fe45c09d127",
    library: "onnxruntime.dll",
  },
};
/** The license of the library and of the code inside it. */
const NOTICES = ["LICENSE", "ThirdPartyNotices.txt"];

const output = resolve(import.meta.dirname, "../apps/client/src-tauri/runtime");
/** Holds the hash of the archive that the files come from. */
const stamp = join(output, "archive.sha256");

async function download(address: string): Promise<Buffer> {
  const answer = await fetch(address);
  if (!answer.ok) throw new Error(`${address} answered with ${String(answer.status)}`);
  return Buffer.from(await answer.arrayBuffer());
}

async function main(): Promise<void> {
  const platform = `${process.platform}-${process.arch}`;
  const release = ARCHIVES[platform];
  if (!release) throw new Error(`There is no known runtime for ${platform}`);
  if (existsSync(stamp) && readFileSync(stamp, "utf8") === release.sha256) return;

  const { name, extension, library } = release;
  const archive = await download(`${RELEASES}/v${VERSION}/${name}${extension}`);
  const digest = createHash("sha256").update(archive).digest("hex");
  if (digest !== release.sha256) throw new Error(`${name} has the unexpected hash ${digest}`);

  const folder = mkdtempSync(join(tmpdir(), "readsonance-runtime-"));
  try {
    const file = `archive${extension}`;
    writeFileSync(join(folder, file), archive);
    // Windows includes a tar that also reads zip files.
    execFileSync("tar", ["-xf", file], { cwd: folder });
    mkdirSync(output, { recursive: true });
    copyFileSync(join(folder, name, "lib", library), join(output, library));
    for (const notice of NOTICES) copyFileSync(join(folder, name, notice), join(output, notice));
    writeFileSync(stamp, release.sha256);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

await main();
