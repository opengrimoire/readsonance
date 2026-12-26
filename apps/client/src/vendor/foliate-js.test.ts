import { createHash } from "node:crypto";
import { globSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { expect, it } from "vitest";

const FOLDER = new URL("foliate-js/", import.meta.url);

/** SHA-256 of each file at the commit that `README.md` names. */
const HASHES = {
  LICENSE: "b621ffc351fe263bc9b09dd0bc1c9332fda9c462a3904c1e4f0b4d3236b9c28c",
  "epub.js": "dfe347495039e9b5991478986ec6b7713cf9efbcd8f475a77ef7b967c5176298",
  "epubcfi.js": "e1a688ad5c84bf31f33cef467f92c7a6d060a0f17ec37c1d3c048e9c7b1cf645",
  "fb2.js": "09a7890bf191f1b6c6dd435fae2868b86c75e73e00731b0051c02f2a998a180a",
  "fixed-layout.js": "7aee1d15d8e0479b8a6c59a20304b250dafc4c7dc158147a2b2c6bed9e180b4c",
  "mobi.js": "016526df13a9f11ee6671a8c74346e1cf41fe6bdfe50165fdcbf744f015694f3",
  "paginator.js": "51cec81572d5d182e231fe68ce9c3b5489a0976b36172060516336ba893565ea",
  "vendor/fflate.js": "e63bcc21f83a43e5f71d5cbefd351ff4d4dbd57bef8b29ad65c8bd65752f6e6b",
};

it("keeps the vendored files as they are at the pinned commit", () => {
  const hashes = Object.fromEntries(
    globSync("**/*.*", { cwd: fileURLToPath(FOLDER) })
      .concat("LICENSE")
      .map((name) => name.replaceAll("\\", "/"))
      .sort()
      .map((name) => {
        const text = readFileSync(new URL(name, FOLDER), "utf8").replaceAll("\r\n", "\n");
        return [name, createHash("sha256").update(text).digest("hex")];
      }),
  );
  expect(hashes).toEqual(HASHES);
});
