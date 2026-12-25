import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    include: [
      "scripts/**/*.test.ts",
      "apps/client/src/**/*.test.ts",
      "extensions/chromium/src/**/*.test.ts",
    ],
  },
});
