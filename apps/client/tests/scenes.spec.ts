import type { Locator, Page } from "@playwright/test";
import { expect, test } from "@playwright/test";

const READING = "/?open=alice&place=alice:1:2000";

/** Opens the scenes of the book, and gives the panel. */
async function openScenes(page: Page, options = ""): Promise<Locator> {
  await page.goto(`${READING}${options}`);
  await expect(page.locator("footer .percent")).toHaveText(/\d+%/);
  await page.getByRole("button", { name: "Music", exact: true }).click();
  await page.getByRole("button", { name: "Scenes of the book" }).click();
  const panel = page.getByRole("complementary", { name: "Scenes of the book" });
  await expect(panel.getByRole("option", { selected: true })).toBeVisible();
  return panel;
}

const chosen = (panel: Locator): Locator => panel.getByRole("option", { selected: true });
const placeOf = (page: Page): Promise<unknown> =>
  page.evaluate(() => window.fixtureBackend.placeOf("alice"));

test("starts at the scene that the person reads", async ({ page }) => {
  const panel = await openScenes(page);
  await expect(chosen(panel)).toHaveAccessibleName(/You are reading it$/);
  await expect(chosen(panel)).toBeInViewport();
  await expect(panel.getByText("You are reading it")).toBeVisible();
  await expect(panel.getByRole("button", { name: "Go there" })).toHaveCount(0);
  await expect(panel.getByRole("button", { name: "Next scene" })).toBeDisabled();
});

test("says nothing about the scenes ahead", async ({ page }) => {
  const panel = await openScenes(page);
  const ahead = panel.getByRole("option", { name: /Not read yet$/ });
  const before = await chosen(panel).getAttribute("aria-label");
  await expect(ahead.first()).toBeDisabled();
  await expect(ahead.first()).toHaveText("");
  // The line has no other way to a scene ahead.
  await ahead.first().click({ force: true });
  await chosen(panel).press("ArrowRight");
  await chosen(panel).press("End");
  await page.waitForTimeout(200);
  await expect(chosen(panel)).toHaveAttribute("aria-label", before ?? "");
});

test("the arrow keys change the scene and never the page", async ({ page }) => {
  const panel = await openScenes(page);
  const place = await placeOf(page);
  const first = await chosen(panel).getAttribute("aria-label");
  await chosen(panel).focus();
  await page.keyboard.press("ArrowLeft");
  await expect(chosen(panel)).not.toHaveAttribute("aria-label", first ?? "");
  await expect(chosen(panel)).toBeFocused();
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowRight");
  await expect(chosen(panel)).toHaveAttribute("aria-label", first ?? "");
  await page.keyboard.press("Home");
  await expect(panel.getByRole("heading", { name: "Scene 1", exact: true })).toBeVisible();
  await page.waitForTimeout(300);
  expect(await placeOf(page)).toEqual(place);
});

test("goes to a scene from before, which is then the scene of the moment", async ({ page }) => {
  const panel = await openScenes(page);
  await panel.getByRole("option", { name: /^Scene 2,/ }).click();
  await expect(panel.getByRole("heading", { name: "Scene 2", exact: true })).toBeVisible();
  await panel.getByRole("button", { name: "Go there" }).click();
  await expect(chosen(panel)).toHaveAccessibleName(/^Scene 2,.*You are reading it$/);
  await expect(panel.getByRole("option", { name: /^Scene 3,.*Not read yet$/ })).toBeVisible();
});

test("follows the reading, unless the person looks at another scene", async ({ page }) => {
  const panel = await openScenes(page);
  const goTo = (section: number, offset: number): Promise<void> =>
    page.evaluate(
      ([at, characters]) =>
        window.fixtureBackend.savePlace("alice", { section: at, offset: characters, context: 0 }),
      [section, offset] as const,
    );
  await goTo(2, 5000);
  await expect(chosen(panel)).toHaveAccessibleName(/You are reading it$/);
  await panel.getByRole("option", { name: /^Scene 3,/ }).click();
  await goTo(2, 7000);
  await expect(panel.getByRole("heading", { name: "Scene 3", exact: true })).toBeVisible();
  // The scene is ahead again.
  await goTo(0, 0);
  await expect(chosen(panel)).toHaveAccessibleName(/^Scene 1,.*You are reading it$/);
});

test("changes the track of a scene, and gives it back to the app", async ({ page }) => {
  const panel = await openScenes(page);
  await panel.getByRole("option", { name: /^Scene 2,/ }).click();
  await expect(panel).toContainText("It fits this scene: mystery, sea");
  await panel.getByRole("button", { name: "Change" }).click();
  await panel.getByRole("searchbox").fill("room two");
  await expect(panel.getByRole("listitem")).toHaveCount(1);
  await panel.getByRole("button", { name: /^Room two/ }).click();
  await expect(panel.locator(".title")).toHaveText("Room two");
  await expect(panel).toContainText("You chose it for this scene");
  await expect(panel.getByRole("searchbox")).toHaveCount(0);
  await expect(panel.getByRole("button", { name: "Change" })).toBeFocused();
  await expect(panel.getByRole("button", { name: "Change" })).toHaveAttribute(
    "aria-expanded",
    "false",
  );
  await expect(chosen(panel)).toHaveAccessibleName(/You keep its track/);

  await panel.getByRole("button", { name: "Let the app choose" }).click();
  await expect(panel.locator(".title")).not.toHaveText("Room two");
  await expect(chosen(panel)).not.toHaveAccessibleName(/You keep its track/);
});

test("corrects the tags of a scene, and gives them back to the app", async ({ page }) => {
  const panel = await openScenes(page);
  await panel.getByRole("option", { name: /^Scene 3,/ }).click();
  await expect(panel.getByRole("heading", { name: "Scene 3", exact: true })).toBeVisible();
  await expect(panel.getByRole("radio", { name: "Bright" })).toBeChecked();
  await panel.getByRole("radio", { name: "Dark" }).check();
  await panel.getByRole("checkbox", { name: "Sea" }).uncheck();
  await panel.getByRole("checkbox", { name: "Castle" }).check();
  await expect(chosen(panel)).toHaveAccessibleName(/^Scene 3, Dark/);
  await expect(panel.getByRole("checkbox", { name: "Sea" })).not.toBeChecked();
  await expect(panel.getByRole("checkbox", { name: "Castle" })).toBeChecked();

  await panel.getByRole("button", { name: "Reset: Mood" }).click();
  await expect(panel.getByRole("radio", { name: "Bright" })).toBeChecked();
  await expect(panel.getByRole("button", { name: "Reset: Places" })).toBeVisible();
});

test("goes back to the music", async ({ page }) => {
  const panel = await openScenes(page, "&player=playing");
  await expect(panel.locator(".title")).toHaveText("The drowned king");
  await panel.getByRole("button", { name: "Back" }).click();
  await expect(page.getByRole("complementary", { name: "Music" })).toBeVisible();
});
