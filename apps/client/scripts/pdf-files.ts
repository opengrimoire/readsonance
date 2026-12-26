/**
 * Puts the worker for PDF files, and the maps, fonts and decoders of PDF.js, next to the page of the
 * converters. That page has no network, so each file is a small script that gives its content.
 */
import { readFileSync, readdirSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";

import type { Plugin } from "vite";
import { build } from "vite";

const PACKAGE = path.dirname(createRequire(import.meta.url).resolve("pdfjs-dist/package.json"));
const FOLDER = "pdf";
const WORKER = "worker.js";

/** What the app takes from each folder of the package, and the names of its licenses. */
const FOLDERS: readonly { readonly name: string; readonly files: RegExp }[] = [
  { name: "cmaps", files: /\.bcmap$/ },
  { name: "standard_fonts", files: /\.(?:pfb|ttf)$/ },
  { name: "wasm", files: /^(?:jbig2|openjpeg)\.wasm$/ },
];
/** The licenses of parts that the app does not have. */
const OTHER_LICENSES = /QCMS|QUICKJS/;

/** The place in PDF.js where it starts to decode a picture. */
const DECODING = `    const imageMask = dict.get("IM", "ImageMask") || false;
    let imgData, fn, args;
`;
/** While the converter only reads, the place of a picture is enough, and decoding is very slow. */
const PLACE_ONLY = `    if (globalThis.converterSkipsPictures && w * h > 1 && !this.parsingType3Font) {
      const place = [\`img_\${this.idFactory.createObjId()}\`, w, h];
      operatorList.addImageOps(OPS.paintImageXObject, place, optionalContent);
      return;
    }
`;

/** Changes PDF.js, so that the converter can read a page without its pictures. */
const skipPictures: Plugin = {
  name: "skip-pictures",
  transform: {
    filter: { id: /pdf\.worker\.mjs$/ },
    handler(code) {
      if (code.split(DECODING).length !== 2)
        throw new Error("PDF.js has changed: look again for the place where it decodes a picture");
      return { code: code.replace(DECODING, () => PLACE_ONLY + DECODING), map: null };
    },
  },
};

/** @returns The code of the worker in one script. */
async function buildWorker(target: string): Promise<string> {
  const result = await build({
    configFile: false,
    publicDir: false,
    logLevel: "warn",
    plugins: [skipPictures],
    build: {
      target,
      write: false,
      lib: {
        entry: "src/converter/pdf/worker.ts",
        formats: ["iife"],
        name: "worker",
        fileName: () => WORKER,
      },
      rolldownOptions: {
        output: { codeSplitting: false },
        // PDF.js looks here for its own address, which it does not use for these files.
        transform: { define: { "import.meta": "{}" } },
      },
    },
  });
  const outputs = Array.isArray(result) ? result : [result];
  const chunks = outputs.flatMap((one) => ("output" in one ? one.output : []));
  const [chunk] = chunks;
  if (chunks.length !== 1 || chunk?.type !== "chunk")
    throw new Error("The worker is not one script");
  return chunk.code;
}

/** @returns A script that gives a file to the page. */
function asScript(name: string, text: string): string {
  return `converterFile(${JSON.stringify(name)}, ${JSON.stringify(text)});\n`;
}

/**
 * Makes the plugin.
 *
 * @param target - The version of the language that the web views know.
 * @returns A plugin for the build of the page of the converters.
 */
export function pdfFiles(target: string): Plugin {
  return {
    name: "pdf-files",
    apply: "build",
    async generateBundle() {
      const add = (name: string, source: string | Uint8Array): void => {
        this.emitFile({ type: "asset", fileName: `${FOLDER}/${name}`, source });
      };
      add(`${WORKER}.js`, asScript(WORKER, await buildWorker(target)));
      add("LICENSE_PDFJS.txt", readFileSync(path.join(PACKAGE, "LICENSE")));
      for (const { name: folder, files } of FOLDERS) {
        for (const name of readdirSync(path.join(PACKAGE, folder))) {
          const content = readFileSync(path.join(PACKAGE, folder, name));
          if (files.test(name)) add(`${name}.js`, asScript(name, content.toString("base64")));
          else if (name.startsWith("LICENSE") && !OTHER_LICENSES.test(name))
            add(`${name === "LICENSE" ? `LICENSE_${folder.toUpperCase()}` : name}.txt`, content);
        }
      }
    },
  };
}
