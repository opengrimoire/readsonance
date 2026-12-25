import { expect, it } from "vitest";

import { SectionMap } from "./section-map.ts";

it("joins sections by path and order when one side leaves some out", () => {
  const map = new SectionMap(
    ["a", "outside", "b", "a"],
    [{ id: "a" }, { id: "extra" }, { id: "b" }, { id: "a" }],
  );
  expect([0, 1, 2, 3].map((section) => map.toLayout(section))).toEqual([0, undefined, 2, 3]);
  expect([0, 1, 2, 3].map((index) => map.toLocator(index))).toEqual([0, undefined, 2, 3]);
});
