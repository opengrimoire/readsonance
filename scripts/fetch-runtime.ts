/**
 * Gets the official ONNX Runtime library, which runs the models.
 *
 * Usage: `pnpm run fetch:runtime` for this computer, or `pnpm run fetch:runtime android`. Git
 * ignores the files. On a computer they go to `apps/client/src-tauri/runtime`, where the app of a
 * debug build and the installer find them. For Android they go into its project, and `jar` from the
 * Java development kit must be there.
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
import { basename, join, resolve } from "node:path";
import { setTimeout } from "node:timers/promises";

const VERSION = "1.32.0";
const RELEASES = `https://github.com/microsoft/onnxruntime/releases/download/v${VERSION}`;
const SOURCE = `https://raw.githubusercontent.com/microsoft/onnxruntime/v${VERSION}`;
const MAVEN = "https://repo1.maven.org/maven2/com/microsoft/onnxruntime/onnxruntime-android";
/** How long to wait after each failure of a server, in milliseconds. */
const PAUSES = [2_000, 10_000, 30_000];

const app = resolve(import.meta.dirname, "../apps/client/src-tauri");
const androidFiles = join(app, "gen/android/app/src/main");

interface Download {
  readonly address: string;
  readonly sha256: string;
}

interface Runtime extends Download {
  /** The program that opens the archive, with its arguments before the name of the file. */
  readonly open: readonly [string, ...string[]];
  /** The library inside the archive. */
  readonly library: string;
  /** The folder where the library goes. */
  readonly output: string;
  /** The license of the library and of the code inside it, as files of the archive or alone. */
  readonly notices: readonly (string | Download)[];
  /** The folder where the licenses go. */
  readonly noticesOutput: string;
}

/** The runtime of a computer. The archive has one folder, with the name of the archive. */
function forComputer(name: string, extension: string, library: string, sha256: string): Runtime {
  const output = join(app, "runtime");
  return {
    address: `${RELEASES}/${name}${extension}`,
    sha256,
    // Windows includes a tar that also reads zip files.
    open: ["tar", "-xf"],
    library: `${name}/lib/${library}`,
    output,
    notices: [`${name}/LICENSE`, `${name}/ThirdPartyNotices.txt`],
    noticesOutput: output,
  };
}

/** The runtimes by platform and processor, as Node.js names them. */
const RUNTIMES: Readonly<Record<string, Runtime>> = {
  "linux-x64": forComputer(
    `onnxruntime-linux-x64-${VERSION}`,
    ".tgz",
    "libonnxruntime.so",
    "bb169b7e374731730d2ae406fb39de7be4b315f413a9132efe896261c31bb503",
  ),
  "linux-arm64": forComputer(
    `onnxruntime-linux-aarch64-${VERSION}`,
    ".tgz",
    "libonnxruntime.so",
    "81a46251dd90da4122f4b9ceb4433f836fbc79ee1eddffca7c09033af81a1939",
  ),
  "win32-x64": forComputer(
    `onnxruntime-win-x64-${VERSION}`,
    ".zip",
    "onnxruntime.dll",
    "aaa1d04fcf86bd31e84b90bc0cbde80e632bd0720dcc5d8ba05c4fe45c09d127",
  ),
  android: {
    address: `${MAVEN}/${VERSION}/onnxruntime-android-${VERSION}.aar`,
    sha256: "8e8dbb412ed4939675a157702f0c1e3621b436a645af7f7244536ac20bfad628",
    open: ["jar", "-xf"],
    library: "jni/arm64-v8a/libonnxruntime.so",
    output: join(androidFiles, "jniLibs/arm64-v8a"),
    // This archive has no licenses.
    notices: [
      {
        address: `${SOURCE}/LICENSE`,
        sha256: "2f07c72751aed99790b8a4869cf2311df85a860b22ded05fa22803587a48922c",
      },
      {
        address: `${SOURCE}/ThirdPartyNotices.txt`,
        sha256: "d8696258afcf9df7827a5e01d6b6d55ee9b461b4e82020f5f48242deb9cc2270",
      },
    ],
    noticesOutput: join(androidFiles, "assets/licenses/onnxruntime"),
  },
};

/** Asks a server for a file. A server can fail for a moment, so it asks again after a pause. */
async function ask(address: string): Promise<Response> {
  for (const pause of PAUSES) {
    const answer = await fetch(address).catch((error: unknown) => {
      console.warn(`${address} did not answer: ${String(error)}`);
      return null;
    });
    if (answer && answer.status < 500) return answer;
    if (answer) console.warn(`${address} answered with ${String(answer.status)}`);
    await setTimeout(pause);
  }
  return fetch(address);
}

/** Downloads a file and checks its hash. */
async function download({ address, sha256 }: Download): Promise<Buffer> {
  const answer = await ask(address);
  if (!answer.ok) throw new Error(`${address} answered with ${String(answer.status)}`);
  const content = Buffer.from(await answer.arrayBuffer());
  const digest = createHash("sha256").update(content).digest("hex");
  if (digest !== sha256) throw new Error(`${address} has the unexpected hash ${digest}`);
  return content;
}

async function main(): Promise<void> {
  const platform = process.argv[2] ?? `${process.platform}-${process.arch}`;
  const runtime = RUNTIMES[platform];
  if (!runtime) throw new Error(`There is no known runtime for ${platform}`);
  const { output, noticesOutput, library, notices } = runtime;
  // Holds the hash of the archive that the files come from.
  const stamp = join(noticesOutput, "archive.sha256");
  const isThere = [stamp, join(output, basename(library))].every((file) => existsSync(file));
  if (isThere && readFileSync(stamp, "utf8") === runtime.sha256) return;

  const archive = await download(runtime);
  const folder = mkdtempSync(join(tmpdir(), "readsonance-runtime-"));
  try {
    const file = basename(runtime.address);
    writeFileSync(join(folder, file), archive);
    const [program, ...options] = runtime.open;
    execFileSync(program, [...options, file], { cwd: folder });
    mkdirSync(output, { recursive: true });
    mkdirSync(noticesOutput, { recursive: true });
    copyFileSync(join(folder, library), join(output, basename(library)));
    for (const notice of notices) {
      if (typeof notice === "string") {
        copyFileSync(join(folder, notice), join(noticesOutput, basename(notice)));
      } else {
        writeFileSync(join(noticesOutput, basename(notice.address)), await download(notice));
      }
    }
    writeFileSync(stamp, runtime.sha256);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

await main();
