import { execFileSync } from "node:child_process";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

/** The folder of the repository. */
export const REPOSITORY = fileURLToPath(new URL("../../..", import.meta.url));

/** The folder where Cargo puts its programs. */
export const PROGRAMS = join(
  process.env["CARGO_TARGET_DIR"] ?? join(REPOSITORY, "target"),
  "debug",
);

/** Builds the extension, the native host and the false apps. */
export default function build(): void {
  const run = (program: string, ...options: string[]): void => {
    execFileSync(program, options, { cwd: REPOSITORY, stdio: "inherit" });
  };
  run("pnpm", "--filter", "@readsonance/extension", "run", "build");
  run("cargo", "build", "--locked", "-p", "readsonance-browser", "--bins", "--example", "app");
  run("cargo", "build", "--locked", "-p", "readsonance-playback", "--example", "reading");
}
