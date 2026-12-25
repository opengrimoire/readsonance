import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";

import { expect, it } from "vitest";

const FOLDER = new URL("foliate-js/", import.meta.url);

/** SHA-256 of each file at the commit that `README.md` names. */
const HASHES = {
  LICENSE: "b621ffc351fe263bc9b09dd0bc1c9332fda9c462a3904c1e4f0b4d3236b9c28c",
  "epub.js": "dfe347495039e9b5991478986ec6b7713cf9efbcd8f475a77ef7b967c5176298",
  "epubcfi.js": "e1a688ad5c84bf31f33cef467f92c7a6d060a0f17ec37c1d3c048e9c7b1cf645",
  "fixed-layout.js": "7aee1d15d8e0479b8a6c59a20304b250dafc4c7dc158147a2b2c6bed9e180b4c",
  "paginator.js": "51cec81572d5d182e231fe68ce9c3b5489a0976b36172060516336ba893565ea",
};

it("keeps the vendored files as they are at the pinned commit", () => {
  const hashes = Object.fromEntries(
    readdirSync(FOLDER)
      .sort()
      .map((name) => {
        const text = readFileSync(new URL(name, FOLDER), "utf8").replaceAll("\r\n", "\n");
        return [name, createHash("sha256").update(text).digest("hex")];
      }),
  );
  expect(hashes).toEqual(HASHES);
});
