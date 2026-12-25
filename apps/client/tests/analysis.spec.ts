import { expect, test } from "@playwright/test";

const READING = "/?open=alice&place=alice:1:2000";

test("asks for the model without blocking the book", async ({ page }) => {
  await page.goto(`${READING}&analysis=ask`);
  const card = page.getByRole("region", { name: "Match the music to each scene?" });
  await expect(card).toContainText("135 MB");

  const percent = page.locator("footer .percent");
  const before = await percent.textContent();
  await page.keyboard.press("PageDown");
  await page.keyboard.press("PageDown");
  await expect(percent).not.toHaveText(before ?? "");
});

test("does not ask again after the person says no, and still offers the model", async ({
  page,
}) => {
  await page.goto(`${READING}&analysis=ask`);
  await page.getByRole("button", { name: "Not now" }).click();
  await expect(page.getByRole("button", { name: "Not now" })).toBeHidden();

  await page.getByRole("button", { name: "Music", exact: true }).click();
  await page.getByRole("button", { name: "Download" }).click();
  await expect(page.getByRole("complementary")).toContainText("Understanding the book, 0%");
});

test("stops and continues the analysis", async ({ page }) => {
  await page.goto(`${READING}&analysis=reading`);
  await page.getByRole("button", { name: "Music", exact: true }).click();
  const panel = page.getByRole("complementary");
  await expect(panel.getByRole("progressbar")).toHaveAttribute("value", "0.37");
  await panel.getByRole("button", { name: "Stop" }).click();
  await expect(panel.getByRole("progressbar")).toBeHidden();
  await panel.getByRole("button", { name: "Continue" }).click();
  await expect(panel.getByRole("progressbar")).toBeVisible();
});
