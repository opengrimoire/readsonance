import type { Page } from "@playwright/test";
import { expect, test } from "@playwright/test";

/** Opens the page of the devices from the library. */
async function openDevices(page: Page, options = ""): Promise<void> {
  await page.goto(`/?${options}`);
  await page.getByRole("button", { name: "Devices", exact: true }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Devices" })).toBeVisible();
}

/** Opens a book, and waits for its text. */
async function openBook(page: Page, options: string): Promise<void> {
  await page.goto(`/?open=alice&place=alice:1:2000&${options}`);
  await expect(page.locator("footer .percent")).toHaveText(/\d+%/);
}

const openMusic = async (page: Page) => {
  await page.getByRole("button", { name: "Music", exact: true }).click();
  return page.getByRole("complementary", { name: "Music" });
};

const question = (page: Page) => page.getByRole("heading", { name: "Continue where you were on" });

test("shows a code, and hides it", async ({ page }) => {
  await openDevices(page);
  await page.getByRole("button", { name: "Show a code" }).click();
  await expect(page.getByText("K7QM 2XRA 9TWC 4HNE")).toBeVisible();
  await expect(page.getByText(/sudo ufw allow/)).toBeVisible();
  await page.getByRole("button", { name: "Hide the code" }).click();
  await expect(page.getByText("K7QM 2XRA 9TWC 4HNE")).toHaveCount(0);
});

test("pairs with a typed code, and keeps the code when it fails", async ({ page }) => {
  await openDevices(page);
  const code = page.getByRole("textbox", { name: "Code of the other device" });
  const pair = page.getByRole("button", { name: "Pair", exact: true });
  await expect(pair).toBeDisabled();
  await code.fill("k7qm 2xra 9twc 4hne");
  await code.press("Enter");
  await expect(page.getByText("Looking for the device")).toBeVisible();
  await expect(pair).toBeDisabled();

  await page.evaluate(() => {
    window.fixtureBackend.others.tell({ pairing: { state: "failed", trouble: "not-found" } });
  });
  await expect(page.getByText("No device on this network shows that code.")).toBeVisible();
  await expect(code).toHaveValue("k7qm 2xra 9twc 4hne");

  await page.getByRole("textbox", { name: "Its address" }).fill("192.168.1.20:41733");
  await pair.click();
  await page.evaluate(() => {
    window.fixtureBackend.others.tell({ pairing: { state: "none" } });
  });
  await expect(code).toHaveValue("");
  expect(await page.evaluate(() => window.fixtureBackend.others.pairings)).toEqual([
    { code: "k7qm 2xra 9twc 4hne", address: null },
    { code: "k7qm 2xra 9twc 4hne", address: "192.168.1.20:41733" },
  ]);
});

test("says what is wrong with each device", async ({ page }) => {
  await openDevices(page, "devices=troubled");
  const desk = page.getByRole("listitem").filter({ hasText: "Desk computer" });
  await expect(desk).toContainText("3 minutes ago");
  await expect(desk).toContainText("It is not on this network now");
  const phone = page.getByRole("listitem").filter({ hasText: "Phone" });
  await expect(phone).toContainText("Not synced yet");
  await expect(phone).toContainText("another version of the app");
  await expect(page.getByRole("listitem").filter({ hasText: "Tablet" })).toContainText("Syncing");
});

test("says that other devices are not available", async ({ page }) => {
  await openDevices(page, "devices=off");
  await expect(page.getByText("Other devices are not available now")).toBeVisible();
  await expect(page.getByRole("button", { name: "Show a code" })).toHaveCount(0);
});

test("removes a device only after a question", async ({ page }) => {
  await openDevices(page, "devices=paired");
  await page.getByRole("button", { name: "Remove: Phone" }).click();
  await expect(page.getByRole("dialog")).toContainText("Remove “Phone”?");
  await page.getByRole("dialog").getByRole("button", { name: "Remove" }).click();
  await expect(page.getByRole("listitem")).toHaveCount(1);
});

test("renames this device, and never leaves it without a name", async ({ page }) => {
  await openDevices(page);
  const name = page.getByRole("textbox", { name: "Name of this device" });
  await name.fill("  ");
  await name.blur();
  await expect(name).toHaveValue("Laptop");
  await name.fill("Kitchen");
  await name.blur();
  expect(await page.evaluate(() => window.fixtureBackend.others.state.name)).toBe("Kitchen");
});

test("brings a book from another device", async ({ page }) => {
  await page.goto("/?devices=paired");
  const others = page.getByRole("region", { name: "On your other devices" });
  await others.getByRole("button", { name: "Bring here" }).click();
  await expect(others).toContainText("Looking for it");
  await page.evaluate(() => {
    window.fixtureBackend.others.download("rules", {
      here: 1_000_000,
      bytes: 4_000_000,
      trouble: null,
    });
  });
  await expect(others.getByRole("progressbar")).toHaveAttribute("value", "1000000");
  await page.evaluate(() => {
    window.fixtureBackend.others.download("rules", { here: 0, bytes: 0, trouble: "away" });
  });
  await expect(others).toContainText("It is not on this network now");
  await others.getByRole("button", { name: "Try again" }).click();
  await page.evaluate(() => {
    window.fixtureBackend.bringBook("rules");
  });
  await expect(others).toHaveCount(0);
});

test("says that a removed book leaves the other devices too", async ({ page }) => {
  const text = "It also leaves your other devices.";
  const remove = page.getByRole("button", { name: /^Remove: / }).first();
  await page.goto("/");
  await remove.click();
  await expect(page.getByRole("dialog")).not.toContainText(text);
  await page.goto("/?devices=paired");
  await remove.click();
  await expect(page.getByRole("dialog")).toContainText(text);
});

test("offers no other place for the music without paired devices", async ({ page }) => {
  await openBook(page, "player=playing");
  await expect((await openMusic(page)).getByRole("radio", { name: "This device" })).toHaveCount(0);
});

test("plays on another device, and comes back", async ({ page }) => {
  await openBook(page, "player=playing&devices=paired");
  const music = await openMusic(page);
  await expect(music.getByRole("radio", { name: "This device" })).toBeChecked();
  await music.getByRole("radio", { name: "Desk computer" }).check();
  await expect(music.getByRole("radio", { name: "Desk computer" })).toBeChecked();
  expect(await page.evaluate(() => window.fixtureBackend.asked)).toEqual([
    { device: "desk", replaces: false },
  ]);
  await music.getByRole("radio", { name: "This device" }).check();
  await expect(music.getByRole("radio", { name: "This device" })).toBeChecked();
});

test("takes a busy device only when the person says so", async ({ page }) => {
  await openBook(page, "player=playing&devices=paired&where=busy");
  const music = await openMusic(page);
  await expect(music).toContainText("Desk computer already plays for another device");
  await music.getByRole("button", { name: "Play there anyway" }).click();
  expect(await page.evaluate(() => window.fixtureBackend.asked)).toEqual([
    { device: "desk", replaces: true },
  ]);
  await expect(music).not.toContainText("already plays");
});

test("says that the connection is lost, also while the bars are hidden", async ({ page }) => {
  await openBook(page, "devices=paired");
  await page.keyboard.press("PageDown");
  await expect(page.locator(".controls")).toHaveCount(0);
  await page.evaluate(() => {
    window.fixtureBackend.music.playAt({
      state: "here",
      notice: { device: "desk", why: { kind: "lost" } },
    });
  });
  const line = page.getByRole("button", { name: /The connection with Desk computer was lost/ });
  await line.click();
  const music = page.getByRole("complementary", { name: "Music" });
  await music.getByRole("button", { name: "Play here" }).click();
  await expect(music).not.toContainText("The connection with Desk computer was lost");
});

test("forgets a lost connection when the person has read about it", async ({ page }) => {
  await openBook(page, "devices=paired&where=lost");
  const music = await openMusic(page);
  await expect(music).toContainText("The connection with");
  await music.getByRole("button", { name: "Hide this message" }).click();
  await expect(music).not.toContainText("The connection with");
  await expect(music.getByRole("button", { name: "Play music" })).toBeVisible();
});

test("turns off the buttons that the other device cannot hear", async ({ page }) => {
  await openBook(page, "player=playing&devices=paired&where=broken");
  const music = await openMusic(page);
  await expect(music.getByRole("button", { name: "Pause", exact: true })).toBeDisabled();
  await expect(music.getByRole("slider")).toBeDisabled();
  await expect(music.getByRole("button", { name: "Play here" })).toBeEnabled();
});

test("gives this device back to its own book", async ({ page }) => {
  await openBook(page, "player=playing&devices=paired&where=serving");
  const music = await openMusic(page);
  await expect(music).toContainText("This device plays for Phone");
  await expect(music.getByRole("button", { name: "Scenes of the book" })).toHaveCount(0);
  await music.getByRole("button", { name: "Use it for this book" }).click();
  await expect(music.getByRole("button", { name: "Scenes of the book" })).toBeVisible();
});

test("offers one button for the music while this device plays for another one", async ({
  page,
}) => {
  await openBook(page, "devices=paired&where=serving");
  const music = await openMusic(page);
  await expect(music.getByRole("button", { name: "Use it for this book" })).toBeVisible();
  await expect(music.getByRole("button", { name: "Play music" })).toHaveCount(0);
});

test("asks before it goes to the place of another device", async ({ page }) => {
  await openBook(page, "devices=paired&further=2:3000");
  await expect(question(page)).toBeVisible();
  const before = await page.locator("footer .percent").textContent();
  await page.waitForTimeout(500);
  await expect(page.locator("footer .percent")).toHaveText(before ?? "");

  await page.getByRole("button", { name: "Go there" }).click();
  await expect(page.locator("footer .percent")).not.toHaveText(before ?? "");
  await expect(question(page)).toHaveCount(0);
  await page.getByRole("button", { name: "Return to where you were" }).click();
  await expect(page.locator("footer .percent")).toHaveText(before ?? "");
});

test("does not repeat the question about a place that the person declined", async ({ page }) => {
  await openBook(page, "devices=paired&further=2:3000");
  await page.getByRole("button", { name: "Stay here" }).click();
  await expect(question(page)).toHaveCount(0);

  const tell = (offset: number) =>
    page.evaluate((there) => {
      const backend = window.fixtureBackend;
      backend.elsewhere = {
        device: "Phone",
        place: { section: 2, offset: there, context: 0 },
      };
      backend.tellBooks(["alice"]);
    }, offset);
  await tell(2900);
  await page.waitForTimeout(300);
  await expect(question(page)).toHaveCount(0);
  await tell(3600);
  await expect(question(page)).toBeVisible();
});

test("remembers the declined place when the book opens again", async ({ page }) => {
  await openBook(page, "devices=paired&further=2:3000");
  await page.getByRole("button", { name: "Stay here" }).click();
  await page.getByRole("button", { name: "Library" }).click();
  await page.getByRole("button", { name: /Alice/ }).first().click();
  await expect(page.locator("footer .percent")).toBeVisible();
  await page.waitForTimeout(300);
  await expect(question(page)).toHaveCount(0);
});

test("does not ask about a place that the person has passed", async ({ page }) => {
  await openBook(page, "devices=paired&further=1:100");
  await page.waitForTimeout(300);
  await expect(question(page)).toHaveCount(0);
});
