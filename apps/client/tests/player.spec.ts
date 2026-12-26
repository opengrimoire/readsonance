import type { Page } from "@playwright/test";
import { expect, test } from "@playwright/test";

import type { Player } from "../src/lib/backend/player.ts";

const READING = "/?open=alice&place=alice:1:2000";
const SIZES = [
  { width: 1180, height: 820 },
  { width: 360, height: 740 },
];

/** Changes the state of the false player. */
async function tell(page: Page, change: Partial<Player>): Promise<void> {
  await page.evaluate((state) => {
    window.fixtureBackend.music.tell(state);
  }, change);
}

async function openPanel(page: Page): Promise<void> {
  await page.getByRole("button", { name: "Music", exact: true }).click();
  await expect(page.getByRole("complementary", { name: "Music" })).toBeVisible();
}

/** Where the pages are, and which text they show. */
async function textOf(page: Page): Promise<unknown> {
  const pages = page.locator(".pages");
  return {
    box: await pages.boundingBox(),
    percent: await page.locator("footer .percent").textContent(),
    place: await page.evaluate(() => window.fixtureBackend.placeOf("alice")),
  };
}

for (const size of SIZES) {
  for (const flow of ["pages", "scroll"]) {
    test(`the music never moves the text: ${flow}, ${String(size.width)} px`, async ({ page }) => {
      await page.setViewportSize(size);
      await page.goto(`${READING}&flow=${flow}`);
      await expect(page.locator("footer .percent")).toHaveText(/\d+%/);
      await page.keyboard.press("PageDown");
      await page.waitForTimeout(500);
      const before = await textOf(page);

      await page.keyboard.press("Escape");
      await page.getByRole("button", { name: "Play music" }).click();
      await expect(page.getByRole("button", { name: /The drowned king/ })).toBeVisible();
      await openPanel(page);
      await page.getByRole("button", { name: "Another track" }).click();
      await expect(page.getByRole("button", { name: /The drowned king/ })).toBeHidden();
      await tell(page, { status: { state: "waiting", silence: "no-fit" } });
      await page.keyboard.press("Escape");
      await page.keyboard.press("Escape");
      await page.waitForTimeout(500);
      expect(await textOf(page)).toEqual(before);
    });
  }
}

test("the music line hides while the person reads", async ({ page }) => {
  await page.goto(`${READING}&player=playing`);
  const line = page.getByRole("button", { name: /The drowned king/ });
  await expect(line).toContainText("It fits this scene: dark, mystery, sea");
  await expect(page.locator("footer .percent")).toHaveText(/\d+%/);
  await page.keyboard.press("PageDown");
  await expect(line).toBeHidden();
  await page.keyboard.press("Escape");
  await line.click();
  await expect(page.getByRole("complementary", { name: "Music" })).toBeVisible();
});

test("a track stays for the scene, and then no other one can follow", async ({ page }) => {
  await page.goto(`${READING}&player=playing`);
  await openPanel(page);
  const panel = page.getByRole("complementary");
  await panel.getByRole("checkbox", { name: "Keep it for this scene" }).check();
  await expect(panel.getByRole("status").first()).toHaveText("You chose it for this scene");
  await expect(panel.getByRole("button", { name: "Another track" })).toBeDisabled();

  await panel.getByRole("checkbox", { name: "Keep it for this scene" }).uncheck();
  await expect(panel.getByRole("button", { name: "Another track" })).toBeEnabled();
});

test("shows a kept track that does not play, and releases it", async ({ page }) => {
  await page.goto(`${READING}&player=playing`);
  await openPanel(page);
  const panel = page.getByRole("complementary");
  await panel.getByRole("checkbox", { name: "Keep it for this book" }).check();
  await tell(page, { status: { state: "off" } });
  await expect(panel).toContainText("For this book you keep The drowned king");
  await panel.getByRole("button", { name: "Release" }).click();
  await expect(panel).not.toContainText("you keep");
});

test("blocks a track that was kept, and undoes both", async ({ page }) => {
  await page.goto(`${READING}&player=playing`);
  await openPanel(page);
  const panel = page.getByRole("complementary");
  await panel.getByRole("checkbox", { name: "Keep it for this book" }).check();
  await panel.getByRole("button", { name: "Never play it" }).click();
  await expect(panel).toContainText("The drowned king never plays again");
  await expect(panel.locator(".title")).not.toHaveText("The drowned king");
  await expect(panel).not.toContainText("you keep");
  await panel.getByRole("button", { name: "Undo" }).click();
  await expect(panel).toContainText("For this book you keep The drowned king");
});

test("a blocked track can play again from the page of the music", async ({ page }) => {
  await page.goto(`${READING}&player=playing`);
  await openPanel(page);
  await page.getByRole("button", { name: "Never play it" }).click();
  await page.getByRole("button", { name: "Your music" }).click();
  await page.getByText("Tracks that never play: 1").click();
  await page.getByRole("button", { name: "Allow again: The drowned king" }).click();
  await expect(page.getByText("Tracks that never play: 1")).toBeHidden();

  await page.getByRole("button", { name: "Back" }).click();
  await expect(page.locator(".pages")).toBeVisible();
  await expect(page.locator("footer .percent")).toHaveText(/\d+%/);
});

for (const trouble of ["taken", "lost"] as const) {
  test(`the person decides how the music goes on: ${trouble}`, async ({ page }) => {
    await page.goto(`${READING}&player=${trouble}&youtube=ready`);
    await openPanel(page);
    const panel = page.getByRole("complementary");
    await expect(panel.getByRole("button", { name: "Open YouTube" })).toBeVisible();
    await panel.getByRole("button", { name: "Continue the music" }).click();
    await expect(panel.locator(".title")).toHaveText("The drowned king");
  });
}

test("says what to do when the browser blocks the sound", async ({ page }) => {
  await page.goto(`${READING}&player=blocked`);
  await expect(page.locator("footer")).toContainText("Click once in the YouTube tab");
});

test("a style without tracks offers every style", async ({ page }) => {
  await page.goto(`${READING}&player=no-tracks`);
  await openPanel(page);
  const panel = page.getByRole("complementary");
  await expect(panel.getByRole("button", { name: "Add music" })).toBeVisible();
  await panel.getByRole("radio", { name: "Anime" }).check();
  await expect(panel).toContainText("No track of this style can play");
  await panel.getByRole("button", { name: "Play every style" }).click();
  await expect(panel.getByRole("radio", { name: "Anime" })).not.toBeChecked();
});

test("local music does not need YouTube", async ({ page }) => {
  await page.goto(`${READING}&player=playing`);
  await openPanel(page);
  const panel = page.getByRole("complementary");
  await expect(panel.getByRole("heading", { name: "YouTube" })).toBeVisible();
  await expect(panel.locator(".title")).toHaveText("The drowned king");
  await panel.getByRole("checkbox", { name: "YouTube" }).uncheck();
  await expect(panel.getByRole("heading", { name: "YouTube" })).toBeHidden();
});

test("ignores the choices of another book", async ({ page }) => {
  await page.goto(`${READING}&player=playing`);
  await openPanel(page);
  const panel = page.getByRole("complementary");
  await expect(panel.getByRole("checkbox", { name: "Songs with lyrics" })).toBeVisible();
  await tell(page, {
    book: { id: "quiroga", revision: 1, style: "anime", lyrics: true, lock: null, scene: null },
  });
  await expect(panel.getByRole("checkbox", { name: "Songs with lyrics" })).toBeHidden();
});

test("the volume follows the control", async ({ page }) => {
  await page.goto(`${READING}&player=playing`);
  await openPanel(page);
  const volume = page.getByRole("slider", { name: "Volume" });
  await expect(volume).toHaveValue("70");
  await volume.fill("30");
  await expect(volume).toHaveValue("30");
  expect(await page.evaluate(() => window.fixtureBackend.music.player.volume)).toBe(0.3);
});

test("a choice that is not stored goes back", async ({ page }) => {
  await page.goto(READING);
  await openPanel(page);
  await page.evaluate(() => {
    window.fixtureBackend.chooseForBook = () => Promise.reject(new Error("no space"));
  });
  const lyrics = page.getByRole("checkbox", { name: "Songs with lyrics" });
  await lyrics.click();
  await expect(lyrics).not.toBeChecked();
});

test("a book from a second start replaces the open one", async ({ page }) => {
  await page.goto(READING);
  const title = page.getByRole("heading", { level: 1 });
  const before = await title.textContent();
  await page.evaluate(() => {
    window.fixtureBackend.openFromSystem("quiroga");
  });
  await expect(title).not.toHaveText(before ?? "");
  await expect(page.locator("footer .percent")).toHaveText(/\d+%/);
});

test("says when the kept track is on another device", async ({ page }) => {
  await page.goto(`${READING}&player=playing`);
  await openPanel(page);
  const lock = { track: "far", title: "The far shore", is_here: false };
  await tell(page, {
    book: { id: "alice", revision: 1, lyrics: false, style: null, lock, scene: null },
  });
  const panel = page.getByRole("complementary");
  await expect(panel).toContainText(
    "For this book you keep The far shore, which is not on this device",
  );
});
