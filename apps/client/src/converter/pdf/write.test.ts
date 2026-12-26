import { describe, expect, it } from "vitest";
import type { Flow, Inline, Words } from "./blocks.ts";
import { planBook } from "./plan.ts";
import type { Painter } from "./write.ts";
import { writePages } from "./write.ts";

function words(text: string, look: Partial<Words> = {}): Inline {
  return { kind: "words", text, isBold: false, isItalic: false, shift: null, ...look };
}

const FLOW: Flow = {
  size: 10,
  blocks: [
    {
      kind: "heading",
      level: 1,
      content: [{ kind: "page", page: 0 }, words("Salt & <sea>", { isBold: true })],
    },
    {
      kind: "paragraph",
      level: 0,
      content: [
        words("Cold", { isItalic: true }),
        words(" water\u0000"),
        { kind: "note", note: 0, text: "1" },
        words("nd", { shift: "up" }),
        { kind: "page", page: 1 },
      ],
    },
    { kind: "picture", page: 1, box: { left: 100, top: 0, right: 250, bottom: 50 } },
    { kind: "picture", page: 2, box: { left: 0, top: 0, right: 10, bottom: 10 } },
    { kind: "paragraph", level: 0, content: [words("שלום")] },
    { kind: "whole-page", page: 3 },
  ],
  notes: [{ label: "1", content: [words("From the north.")] }],
};

async function write(flow: Flow): Promise<{ parts: Map<string, string>; result: unknown }> {
  const parts = new Map<string, string>();
  // The third page is broken.
  const painter: Painter = {
    paint: (page) =>
      Promise.resolve(page === 2 ? null : { kind: "png", content: new ArrayBuffer(page) }),
  };
  const output = {
    add: (name: string, content: string | ArrayBuffer) => {
      parts.set(
        name,
        typeof content === "string" ? content : `${String(content.byteLength)} bytes`,
      );
      return Promise.resolve();
    },
    progress: () => undefined,
  };
  const details = { title: "Salt & sea", language: "en" };
  const result = await writePages(
    { flow, plan: planBook(flow, []), details },
    painter,
    output,
    () => undefined,
  );
  return { parts, result };
}

describe("writePages", () => {
  it("writes the text as valid pages, with the start of each original page", async () => {
    const { parts } = await write(FLOW);
    const first = parts.get("page-0001.xhtml") ?? "";
    expect(first).toContain('lang="en" xml:lang="en"');
    expect(first).toContain("<title>Salt &amp; sea</title>");
    expect(first).toContain('<h1 id="t-1"><span id="p-1"></span>Salt &amp; &lt;sea&gt;</h1>');
    expect(first).toContain('<p><i>Cold</i> water<sup><a id="m-1"');
    expect(first).toContain('<sup>nd</sup><span id="p-2"></span></p>');
    expect(first).toContain('<p dir="auto">שלום</p>');
  });

  it("links a note and its mark in both directions", async () => {
    const { parts } = await write(FLOW);
    expect(parts.get("page-0001.xhtml")).toContain(
      'epub:type="noteref" href="notes.xhtml#n-1">1</a>',
    );
    expect(parts.get("notes.xhtml")).toContain(
      '<aside epub:type="footnote" id="n-1"><p class="note"><a href="page-0001.xhtml#m-1">1</a> From the north.</p></aside>',
    );
  });

  it("puts the pictures in their place and counts what is missing", async () => {
    const { parts, result } = await write(FLOW);
    expect(parts.get("page-0001.xhtml")).toContain(
      '<figure><img src="picture-1.png" alt="" style="width:15.0em"/></figure>\n<div><span id="p-3"></span></div>',
    );
    expect(parts.get("page-0002.xhtml")).toContain(
      '<figure><span id="p-4"></span><img src="picture-2.png" alt="" style="width:100%"/></figure>',
    );
    expect(parts.get("picture-2.png")).toBe("3 bytes");
    expect(result).toEqual({
      pages: [
        { name: "page-0001.xhtml", aside: false },
        { name: "page-0002.xhtml", aside: false },
        { name: "notes.xhtml", aside: true },
      ],
      warnings: [
        { kind: "picture-pages", count: 1 },
        { kind: "lost-pictures", count: 1 },
      ],
    });
  });
});
