import type { Page } from "@playwright/test";
import { expect, test } from "@playwright/test";

async function openMusic(page: Page, options = ""): Promise<void> {
  await page.goto(`/?${options}`);
  await page.getByRole("button", { name: "Music", exact: true }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Music" })).toBeVisible();
}

test("adds and removes a folder with music", async ({ page }) => {
  await openMusic(page, "music=none");
  await page.getByRole("button", { name: "Add folder" }).click();
  await expect(page.getByText("/home/ana/Music", { exact: true })).toBeVisible();
  await expect(page.getByRole("button", { name: /^Quiet rooms/ })).toBeVisible();

  await page.getByRole("button", { name: "Remove: /home/ana/Music" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Remove" }).click();
  await expect(page.getByText("The app never changes your files.")).toBeVisible();
});

test("corrects one track and goes back to the choice of the app", async ({ page }) => {
  await openMusic(page);
  await page.getByRole("button", { name: /^Quiet rooms/ }).click();
  await page.getByRole("button", { name: "1 Room one" }).click();
  const editor = page.getByRole("dialog", { name: "Room one" });
  await expect(editor.getByRole("radio", { name: "Dark" })).toBeChecked();
  await expect(editor.getByRole("button", { name: /^Reset/ })).toHaveCount(0);

  await editor.getByRole("radio", { name: "Bright" }).check();
  await editor.getByRole("checkbox", { name: "Sea" }).uncheck();
  await expect(editor.getByRole("checkbox", { name: "Sea" })).not.toBeChecked();
  await expect(editor.getByRole("checkbox", { name: "Night" })).toBeChecked();

  await editor.getByRole("button", { name: "Reset: Mood" }).click();
  await expect(editor.getByRole("radio", { name: "Dark" })).toBeChecked();
  await expect(editor.getByRole("button", { name: "Reset: Places" })).toBeVisible();
});

test("corrects a whole album, also when a search shows only a part of it", async ({ page }) => {
  await openMusic(page);
  await page.getByRole("searchbox").fill("rooftop");
  await expect(page.getByRole("button", { name: "3 Rooftop" })).toBeVisible();
  await expect(page.getByRole("button", { name: /First day/ })).toHaveCount(0);

  await page.getByRole("button", { name: "Tags of the album Paper Moon Academy OST" }).click();
  await page.getByRole("dialog").getByRole("checkbox", { name: "Never play" }).check();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await page.getByRole("searchbox").fill("paper moon");
  await expect(page.getByText("Never plays")).toHaveCount(4);
});

test("shows why a track does not play, and the files that cannot", async ({ page }) => {
  await openMusic(page);
  await page.getByRole("searchbox").fill("opening");
  await expect(page.getByRole("button", { name: "1 Opening Lyrics" })).toBeVisible();

  await page.getByText("Files that cannot play: 1").click();
  await expect(page.getByText("Unknown format")).toBeVisible();
});

test("offers the model that listens", async ({ page }) => {
  await openMusic(page, "listening=ask");
  await expect(page.getByText("The app needs a sound model")).toBeVisible();
  await page.getByRole("button", { name: "Download" }).click();
  await expect(page.getByText("Listening to your music, 0%")).toBeVisible();
});

test("sets up YouTube, and shows only its state after it works once", async ({ page }) => {
  await openMusic(page, "music=none");
  const section = page.locator("section", { has: page.getByRole("heading", { name: "YouTube" }) });
  const status = section.getByRole("status");
  const start = page.getByRole("button", { name: "Open YouTube" });
  await page.getByRole("button", { name: "Set up" }).click();
  await expect(page.getByText("Chromium comes from Snap or Flatpak")).toBeVisible();
  await expect(page.getByRole("radio")).toHaveCount(2);
  await expect(start).toHaveCount(0);

  await page.getByRole("radio", { name: "Google Chrome" }).check();
  await expect(page.getByText("chrome://extensions", { exact: true })).toBeVisible();
  await page.getByRole("radio", { name: "Brave" }).check();
  await expect(page.getByText("brave://extensions", { exact: true })).toBeVisible();
  await start.click();
  await expect(status).toHaveText("Waiting for the browser");
  await expect(start).toBeDisabled();

  await page.evaluate(() => {
    window.fixtureBackend.tellYoutube("silent");
  });
  await expect(status).toContainText("Check in brave://extensions");
  await expect(start).toBeEnabled();
  await page.evaluate(() => {
    window.fixtureBackend.tellYoutube("connected");
  });
  await expect(status).toHaveText("Connected");
  await expect(start).toHaveCount(0);

  await openMusic(page, "youtube=ready");
  await expect(start).toBeVisible();
  await expect(page.getByText("brave://extensions")).toHaveCount(0);
});

test("copies an address of the setup", async ({ context, page }) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await openMusic(page, "youtube=silent");
  await page.getByRole("button", { name: "Set up" }).click();
  await page.getByRole("button", { name: "Copy: brave://extensions" }).click();
  await expect(page.getByRole("button", { name: "Copied" })).toBeVisible();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe("brave://extensions");
});

test("says nothing about YouTube where it cannot work", async ({ page }) => {
  await openMusic(page, "youtube=never");
  await expect(page.getByRole("button", { name: /^Quiet rooms/ })).toBeVisible();
  await expect(page.getByRole("heading", { name: "YouTube" })).toHaveCount(0);
});
