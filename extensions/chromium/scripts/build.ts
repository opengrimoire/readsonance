import { rm } from "node:fs/promises";
import { fileURLToPath } from "node:url";

import { build } from "vite";

const root = fileURLToPath(new URL("..", import.meta.url));

/** The browser loads each one as a classic script, so each one is a whole file. */
const ENTRIES = ["worker", "content"];

await rm(`${root}/dist`, { recursive: true, force: true });
for (const name of ENTRIES) {
  await build({
    root,
    configFile: false,
    logLevel: "warn",
    build: {
      target: "chrome116",
      // A person can read what the extension does.
      minify: false,
      emptyOutDir: false,
      lib: {
        entry: `src/${name}.ts`,
        formats: ["iife"],
        name: "readsonance",
        fileName: () => `${name}.js`,
      },
    },
  });
}
