import tests from "./playwright.config.ts";

/** Pictures of each screen with the fixtures. They go to `dist-shots`. */
export default {
  ...tests,
  testDir: "shots",
  outputDir: "dist-shots",
  timeout: 60_000,
};
