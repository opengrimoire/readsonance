import { expect, test } from "vitest";

import { safeType } from "./clean.ts";

test("only a cleaned page can be a page", () => {
  for (const type of ["application/xml", "text/xml", "application/mathml+xml", "", "text/HTM"]) {
    expect(safeType(type), type).toBe("text/plain");
  }
  for (const type of ["text/html", "application/xhtml+xml", "image/svg+xml", "image/png"]) {
    expect(safeType(type), type).toBe(type);
  }
  for (const type of ["text/css", "font/otf", "application/font-woff", "application/x-font-ttf"]) {
    expect(safeType(type), type).toBe(type);
  }
});
