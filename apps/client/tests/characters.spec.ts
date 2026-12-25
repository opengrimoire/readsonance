import type { Locator, Page } from "@playwright/test";
import { expect, test } from "@playwright/test";

/** Opens the characters of the book, and gives the panel. */
async function openCharacters(page: Page, options = "&place=alice:1:2000"): Promise<Locator> {
  await page.goto(`/?open=alice${options}`);
  await expect(page.locator("footer .percent")).toHaveText(/\d+%/);
  await page.getByRole("button", { name: "Music", exact: true }).click();
  await page.getByRole("button", { name: "Characters" }).click();
  const panel = page.getByRole("complementary", { name: "Characters" });
  await expect(panel.getByRole("region").first()).toBeVisible();
  return panel;
}

const row = (panel: Locator, name: string): Locator =>
  panel.getByRole("region", { name, exact: true }).locator("button.row");

test("shows only the characters whom the person has met", async ({ page }) => {
  const panel = await openCharacters(page);
  await expect(panel.getByRole("region")).toHaveCount(3);
  await expect(panel).not.toContainText("The Queen of Hearts");
  await expect(row(panel, "Alice")).toContainText("Lanterns of the Deep");
});

test("listens to a track of a theme, and pauses it", async ({ page }) => {
  const panel = await openCharacters(page);
  await row(panel, "Alice").click();
  await panel.getByRole("button", { name: "Listen to Below the tide" }).click();
  await panel.getByRole("button", { name: "Pause", exact: true }).click();
  await expect(panel.getByRole("button", { name: "Play", exact: true })).toBeVisible();
  await panel.getByRole("button", { name: "Back" }).click();
  const music = page.getByRole("complementary", { name: "Music" });
  await expect(music.locator(".title")).toHaveText("Below the tide");
  await expect(music).toContainText("You asked for it");
});

test("changes the tracks of a theme, turns it off and gives it back", async ({ page }) => {
  const panel = await openCharacters(page);
  await row(panel, "The White Rabbit").click();
  await panel.getByRole("button", { name: "Choose tracks" }).click();
  // The second one is pressed before the answer about the first one.
  await panel.getByRole("button", { name: /^Room one/ }).click();
  await panel.getByRole("button", { name: /^Room two/ }).click();
  await expect(panel.getByRole("button", { name: /^Listen to/ })).toHaveCount(2);
  await expect(row(panel, "The White Rabbit")).toContainText("Quiet rooms");
  await panel.getByRole("button", { name: /^Room one/ }).click();
  await expect(panel.getByRole("button", { name: /^Listen to/ })).toHaveCount(1);
  await panel.getByRole("button", { name: /^Room two/ }).click();
  await expect(row(panel, "The White Rabbit")).toContainText("Without a theme");

  await panel.getByRole("button", { name: "Let the app choose" }).click();
  await expect(row(panel, "The White Rabbit")).not.toContainText("Without a theme");
  await expect(row(panel, "The White Rabbit")).toBeFocused();

  await row(panel, "Alice").click();
  await panel.getByRole("button", { name: "No theme" }).click();
  await expect(row(panel, "Alice")).toContainText("Without a theme");
  await expect(row(panel, "Alice")).toBeFocused();
});

test("joins two names, and separates them", async ({ page }) => {
  const panel = await openCharacters(page);
  await row(panel, "Mary Ann").click();
  await panel.getByRole("button", { name: "Same person as…" }).click();
  await panel.getByRole("list", { name: "Same person as…" }).getByText("The White Rabbit").click();
  await expect(panel.getByRole("region")).toHaveCount(2);
  const rabbit = panel.getByRole("region", { name: "The White Rabbit" });
  await expect(row(panel, "The White Rabbit")).toBeFocused();
  await expect(rabbit).toContainText("Also Mary Ann");
  await rabbit.getByRole("button", { name: "Separate the names" }).click();
  await expect(panel.getByRole("region")).toHaveCount(3);
});

test("chooses a track while an old search is still running", async ({ page }) => {
  const panel = await openCharacters(page);
  await page.evaluate(() => {
    const { fixtureBackend } = window;
    const search = fixtureBackend.characterTracks;
    fixtureBackend.characterTracks = async (id, place, query) => {
      if (query === "late") {
        await new Promise<void>((resolve) => {
          window.addEventListener("late", () => {
            resolve();
          });
        });
        document.body.dataset["late"] = "true";
      }
      return search(id, place, query);
    };
  });
  await row(panel, "The White Rabbit").click();
  await panel.getByRole("button", { name: "Choose tracks" }).click();
  const field = panel.getByRole("searchbox");
  await field.fill("late");
  await page.waitForTimeout(400);
  await field.fill("");
  await expect(panel.getByRole("button", { name: /^Room one/ })).toBeVisible();
  await page.evaluate(() => window.dispatchEvent(new Event("late")));
  await expect(page.locator("body")).toHaveAttribute("data-late", "true");
  await panel.getByRole("button", { name: /^Room one/ }).click();
  await expect(panel.getByRole("button", { name: /^Listen to/ })).toHaveCount(1);
});

test("says that the search is not over, or that it failed", async ({ page }) => {
  const panel = await openCharacters(page);
  for (const [search, text] of [
    ["running", "Looking for the characters…"],
    ["failed", "The characters could not be found"],
    ["done", "Nobody has appeared yet"],
  ] as const) {
    await page.evaluate((search) => {
      const { fixtureBackend } = window;
      fixtureBackend.bookCharacters = () => Promise.resolve({ search, list: [] });
      const { book } = fixtureBackend.music.player;
      if (book) fixtureBackend.music.tell({ book: { ...book, revision: book.revision + 1 } });
    }, search);
    await expect(panel).toContainText(text);
  }
});

test("the reason names the character of the theme", async ({ page }) => {
  await page.goto("/?open=alice&place=alice:1:2000&player=theme");
  await expect(page.locator("footer")).toContainText("Theme of Alice, tense version");
});
