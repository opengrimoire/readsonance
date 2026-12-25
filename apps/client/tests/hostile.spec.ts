import { expect, test } from "@playwright/test";

import type {} from "./harness.ts";

test("a hostile book runs nothing, calls nobody and stays in its frame", async ({ page }) => {
  const requests: string[] = [];
  page.on("request", (request) => requests.push(request.url()));
  const popups: string[] = [];
  page.on("popup", (popup) => popups.push(popup.url()));
  await page.goto("/tests/harness.html");
  await page.waitForFunction(() => "harness" in window);
  const hasText = await page.evaluate(async () => {
    await window.harness.open("hostile");
    return (await window.fixtureBackend.openBook("hostile", 1)).sections.map((it) => it.length > 0);
  });
  const address = page.url();

  for (let section = 0; section < hasText.length; section += 1) {
    await page.evaluate(
      (index) => window.harness.view.goTo({ section: index, offset: 0, context: 0 }),
      section,
    );
    // Click everything that a person could click.
    await page.evaluate(async () => {
      const { harness } = window;
      const targets = harness.page.querySelectorAll<HTMLElement | SVGElement>(
        "a, button, input, img, svg *",
      );
      for (const target of targets) {
        target.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
      }
      await harness.settle();
    });
    await page.waitForTimeout(300);
    const found = await page.evaluate(() => ({
      text: window.harness.page.body.textContent.trim().length,
      active: window.harness.page.querySelectorAll(
        "script, iframe[src]:not([src^='blob:']), [onclick], [onload], [onerror], base, meta[http-equiv]",
      ).length,
    }));
    if (hasText[section]) expect(found.text, `section ${String(section)}`).toBeGreaterThan(0);
    expect(found.active, `section ${String(section)}`).toBe(0);
  }

  expect(await page.evaluate(() => "hacked" in window)).toBe(false);
  expect(page.url()).toBe(address);
  expect(popups).toEqual([]);
  expect(
    requests.filter((url) => !/^(blob:|data:|http:\/\/127\.0\.0\.1:5184\/)/.test(url)),
  ).toEqual([]);
});
