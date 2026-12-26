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
  await expect(page.getByText("Add an EPUB from your files.")).toBeVisible();
  await page.getByRole("button", { name: "Music", exact: true }).click();
  await expect(page.getByText(/^YouTube plays on a computer\./)).toBeVisible();
});
