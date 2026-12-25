import type { Locator, Page } from "@playwright/test";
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
  await expect(page.getByRole("button", { name: "1 First day" })).toHaveCount(0);

  await page.getByRole("button", { name: "Tags of the album Paper Moon Academy OST" }).click();
  await page.getByRole("dialog").getByRole("checkbox", { name: "Never play" }).check();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await page.getByRole("searchbox").fill("paper moon");
  const tracks = page.getByRole("button", { name: /^\d .*Never plays$/ });
  await expect(tracks).toHaveCount(4);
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

function videosOf(page: Page): Locator {
  return page.locator("section", { has: page.getByRole("heading", { name: "Videos" }) });
}

/** Pastes as a person does. The field gets the text with its lines. */
async function paste(page: Page, text: string): Promise<void> {
  await page.context().grantPermissions(["clipboard-read", "clipboard-write"]);
  await page.evaluate((copied) => navigator.clipboard.writeText(copied), text);
  await page.getByRole("textbox", { name: "Paste links" }).focus();
  await page.keyboard.press("ControlOrMeta+v");
}

test("adds several videos with their links, and asks for quick tags", async ({ page }) => {
  await openMusic(page, "music=none");
  const videos = videosOf(page);
  await paste(
    page,
    "https://www.youtube.com/watch?v=BBBBBBBBBB1&list=PL1\nhttps://youtu.be/BBBBBBBBBB2",
  );
  const add = videos.getByRole("button", { name: "Add", exact: true });
  await expect(add).toBeDisabled();
  await expect(videos.getByRole("textbox", { name: /BBBBBBBBBB1/ })).toBeFocused();
  await page.keyboard.type("Ember road, Mirel Oda");
  await videos.getByRole("textbox", { name: /BBBBBBBBBB2/ }).fill("Quiet harbor");
  await add.click();

  const first = videos.getByRole("button", { name: /^Ember road/ });
  await expect(first).toHaveAttribute("aria-expanded", "true");
  await expect(first).toContainText("Needs tags");
  await expect(videos.getByRole("button", { name: /^Quiet harbor/ })).toBeVisible();

  await videos.getByRole("checkbox", { name: "Travel" }).check();
  await expect(first).toContainText("Needs tags");
  await videos.getByRole("radio", { name: "None" }).check();
  await expect(first).not.toContainText("Needs tags");
  await expect(videos.getByRole("checkbox", { name: "Travel" })).toBeChecked();
});

test("says why a text adds no video", async ({ page }) => {
  await openMusic(page, "youtube=ready");
  const videos = videosOf(page);
  const problem = videos.getByRole("alert");
  await paste(page, "https://www.youtube.com/playlist?list=PL1");
  await expect(problem).toContainText("A playlist cannot be added");

  const field = videos.getByRole("textbox", { name: "Paste links" });
  await field.fill("https://example.org/watch?v=BBBBBBBBBB1");
  await field.press("Enter");
  await expect(problem).toContainText("not a link of a YouTube video");

  await field.fill("https://youtu.be/AAAAAAAAAA1");
  await expect(problem).toContainText("already have that video");
  await expect(field).toHaveValue("");
});

test("uses the tags of the same recording when the person says yes", async ({ page }) => {
  await openMusic(page, "youtube=ready");
  const videos = videosOf(page);
  const video = videos.getByRole("button", { name: /^Below the tide .Lanterns/ });
  await expect(video).toContainText("Needs tags");
  await expect(videos.getByText("Is it the same recording as Below the tide")).toBeVisible();
  await videos.getByRole("button", { name: "Yes" }).click();
  await expect(videos.getByText("Is it the same recording")).toHaveCount(0);
  await expect(video).not.toContainText("Needs tags");

  await video.click();
  await videos.getByRole("button", { name: "It is another one" }).click();
  await expect(video).toContainText("Needs tags");
  await expect(videos.getByText("Is it the same recording")).toHaveCount(0);
});

test("changes a video, shows the ones without tags, and removes one", async ({ page }) => {
  await openMusic(page, "youtube=ready");
  const videos = videosOf(page);
  await videos.getByRole("checkbox", { name: "Only without tags: 2" }).check();
  await expect(videos.getByRole("button", { name: /^First day/ })).toHaveCount(0);

  await videos.getByRole("button", { name: /^Snow over/ }).click();
  const name = videos.getByRole("textbox", { name: "Name and artist" });
  await name.fill("Snow, Mirel Oda");
  await name.press("Enter");
  await expect(videos.getByRole("button", { name: /^Snow, Mirel Oda/ })).toBeVisible();

  await videos.getByRole("button", { name: "All tags" }).click();
  await page.getByRole("dialog").getByRole("checkbox", { name: "Never play" }).check();
  await page.keyboard.press("Escape");
  await expect(videos.getByRole("button", { name: /^Snow, Mirel Oda/ })).toContainText(
    "Never plays",
  );

  await videos.getByRole("button", { name: "Remove" }).click();
  await expect(videos.getByText("Snow, Mirel Oda")).toHaveCount(0);
});

test("tells in another page that the browser added a video", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("button", { name: "Music", exact: true })).toBeVisible();
  await page.evaluate(() => {
    window.fixtureBackend.addFromBrowser("BBBBBBBBBB1", "Ember road");
  });
  await expect(page.getByText("The videos that you add in the browser")).toBeVisible();
  await page.getByRole("button", { name: "Music", exact: true }).click();
  await expect(videosOf(page).getByRole("button", { name: /^Ember road/ })).toBeVisible();
});
