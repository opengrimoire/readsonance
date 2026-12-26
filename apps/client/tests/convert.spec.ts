import { readFileSync } from "node:fs";

import type { Page } from "@playwright/test";
import { expect, test } from "@playwright/test";

import type { Outline, SourceFormat, Warning } from "../src/converter/protocol.ts";
import { makeMobi } from "./mobi.ts";
import { makePdf, textBlock } from "./pdf.ts";

interface Result {
  readonly outline: Outline | null;
  readonly warnings: readonly Warning[];
  readonly failure: { readonly reason: string; readonly detail: string } | null;
  /** The pages and styles as text, and the size of the other parts. */
  readonly parts: Readonly<Record<string, string | number>>;
}

/** Starts a conversion in the page. The answer comes when it ends. */
async function convert(
  page: Page,
  name: string,
  format: SourceFormat,
  content: string | Uint8Array,
): Promise<Result> {
  const text = Buffer.from(content).toString("base64");
  return page.evaluate(
    async ([name, format, text]) => {
      const bytes = Uint8Array.from(atob(text), (letter) => letter.charCodeAt(0));
      const { parts, ...result } = await window.fixtureBackend.convertFile(
        name,
        format,
        bytes.buffer,
      );
      const isText = (part: string): boolean => /\.(xhtml|css)$/.test(part);
      return {
        ...result,
        parts: Object.fromEntries(
          [...parts].map(([part, content]) => [
            part,
            isText(part) ? new TextDecoder().decode(content) : content.byteLength,
          ]),
        ),
      };
    },
    [name, format, text] as const,
  );
}

/** The one-pixel picture of the tests. */
const PICTURE = readFileSync(new URL("files/pixel.png", import.meta.url)).toString("base64");

const FB2 = `<?xml version="1.0" encoding="utf-8"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink">
<description><title-info>
  <author><first-name>Ana</first-name><last-name>Ruiz</last-name></author>
  <book-title>El
    faro</book-title>
  <coverpage><image l:href="#cover.png"/></coverpage>
  <lang>es</lang>
</title-info></description>
<body>
  <section id="Глава"><title><p>Uno</p></title>
    <p>La noche<a l:href="#n1" type="note">1</a> cayó, <emphasis>fría</emphasis>.</p>
    <image l:href="#cover.png"/><image l:href="#missing.png"/>
    <p><a l:href="https://example.org/">Fuera</a> <a l:href="javascript:alert(1)">Mal</a></p>
  </section>
  <section><title><p>Dos</p></title>
    <section><title><p>Dentro</p></title><p>Ver <a l:href="#Глава">el inicio</a>.</p></section>
  </section>
</body>
<body name="notes"><section id="n1"><title><p>1</p></title><p>Una nota.</p></section></body>
<binary id="cover.png" content-type="image/png">${PICTURE}</binary>
</FictionBook>`;

test.beforeEach(async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1, name: "Library" })).toBeVisible();
});

test("an FB2 file becomes pages with its text, notes, pictures and links", async ({ page }) => {
  const { outline, warnings, failure, parts } = await convert(page, "faro.fb2", "fb2", FB2);
  expect(failure).toBeNull();
  expect(outline).toMatchObject({
    title: "El faro",
    authors: ["Ana Ruiz"],
    language: "es",
    cover: "cover.png",
    pages: [
      { name: "page-0001.xhtml", aside: false },
      { name: "page-0002.xhtml", aside: false },
      { name: "page-0003.xhtml", aside: true },
    ],
  });
  expect(outline?.contents.map(({ title, depth }) => [title, depth])).toEqual([
    ["Uno", 0],
    ["Dos", 0],
    ["Dentro", 1],
    ["1", 0],
  ]);
  const first = String(parts["page-0001.xhtml"]);
  expect(first).toContain('<html xmlns="http://www.w3.org/1999/xhtml" lang="es">');
  expect(first).toContain("fría</em>.");
  expect(first).toContain('href="page-0003.xhtml#n1"');
  expect(first).toContain('href="https://example.org/"');
  expect(first).not.toContain("javascript");
  expect(first).toMatch(/<img src="file-1\.png"/);
  expect(String(parts["page-0002.xhtml"])).toContain(
    `href="page-0001.xhtml#${encodeURIComponent("Глава")}"`,
  );
  expect(parts["page-0003.xhtml"]).toContain('<body class="body notesBodyType">');
  expect(parts["cover.png"]).toBe(parts["file-1.png"]);
  expect(warnings).toEqual([{ kind: "lost-pictures", count: 1 }]);
});

test("an FB2 file with small mistakes and an old encoding still opens", async ({ page }) => {
  const text = `<?xml version="1.0" encoding="windows-1252"?><FictionBook><description><title-info>
    <book-title>Tom & Huck</book-title></title-info></description>
    <body><section><p>Caf\xe9&nbsp;&mdash; R&D\x02</p></section></body></FictionBook>`;
  const { outline, parts } = await convert(page, "tom.fb2", "fb2", Buffer.from(text, "latin1"));
  expect(outline?.title).toBe("Tom & Huck");
  expect(parts["page-0001.xhtml"]).toContain("Café\u00a0— R&amp;D</p>");
});

test("a file that is not a book fails, and says why", async ({ page }) => {
  for (const [format, content] of [
    ["fb2", "<FictionBook><body><section>"],
    ["fb2", "<FictionBook><body><section/></body></FictionBook>"],
    ["mobi", "This is nothing"],
  ] as const) {
    const { failure, outline } = await convert(page, "bad", format, content);
    expect(outline).toBeNull();
    expect(failure?.reason).toBe("damaged");
  }
});

test("a MOBI file becomes pages with its text, links and spaces", async ({ page }) => {
  const start = '<html><head><guide></guide></head><body><h1 height="2em">One</h1>';
  const link = '<p width="1em">See <a filepos=0000000000>two</a>.</p><script>alert(1)</script>';
  const second = "<mbp:pagebreak/><h2>Two — café</h2><p>End<br>of it.</p></body></html>";
  const at = Buffer.byteLength(start + link) + "<mbp:pagebreak/>".length;
  const html = start + link.replace(/0{10}/, String(at).padStart(10, "0")) + second;
  const { outline, failure, parts } = await convert(
    page,
    "two.mobi",
    "mobi",
    makeMobi("Two rooms", html),
  );
  expect(failure).toBeNull();
  expect(outline?.title).toBe("Two rooms");
  // It has no list of contents, so the titles of the text make one.
  expect(outline?.contents.map(({ title, depth }) => [title, depth])).toEqual([
    ["One", 0],
    ["Two — café", 1],
  ]);
  const first = String(parts["page-0001.xhtml"]);
  expect(first).toMatch(/<p style="text-indent:1em">See <a href="page-0002\.xhtml#[^"]+">two/);
  expect(first).toContain("margin-top:2em");
  expect(first).not.toContain("alert");
  expect(parts["page-0002.xhtml"]).toContain("<p>End<br />of it.</p>");
});

test("a compressed MOBI file opens, and one that never ends does not", async ({ page }) => {
  const html = "<html><body><h1>One</h1><p>The \x01 and the \x02.</p></body></html>";
  const packed = { 1: Buffer.from("light"), 2: Buffer.from("\x01house") };
  const good = await convert(page, "a.mobi", "mobi", makeMobi("Light", html, packed));
  expect(good.failure).toBeNull();
  expect(good.parts["page-0001.xhtml"]).toContain("<p>The light and the lighthouse.</p>");

  // Each phrase is the next one two times, so a few bytes would fill the memory.
  const doubling = Object.fromEntries(
    Array.from({ length: 40 }, (_, index) => [128 + index, Buffer.of(129 + index, 129 + index)]),
  );
  const bomb = makeMobi("Bomb", "<html><body>\x01</body></html>", {
    ...doubling,
    1: Buffer.of(128),
  });
  expect((await convert(page, "b.mobi", "mobi", bomb)).failure?.reason).toBe("too-large");
  const circle = makeMobi("Circle", "<html><body>\x01</body></html>", { 1: Buffer.of(1) });
  expect((await convert(page, "c.mobi", "mobi", circle)).failure?.reason).toBe("damaged");
});

test("nothing hidden in a text becomes part of the page", async ({ page }) => {
  const html = `<html><body><p>One<!-- -\x01-> <script>alert(1)</script><img src="https://example.org/a.png"> --> end</p>
    <p style="background:url(https://example.org/b.png)">Two</p>
    <svg><path d="M0 0"></path></svg><svg><text>A map</text></svg></body></html>`;
  const { parts, warnings } = await convert(page, "h.mobi", "mobi", makeMobi("Hidden", html));
  const text = String(parts["page-0001.xhtml"]);
  expect(text).toMatch(/<p[^>]*>One end<\/p>/);
  expect(text).toContain("A map");
  expect(text).not.toMatch(/script|example\.org|<!--/);
  expect(warnings).toEqual([{ kind: "lost-pictures", count: 1 }]);
});

test("an FB2 file keeps its poems, its notes and its text when a picture is damaged", async ({
  page,
}) => {
  const text = `<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink">
    <body><section><title><p>Uno</p></title><annotation><p>Una nota</p></annotation>
    <poem><title><p>El mar</p></title><stanza><v>Azul</v></stanza></poem>
    <image l:href="#bad"/><p>Fin</p></section></body>
    <binary id="bad" content-type="image/png">not Base64!</binary></FictionBook>`;
  // Some files are in UTF-16 and do not say it.
  for (const content of [text, Buffer.from(text, "utf16le")]) {
    const { failure, parts, warnings } = await convert(page, "mar.fb2", "fb2", content);
    expect(failure).toBeNull();
    const first = String(parts["page-0001.xhtml"]);
    for (const part of ["Una nota", "El mar", "Azul", "Fin"]) expect(first).toContain(part);
    expect(warnings).toEqual([{ kind: "lost-pictures", count: 1 }]);
  }
});

const FIRST_LINES = [
  "  The keeper of the lamp climbed the stairs before the night came over the bay and",
  "looked for the small boat that had left the harbor with the first light, but the",
  "water was empty.",
  "  Nobody had told him that the storm was near, and yet he knew it from the smell of",
];
const SECOND_LINES = [
  "the wind, which came from the north and carried the cold of the high mountains far",
  "below.",
];

test("a PDF file becomes text that flows, with its titles and pictures", async ({ page }) => {
  const file = makePdf({
    title: "The lamp",
    author: "Ana Ruiz; Luis Mora",
    pages: [
      [{ left: 50, bottom: 520, text: "The storm", size: 18 }, ...textBlock(480, FIRST_LINES)],
      textBlock(540, SECOND_LINES),
    ],
    picture: [150, 200, 100],
  });
  const { outline, warnings, failure, parts } = await convert(page, "lamp.pdf", "pdf", file);
  expect(failure).toBeNull();
  expect(warnings).toEqual([]);
  expect(outline).toMatchObject({
    title: "The lamp",
    authors: ["Ana Ruiz", "Luis Mora"],
    pages: [{ name: "page-0001.xhtml", aside: false }],
  });
  expect(outline?.contents.map(({ title, depth }) => [title, depth])).toEqual([["The storm", 0]]);
  const text = String(parts["page-0001.xhtml"]);
  expect(text).toMatch(/<h1 id="t-1"><span id="p-1"><\/span>The storm<\/h1>/);
  expect(text).toContain("light, but the water was empty.</p>");
  expect(text).toMatch(/from the smell of <span id="p-2"><\/span>the wind, which/);
  expect(text).toMatch(/<img src="picture-1\.(png|jpg)"/);
  expect(outline?.cover).toBeTruthy();
  expect(parts[outline?.cover ?? ""]).toBeGreaterThan(1000);
});

test("a PDF file that cannot be a book says why", async ({ page }) => {
  const pages = [textBlock(480, FIRST_LINES)];
  const files = [
    ["password", makePdf({ pages, isLocked: true })],
    ["no-text", makePdf({ pages: [[], []], picture: [0, 0, 400] })],
    ["damaged", "%PDF-1.7 and nothing more"],
  ] as const;
  for (const [reason, file] of files) {
    const { failure, outline } = await convert(page, "bad.pdf", "pdf", file);
    expect(outline).toBeNull();
    expect(failure?.reason).toBe(reason);
  }
  await expect(page.locator("iframe")).toHaveCount(0);
});

test("the person sees the conversion and can stop it", async ({ page }) => {
  const long = "<p>Una noche en el faro.</p>".repeat(2000);
  const sections = `<section><title><p>Parte</p></title>${long}</section>`.repeat(60);
  const book = `<FictionBook><body>${sections}</body></FictionBook>`;
  const result = convert(page, "largo.fb2", "fb2", book);
  await expect(page.getByText("Converting largo.fb2")).toBeVisible();
  await expect(page.locator("iframe")).toHaveCount(1);
  await page.getByRole("button", { name: "Stop the conversion" }).click();
  expect((await result).failure?.reason).toBe("stopped");
  await expect(page.getByText("Converting largo.fb2")).toHaveCount(0);
  await expect(page.locator("iframe")).toHaveCount(0);
});

test("the frame of the converters cannot reach the app or the network", async ({ page }) => {
  await page.evaluate(() => {
    const frame = document.createElement("iframe");
    frame.setAttribute("sandbox", "allow-scripts");
    frame.src = window.fixtureBackend.converterPage;
    document.body.append(frame);
  });
  const frame = page.frameLocator("iframe").locator("html");
  const answers = await frame.evaluate(async () => {
    const tryIt = async (what: () => unknown): Promise<string> => {
      try {
        await what();
        return "allowed";
      } catch {
        return "refused";
      }
    };
    return {
      origin: self.origin,
      parent: await tryIt(() => parent.document.title),
      storage: await tryIt(() => localStorage.length),
      own: await tryIt(() => fetch("/index.html")),
      outside: await tryIt(() => fetch("https://example.org/")),
    };
  });
  expect(answers).toEqual({
    origin: "null",
    parent: "refused",
    storage: "refused",
    own: "refused",
    outside: "refused",
  });
});
