import { describe, expect, it } from "vitest";

import { DEFAULT_STYLE, limitNumber, lineWidth, readStyle } from "./style.ts";

describe("readStyle", () => {
  it("uses the default for anything that is missing or wrong", () => {
    expect(readStyle(null)).toEqual(DEFAULT_STYLE);
    expect(readStyle({ theme: "pink", size: "large", lineHeight: Number.NaN })).toEqual(
      DEFAULT_STYLE,
    );
  });

  it("keeps good values and limits the numbers", () => {
    expect(readStyle({ theme: "dark", size: 9999, justify: false })).toEqual({
      ...DEFAULT_STYLE,
      theme: "dark",
      size: 220,
      justify: false,
    });
  });
});

it("moves a number to the nearest step", () => {
  expect(limitNumber("size", 114)).toBe(110);
  expect(limitNumber("lineLength", 0)).toBe(40);
});

it("makes the line wider with a larger text, so that it keeps its characters", () => {
  const normal = lineWidth(DEFAULT_STYLE);
  expect(lineWidth({ ...DEFAULT_STYLE, size: DEFAULT_STYLE.size * 2 })).toBe(normal * 2);
});
