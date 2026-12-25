import { defineConfig } from "@playwright/test";

const ADDRESS = "http://127.0.0.1:5184";

/** Tests of the interface in Chromium, with the fixtures and the content policy of the app. */
export default defineConfig({
  testDir: "tests",
  outputDir: "test-results",
  // One browser at a time, so that a small computer keeps its memory.
  workers: 1,
  reporter: "line",
  timeout: 120_000,
  use: { baseURL: ADDRESS, viewport: { width: 1180, height: 820 }, locale: "en-US" },
  webServer: {
    command: "pnpm exec vite build --mode fixtures && pnpm exec vite preview --mode fixtures",
    url: ADDRESS,
    reuseExistingServer: false,
    timeout: 120_000,
  },
});
