import { defineConfig } from "@playwright/test";

/** Tests of the extension in a real Chromium, with the real native host and a false YouTube. */
export default defineConfig({
  testDir: "tests",
  outputDir: "test-results",
  globalSetup: "./tests/build.ts",
  // One browser at a time, so that a small computer keeps its memory.
  workers: 1,
  reporter: "line",
  timeout: 90_000,
  expect: { timeout: 20_000 },
});
