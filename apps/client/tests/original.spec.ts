import type { Locator, Page } from "@playwright/test";
import { expect, test } from "@playwright/test";

import { comeFromPdf } from "./original.ts";

/** Opens the sample book as a book that came from a PDF file, and its original. */
async function openOriginal(page: Page): Promise<Locator> {
  await page.goto("/?books=alice");
  await comeFromPdf(page);
  await page.getByRole("button", { name: /Alice/ }).first().click();
  await page.getByRole("button", { name: "Original page" }).click();
  return page.getByRole("complementary", { name: "Original page" });
}

/** @returns How many dark points the picture of the page has. */
async function ink(picture: Locator): Promise<number> {
  return picture.evaluate(async (image) => {
    if (!(image instanceof HTMLImageElement)) throw new Error("it is not a picture");
    await image.decode();
    const canvas = document.createElement("canvas");
    canvas.width = image.naturalWidth;
    canvas.height = image.naturalHeight;
    const context = canvas.getContext("2d");
    if (!context) throw new Error("there is no canvas");
    context.drawImage(image, 0, 0);
    const { data } = context.getImageData(0, 0, canvas.width, canvas.height);
    let count = 0;
    for (let red = 0; red < data.length; red += 4) if ((data[red] ?? 255) < 128) count += 1;
    return count;
  });
}

test("shows the page of the original for the text on the screen", async ({ page }) => {
  const panel = await openOriginal(page);
  await expect(panel.getByRole("img", { name: "Page 1 of 22" })).toBeVisible();

  // The second chapter starts inside a page that has its mark in the chapter before.
  await page.getByRole("button", { name: "Contents" }).click();
  await page.getByRole("button", { name: "The Pool of Tears" }).click();
  await page.getByRole("button", { name: "Original page" }).click();
  await expect(panel.getByRole("img", { name: "Page 4 of 22" })).toBeVisible();
});

test("follows the reading", async ({ page }) => {
  const panel = await openOriginal(page);
  await expect(panel.getByRole("img", { name: "Page 1 of 22" })).toBeVisible();
  for (let turn = 0; turn < 12; turn += 1) {
    await page.keyboard.press("ArrowRight");
    await page.waitForTimeout(150);
  }
  await expect(panel.getByRole("img")).not.toHaveAccessibleName("Page 1 of 22");
});

test("shows the pages around, each with its own content", async ({ page }) => {
  const panel = await openOriginal(page);
  const first = panel.getByRole("img", { name: "Page 1 of 22" });
  await expect(first).toBeVisible();
  const least = await ink(first);
  expect(least).toBeGreaterThan(0);
  await expect(panel.getByRole("button", { name: "Page before" })).toBeDisabled();

  await panel.getByRole("button", { name: "Page after" }).click();
  await panel.getByRole("button", { name: "Page after" }).click();
  const third = panel.getByRole("img", { name: "Page 3 of 22" });
  await expect(third).toBeVisible();
  expect(await ink(third)).toBeGreaterThan(2 * least);

  await panel.getByRole("button", { name: "Page before" }).click();
  await expect(panel.getByRole("img", { name: "Page 2 of 22" })).toBeVisible();
});

test("keeps the place of the text, and closes the file with the panel", async ({ page }) => {
  const panel = await openOriginal(page);
  await expect(panel.getByRole("img")).toBeVisible();
  const converters = page.locator("iframe[src*='converter']");
  await expect(converters).toHaveCount(1);
  const place = await page.evaluate(() => window.fixtureBackend.placeOf("alice"));

  await page.keyboard.press("Escape");
  await expect(panel).toHaveCount(0);
  await expect(converters).toHaveCount(0);
  await page.waitForTimeout(500);
  expect(await page.evaluate(() => window.fixtureBackend.placeOf("alice"))).toEqual(place);
});

test("says when the file cannot be read", async ({ page }) => {
  await page.goto("/?books=alice");
  await comeFromPdf(page);
  await page.evaluate(() => {
    window.fixtureBackend.originals.set("alice", new ArrayBuffer(8));
  });
  await page.getByRole("button", { name: /Alice/ }).first().click();
  await page.getByRole("button", { name: "Original page" }).click();
  await expect(page.getByText("The original page cannot be shown.")).toBeVisible();
  await expect(page.locator("iframe[src*='converter']")).toHaveCount(0);
});

test("only a book that came from a PDF file has an original", async ({ page }) => {
  await page.goto("/?open=alice");
  await expect(page.getByRole("button", { name: "Contents" })).toBeVisible();
  await expect(page.locator("footer .percent")).toBeVisible();
  await expect(page.getByRole("button", { name: "Original page" })).toHaveCount(0);
});
