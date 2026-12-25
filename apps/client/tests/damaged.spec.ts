import type { Page } from "@playwright/test";
import { expect, test } from "@playwright/test";

import type {} from "./harness.ts";

const SECTION = "OEBPS/text/2.xhtml";
const PACKAGE = "OEBPS/content.opf";
const STYLE = "OEBPS/book.css";

type Changes = Readonly<Record<string, string | null>>;

async function openChanged(page: Page, changes: Changes, style = {}): Promise<void> {
  await page.goto("/tests/harness.html");
  await page.waitForFunction(() => "harness" in window);
  await page.evaluate(([look, files]) => window.harness.open("alice", look, files), [
    style,
    changes,
  ] as const);
}

/** Reads on to the last section, and gives the sections on the way. */
async function readToTheEnd(page: Page): Promise<number[]> {
  return page.evaluate(async () => {
    const { view, moves } = window.harness;
    await view.goTo({ section: 0, offset: 0, context: 0 });
    for (let turn = 0; turn < 200; turn += 1) {
      const before = moves.length;
      await view.next();
      if (moves.length === before) break;
    }
    return [...new Set(moves.map((move) => move.start.section))];
  });
}

async function fixture(page: Page, path: string): Promise<string> {
  await page.goto("/tests/harness.html");
  await page.waitForFunction(() => "harness" in window);
  const text = await page.evaluate((file) => window.fixtureBackend.readText("alice", file), path);
  if (!text) throw new Error(`The fixture has no ${path}`);
  return text;
}

for (const [name, content] of [
  ["a damaged", null],
  ["an empty", ""],
] as const) {
  test(`the reading goes on after ${name} section`, async ({ page }) => {
    await openChanged(page, { [SECTION]: content });
    expect(await readToTheEnd(page)).toEqual([0, 1, 2]);
    expect(await page.evaluate(() => window.harness.damages.length)).toBeGreaterThan(0);
    expect(await page.evaluate(() => window.harness.failures)).toEqual([]);
  });
}

test("the text appears without a damaged style", async ({ page }) => {
  await openChanged(page, { [STYLE]: null });
  expect(await page.evaluate(() => window.harness.page.body.textContent.length)).toBeGreaterThan(
    100,
  );
  expect(await page.evaluate(() => window.harness.damages.length)).toBeGreaterThan(0);
});

test("the text appears without a damaged picture", async ({ page }) => {
  const text = await fixture(page, SECTION);
  const picture = `<p><img src="../cover.png" alt="A cover"/></p></body>`;
  await openChanged(page, {
    [SECTION]: text.replace("</body>", picture),
    "OEBPS/cover.png": null,
  });
  expect(await readToTheEnd(page)).toEqual([0, 1, 2]);
  expect(await page.evaluate(() => window.harness.damages.length)).toBeGreaterThan(0);
});

test("the reading goes on after a section that is not text", async ({ page }) => {
  const text = await fixture(page, PACKAGE);
  const item = /(<item [^>]*2\.xhtml"[^>]*media-type=")[^"]*/;
  expect(text).toMatch(item);
  await openChanged(page, { [PACKAGE]: text.replace(item, "$1application/octet-stream") });
  expect(await readToTheEnd(page)).toEqual([0, 1, 2]);
});

test("a hostile style does not stop the reader", async ({ page }) => {
  const spaces = " ".repeat(100_000);
  const text = await fixture(page, SECTION);
  const page2 = text
    .replace("</head>", `<style>p { background: url(a${spaces}b }</style></head>`)
    .replace("<p", `<p style="background: url(${spaces}"`);
  expect(page2).not.toBe(text);
  const start = Date.now();
  await openChanged(page, { [STYLE]: `p { background: url(${spaces}`, [SECTION]: page2 });
  expect(await readToTheEnd(page)).toEqual([0, 1, 2]);
  expect(Date.now() - start).toBeLessThan(15_000);
});

test("a link in a drawing goes to its section", async ({ page }) => {
  const text = await fixture(page, SECTION);
  const drawing = `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"
    width="90" height="30"><a xlink:href="3.xhtml"><text y="20">On</text></a></svg></body>`;
  await openChanged(page, { [SECTION]: text.replace("</body>", drawing) });
  const section = await page.evaluate(async () => {
    const { harness } = window;
    await harness.view.goTo({ section: 1, offset: 0, context: 0 });
    harness.page
      .querySelector("svg text")
      ?.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    await harness.settle();
    await new Promise((resolve) => setTimeout(resolve, 300));
    return harness.view.place?.start.section;
  });
  expect(section).toBe(2);
});
