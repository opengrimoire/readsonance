import type { Page } from "@playwright/test";
import { expect, test } from "@playwright/test";

import alice from "../../../fixtures/locators/alice.json" with { type: "json" };
import type {} from "./harness.ts";

/** Opens the page with one view and no interface around it. */
async function openHarness(page: Page, id: string, style = {}): Promise<void> {
  await page.goto("/tests/harness.html");
  await page.waitForFunction(() => "harness" in window);
  await page.evaluate(([book, choices]) => window.harness.open(book, choices), [
    id,
    style,
  ] as const);
}

for (const id of ["alice", "quiroga", "rules"]) {
  for (const flow of ["pages", "scroll"] as const) {
    test(`finds every paragraph of ${id} with ${flow}`, async ({ page }) => {
      await openHarness(page, id, { flow });
      const result = await page.evaluate(() => window.harness.checkPlaces([80, 200, 110]));
      expect(result.mistakes).toEqual([]);
      expect(result.checked).toBeGreaterThan(10);
    });
  }
}

test("stays on the same text when the window changes", async ({ page }) => {
  await openHarness(page, "alice");
  const place = await page.evaluate(async () => {
    const { view } = window.harness;
    await view.goTo({ section: 1, offset: 5000, context: 0 });
    return view.place?.start;
  });
  if (!place) throw new Error("The view has no place");
  for (const width of [420, 900, 1600]) {
    await page.setViewportSize({ width, height: 700 });
    await page.evaluate(() => window.harness.settle());
    expect(await page.evaluate((at) => window.harness.isVisible(at), place), String(width)).toBe(
      true,
    );
    expect(await page.evaluate(() => window.harness.view.place?.start)).toEqual(place);
  }
});

test("reads a book from its start to its end without a gap", async ({ page }) => {
  await openHarness(page, "alice");
  const places = await page.evaluate(async () => {
    const { view, moves } = window.harness;
    for (let turn = 0; turn < 200; turn += 1) {
      const before = moves.length;
      await view.next();
      if (moves.length === before) break;
    }
    return moves;
  });
  const last = places.at(-1);
  expect(last?.start.section).toBe(2);
  expect(last?.end).toBe(alice.sections[2]?.length);
  for (const [index, place] of places.entries()) {
    const before = places[index - 1];
    if (!before) continue;
    expect(place.jump).toBe(false);
    if (before.start.section === place.start.section) expect(place.start.offset).toBe(before.end);
    else expect(place.start).toMatchObject({ section: before.start.section + 1, offset: 0 });
  }
});

test("marks a search result", async ({ page }) => {
  await openHarness(page, "quiroga");
  const marked = await page.evaluate(async () => {
    const [found] = await window.fixtureBackend.search("quiroga");
    if (!found) return null;
    await window.harness.view.goToMark(found.start, found.length);
    const highlights = window.harness.page.defaultView?.CSS.highlights;
    const [range] = highlights?.get("found") ?? [];
    return { text: (range as Range | undefined)?.toString(), expected: found.text };
  });
  expect(marked?.text).toBe(marked?.expected);
  expect(marked?.text).toBeTruthy();
});

test("the size of the text also changes a size that the book fixes", async ({ page }) => {
  await openHarness(page, "rules", { size: 100 });
  const sizes = await page.evaluate(async () => {
    const { harness } = window;
    const measured: string[] = [];
    for (const size of [100, 200]) {
      await harness.open("rules", { size });
      await harness.view.goTo(harness.placeOf("One line"));
      const fixed = harness.page.querySelector("p[style]");
      if (fixed) measured.push(getComputedStyle(fixed).fontSize);
    }
    return measured;
  });
  expect(sizes).toEqual(["24px", "48px"]);
});

test("a text that scrolls still moves after its first and its last line", async ({ page }) => {
  await openHarness(page, "alice", { flow: "scroll" });
  const places = await page.evaluate(async () => {
    const { harness } = window;
    const { view } = harness;
    const seen: (number | undefined)[] = [];
    await view.goTo({ section: 0, offset: 0, context: 0 });
    for (let turn = 0; turn < 3; turn += 1) await view.previous();
    await view.next();
    await harness.settle();
    seen.push(view.place?.start.offset);
    await view.goTo({ section: 2, offset: 1, context: 0 });
    for (let turn = 0; turn < 60; turn += 1) await view.next();
    await harness.settle();
    seen.push(view.place?.start.offset);
    await view.previous();
    await harness.settle();
    seen.push(view.place?.start.offset);
    return seen;
  });
  const [afterStart = 0, atEnd = 0, before = 0] = places;
  expect(afterStart).toBeGreaterThan(0);
  expect(before).toBeLessThan(atEnd);
});

test("a jump during another movement does not give a wrong place", async ({ page }) => {
  await openHarness(page, "alice");
  const result = await page.evaluate(async () => {
    const { harness } = window;
    const { view } = harness;
    await view.goTo({ section: 1, offset: 0, context: 0 });
    await Promise.all([view.next(), view.goTo({ section: 2, offset: 500, context: 0 })]);
    await harness.settle();
    const { place } = view;
    return { place, visible: place && harness.isVisible(place.start) };
  });
  expect(result.visible).toBe(true);
});
