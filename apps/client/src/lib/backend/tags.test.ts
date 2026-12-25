import { describe, expect, it } from "vitest";

import { levelOf, stepOf, STEPS } from "./tags.ts";

describe("the steps of a level", () => {
  it("go to a level and back", () => {
    for (const name of ["mood", "energy", "tension"] as const) {
      for (const step of STEPS) expect(stepOf(name, levelOf(name, step))).toBe(step);
    }
  });

  it("include both ends", () => {
    expect([stepOf("mood", -1), stepOf("mood", 0), stepOf("mood", 1)]).toEqual([...STEPS]);
    expect([stepOf("energy", 0), stepOf("energy", 1)]).toEqual(["low", "high"]);
  });

  it("do not guess an unknown level", () => {
    expect(stepOf("tension", null)).toBeNull();
  });
});
