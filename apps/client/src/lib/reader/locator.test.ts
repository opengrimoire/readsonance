import { describe, expect, it } from "vitest";

import { contextAt, findContext, isCounted } from "./locator.ts";

function codes(text: string): Uint32Array {
  return Uint32Array.from(Array.from(text, (character) => character.codePointAt(0) ?? 0));
}

describe("isCounted", () => {
  it("skips spaces and invisible characters", () => {
    for (const character of " \t\n\r\u00a0\u00ad\u1680\u2003\u200b\u200d\u2028\u202f\u2060\u3000\ufeff") {
      expect(isCounted(character.codePointAt(0) ?? 0), character).toBe(false);
    }
  });

  it("counts letters, marks and characters of other planes", () => {
    for (const character of "aé¿—“漢🐉\u0301") {
      expect(isCounted(character.codePointAt(0) ?? 0), character).toBe(true);
    }
  });
});

describe("findContext", () => {
  const text = codes(
    "Repeated.".repeat(8) + "The only place with this text, which is long enough.",
  );

  it("stays where it was when the text did not change", () => {
    expect(findContext(text, contextAt(text, 9), 9)).toBe(9);
  });

  it("finds the nearest copy of a text", () => {
    expect(findContext(text, contextAt(text, 0), 19)).toBe(18);
  });

  it("finds a text that moved", () => {
    const longer = codes(
      "New words." + "Repeated.".repeat(8) + "The only place with this text, yes.",
    );
    const context = contextAt(codes("The only place with this text, yes."), 0);
    expect(findContext(longer, context, 0)).toBe(82);
  });

  it("finds nothing when the text is gone", () => {
    expect(findContext(text, 1234, 5)).toBeNull();
  });
});
