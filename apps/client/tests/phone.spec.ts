import type { Page } from "@playwright/test";
import { expect, test } from "@playwright/test";

const pressBack = (page: Page): Promise<void> =>
  page.evaluate(() => {
    window.fixtureBackend.phone?.pressBack();
  });

const timesLeft = (page: Page): Promise<number | undefined> =>
  page.evaluate(() => window.fixtureBackend.phone?.left);

test("the back button leaves one thing at a time", async ({ page }) => {
  await page.goto("/?phone&open=alice&place=alice:1:2000");
  await expect(page.locator("footer .percent")).toHaveText(/\d+%/);
  await page.getByRole("button", { name: "Music", exact: true }).click();
  await page.getByRole("button", { name: "Scenes" }).click();
  await expect(page.getByRole("complementary", { name: "Scenes" })).toBeVisible();

  await pressBack(page);
  await expect(page.getByRole("complementary", { name: "Music" })).toBeVisible();
  await pressBack(page);
  await expect(page.getByRole("complementary")).toHaveCount(0);
  await expect(page.locator("footer .percent")).toBeVisible();
  await pressBack(page);
  await expect(page.getByRole("heading", { level: 1, name: "Library" })).toBeVisible();
  expect(await timesLeft(page)).toBe(0);
  await pressBack(page);
  expect(await timesLeft(page)).toBe(1);
});

test("the back button closes a question, and then the page behind it", async ({ page }) => {
  await page.goto("/?phone");
  await page.getByRole("button", { name: "Music", exact: true }).click();
  await page
    .getByRole("button", { name: /^Remove: / })
    .first()
    .click();
  await expect(page.getByRole("dialog")).toBeVisible();
  await pressBack(page);
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByRole("heading", { level: 1, name: "Music" })).toBeVisible();
  await pressBack(page);
  await expect(page.getByRole("heading", { level: 1, name: "Library" })).toBeVisible();
});

test.describe("with a touch screen", () => {
  const UPRIGHT = { width: 393, height: 781 };
  test.use({ viewport: UPRIGHT, hasTouch: true, isMobile: true });

  test("a touch in the middle shows and hides the bars, also after a turn", async ({ page }) => {
    await page.goto("/?phone&open=alice&place=alice:1:2000");
    const bars = page.locator(".reader.controls");
    await expect(bars).toHaveCount(1);
    const touch = (part: number): Promise<void> =>
      page.touchscreen.tap(UPRIGHT.width * part, UPRIGHT.height / 2);
    // The book does not answer until its page is ready.
    await expect(async () => {
      await touch(0.92);
      await expect(bars).toHaveCount(0, { timeout: 500 });
    }).toPass();
    await page.waitForTimeout(600);
    await touch(0.5);
    await expect(bars).toHaveCount(1);
    // The layout aligns the page a moment after the touch.
    await page.waitForTimeout(600);
    await expect(bars).toHaveCount(1);
    await touch(0.5);
    await expect(bars).toHaveCount(0);

    await page.setViewportSize({ width: UPRIGHT.height, height: UPRIGHT.width });
    await page.waitForTimeout(600);
    await page.setViewportSize(UPRIGHT);
    await page.waitForTimeout(600);
    await touch(0.5);
    await page.waitForTimeout(600);
    await expect(bars).toHaveCount(1);
  });
});

test("the bars of the system follow the theme", async ({ page }) => {
  const bars = () => page.evaluate(() => window.fixtureBackend.phone?.bars);
  await page.goto("/?phone&open=alice");
  await expect(page.locator("footer .percent")).toHaveText(/\d+%/);
  await expect.poll(bars).toEqual({ color: "#fdfdfc", isDark: false });
  await page.getByRole("button", { name: "Appearance" }).click();
  await page.getByRole("radio", { name: "Dark" }).check({ force: true });
  await expect.poll(bars).toEqual({ color: "#131716", isDark: true });
});

test("a phone says what YouTube needs, and does not ask to drop files", async ({ page }) => {
  await page.goto("/?phone&books=&music=none&youtube=never");
  await expect(page.getByText("Add a book from your files.")).toBeVisible();
  await page.getByRole("button", { name: "Music", exact: true }).click();
  await expect(page.getByText(/^YouTube plays on a computer\./)).toBeVisible();
});

test("an old web view of a phone shows the music and a book", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.addInitScript(() => {
    // What came to Chromium after version 113, which a phone can still have.
    const missing: [object, string[]][] = [
      [Object, ["groupBy"]],
      [Map, ["groupBy"]],
      [Promise, ["withResolvers", "try"]],
      [URL, ["canParse", "parse"]],
      [Array, ["fromAsync"]],
      [AbortSignal, ["any"]],
      [ArrayBuffer.prototype, ["transfer", "transferToFixedLength"]],
      [Map.prototype, ["getOrInsert", "getOrInsertComputed"]],
      [Set.prototype, ["union", "intersection", "difference", "isSubsetOf", "isDisjointFrom"]],
      [Uint8Array, ["fromBase64", "fromHex"]],
    ];
    const arrays = Object.getPrototypeOf([].values()) as object;
    missing.push([
      Object.getPrototypeOf(arrays) as object,
      [
        "map",
        "filter",
        "take",
        "drop",
        "flatMap",
        "reduce",
        "toArray",
        "forEach",
        "some",
        "every",
        "find",
      ],
    ]);
    for (const [owner, names] of missing) {
      for (const name of names) Reflect.deleteProperty(owner, name);
    }
  });
  await page.goto("/?phone&open=alice&place=alice:1:2000");
  await expect(page.locator("footer .percent")).toHaveText(/\d+%/);
  await pressBack(page);
  await page.getByRole("button", { name: "Music", exact: true }).click();
  await expect(page.getByRole("searchbox")).toBeVisible();
  expect(errors).toEqual([]);
});
