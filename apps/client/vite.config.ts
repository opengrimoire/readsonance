import { readFileSync } from "node:fs";

import { svelte } from "@sveltejs/vite-plugin-svelte";
import type { Plugin } from "vite";
import { defineConfig } from "vite";

/** The address that `tauri dev` gives when the app runs on a phone. */
const deviceHost = process.env["TAURI_DEV_HOST"];

interface TauriConfig {
  readonly app: { readonly security: { readonly csp: Readonly<Record<string, string>> } };
}

/**
 * The content policy of the app, for a normal browser. The only differences are that the fixtures and
 * the page of the converters come from the same server instead of from Rust.
 */
function contentPolicy(): string {
  const file = new URL("src-tauri/tauri.conf.json", import.meta.url);
  const { csp } = (JSON.parse(readFileSync(file, "utf8")) as TauriConfig).app.security;
  return Object.entries({ ...csp, "connect-src": "'self'", "frame-src": "blob: 'self'" })
    .map(([name, value]) => `${name} ${value}`)
    .join("; ");
}

/** Sends the content policy with each file. The page of the converters has its own one inside. */
const sendPolicy: Plugin = {
  name: "content-policy",
  configurePreviewServer({ middlewares }) {
    const policy = contentPolicy();
    middlewares.use(({ url }, answer, next) => {
      if (!url?.startsWith("/converter/")) answer.setHeader("Content-Security-Policy", policy);
      next();
    });
  },
};

export default defineConfig(({ mode }) => {
  const isFixtures = mode === "fixtures";
  return {
    plugins: isFixtures ? [svelte(), sendPolicy] : [svelte()],
    clearScreen: false,
    build: {
      target: "es2023",
      assetsInlineLimit: 0,
      outDir: isFixtures ? "dist-fixtures" : "dist",
      rolldownOptions: {
        input: isFixtures ? ["index.html", "tests/harness.html"] : ["index.html"],
      },
    },
    server: {
      port: 5183,
      strictPort: true,
      host: deviceHost ?? "127.0.0.1",
      watch: { ignored: ["**/src-tauri/**"] },
    },
    preview: {
      port: 5184,
      strictPort: true,
      host: "127.0.0.1",
    },
  };
});
