import { describe, expect, it } from "vitest";

import { lastPage, pageId, pageOf } from "./marks.ts";

describe("the marks of the pages", () => {
  it("reads the page that a mark was made for", () => {
    expect(pageOf(pageId(0))).toBe(0);
    expect(pageOf(pageId(4_999))).toBe(4_999);
  });

  it("knows other IDs", () => {
    for (const id of ["p-", "p-0", "p-x", "t-1", "p-1a"]) expect(pageOf(id)).toBeNull();
  });

  it("finds the last page of a document", () => {
    const text = `<p><span id="${pageId(6)}"></span>a<span id="${pageId(7)}"></span>b</p>`;
    expect(lastPage(text)).toBe(7);
    expect(lastPage("<p>text</p>")).toBeNull();
  });
});
