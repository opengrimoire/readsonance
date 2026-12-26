import { defineConfig } from "vite";

import { pdfFiles } from "./scripts/pdf-files.ts";

/** The version of the language of the oldest web view. */
const TARGET = "es2023";

/**
 * The page that converts files of other formats. It is a build of its own, because its frame has no
 * origin and can load only a classic script. Its place is inside the files of the interface.
 */
export default defineConfig(({ mode }) => ({
  publicDir: "converter",
  clearScreen: false,
  plugins: [pdfFiles(TARGET)],
  build: {
    target: TARGET,
    emptyOutDir: true,
    outDir: `${mode === "fixtures" ? "dist-fixtures" : "dist"}/converter`,
    lib: {
      entry: "src/converter/main.ts",
      formats: ["iife"],
      name: "converter",
      fileName: () => "converter.js",
    },
  },
}));
