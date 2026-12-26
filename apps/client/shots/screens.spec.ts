import type { Page } from "@playwright/test";
import { expect, test } from "@playwright/test";
import axe from "axe-core";

import type { Catalog, TextKey } from "../src/lib/i18n/catalog.ts";
import { en } from "../src/lib/i18n/en.ts";
import { es } from "../src/lib/i18n/es.ts";
import type { THEMES } from "../src/lib/reader/style.ts";
import { comeFromPdf } from "../tests/original.ts";

type Theme = (typeof THEMES)[number];
const CATALOGS = { en, es } as const;
type Language = keyof typeof CATALOGS;

interface Look {
  readonly width: number;
  readonly theme: Theme;
  readonly language: Language;
}

interface Screen {
  readonly name: string;
  /** Options of the fixtures. */
  readonly options: Readonly<Record<string, string>>;
  readonly prepare?: (page: Page, texts: Catalog) => Promise<void>;
}

/** A phone, a tablet and a window of a computer. Each theme and language is in several pictures. */
const LOOKS: readonly Look[] = [
  { width: 360, theme: "light", language: "en" },
  { width: 360, theme: "dark", language: "es" },
  { width: 800, theme: "sepia", language: "es" },
  { width: 1280, theme: "light", language: "es" },
  { width: 1280, theme: "dark", language: "en" },
];
const HEIGHT = 800;

const READING = { open: "alice", place: "alice:1:2000" };

function openPanel(panel: TextKey) {
  return async (page: Page, texts: Catalog): Promise<void> => {
    await page.getByRole("button", { name: texts[panel], exact: true }).click();
  };
}

/** Shows a conversion that does not end, because its page never gets its script. */
async function startConversion(page: Page, texts: Catalog): Promise<void> {
  await page.route("**/converter/converter.js", (route) => route.abort());
  await page.evaluate(() => {
    void window.fixtureBackend.convertFile(
      "Viaje al centro de la Tierra.fb2",
      "fb2",
      new ArrayBuffer(0),
    );
  });
  await expect(page.getByRole("button", { name: texts["converting.stop"] })).toBeVisible();
}

/** Opens a book that came from a PDF file, next to its original. */
async function openOriginal(page: Page, texts: Catalog): Promise<void> {
  await comeFromPdf(page);
  await page.getByRole("button", { name: /Alice/ }).first().click();
  await page.getByRole("button", { name: texts["reader.original"] }).click();
  await expect(page.getByRole("complementary").getByRole("img")).toBeVisible();
}

const SCREENS: readonly Screen[] = [
  { name: "original", options: { books: "alice" }, prepare: openOriginal },
  { name: "library", options: { books: "alice,quiroga,rules" } },
  { name: "library-empty", options: { books: "" } },
  { name: "library-converting", options: { books: "alice" }, prepare: startConversion },
  { name: "library-elsewhere", options: { devices: "paired" } },
  { name: "devices", options: { devices: "paired" }, prepare: openPanel("devices.title") },
  { name: "devices-none", options: {}, prepare: openPanel("devices.title") },
  {
    name: "devices-troubled",
    options: { devices: "troubled" },
    prepare: openPanel("devices.title"),
  },
  {
    name: "devices-inviting",
    options: { devices: "inviting" },
    prepare: openPanel("devices.title"),
  },
  {
    name: "reader-continue",
    options: { ...READING, devices: "paired", further: "2:3000", player: "playing" },
  },
  {
    name: "reader-elsewhere",
    options: { ...READING, devices: "paired", where: "there", player: "playing" },
    prepare: openPanel("music.title"),
  },
  {
    name: "reader-elsewhere-broken",
    options: { ...READING, devices: "paired", where: "broken", player: "playing" },
    prepare: openPanel("music.title"),
  },
  {
    name: "reader-elsewhere-busy",
    options: { ...READING, devices: "paired", where: "busy" },
    prepare: openPanel("music.title"),
  },
  {
    name: "reader-elsewhere-line",
    options: { ...READING, devices: "paired", where: "lost" },
  },
  {
    name: "reader-serving",
    options: { ...READING, devices: "paired", where: "serving", player: "playing" },
    prepare: openPanel("music.title"),
  },
  {
    name: "library-remove",
    options: {},
    async prepare(page, texts) {
      const [remove] = await page
        .getByRole("button", { name: new RegExp(`^${texts["action.remove"]}: `) })
        .all();
      await remove?.click();
    },
  },
  { name: "reader", options: READING },
  {
    name: "reader-quiet",
    options: READING,
    prepare: (page) => page.keyboard.press("PageDown"),
  },
  { name: "reader-scroll", options: { ...READING, flow: "scroll" } },
  { name: "reader-contents", options: READING, prepare: openPanel("reader.contents") },
  {
    name: "reader-search",
    options: READING,
    async prepare(page, texts) {
      await openPanel("reader.search")(page, texts);
      await page.getByRole("searchbox").fill("asi");
      await page.getByRole("searchbox").press("Enter");
      await expect(page.locator("aside li").first()).toBeVisible();
    },
  },
  { name: "reader-appearance", options: READING, prepare: openPanel("reader.appearance") },
  { name: "reader-model", options: { ...READING, analysis: "ask" } },
  {
    name: "reader-music-download",
    options: { ...READING, analysis: "downloading" },
    prepare: openPanel("music.title"),
  },
  {
    name: "reader-music-failed",
    options: { ...READING, analysis: "failed" },
    prepare: openPanel("music.title"),
  },
  { name: "reader-player-line", options: { ...READING, player: "playing", youtube: "ready" } },
  {
    name: "reader-player-return",
    options: { ...READING, player: "playing" },
    async prepare(page, texts) {
      await openPanel("reader.contents")(page, texts);
      await page.locator("aside li button").nth(2).click();
      await page.keyboard.press("Escape");
      await expect(page.getByRole("button", { name: texts["reader.return"] })).toBeVisible();
    },
  },
  {
    name: "reader-player",
    options: { ...READING, player: "playing", youtube: "ready" },
    prepare: openPanel("music.title"),
  },
  {
    name: "reader-player-setup",
    options: { ...READING, player: "no-tracks" },
    async prepare(page, texts) {
      await openPanel("music.title")(page, texts);
      await page.getByRole("button", { name: texts["youtube.setup"] }).click();
      await page.getByRole("radio", { name: "Brave" }).check();
    },
  },
  {
    name: "reader-player-lost",
    options: { ...READING, player: "taken", youtube: "ready" },
    async prepare(page, texts) {
      await openPanel("music.title")(page, texts);
      await page.evaluate(() => {
        window.fixtureBackend.music.choose("alice", {
          field: "lock",
          value: "Quiet rooms/Room one",
        });
      });
    },
  },
  {
    name: "reader-scenes",
    options: { ...READING, place: "alice:2:3000", player: "playing" },
    async prepare(page, texts) {
      await openPanel("music.title")(page, texts);
      await openPanel("scenes.title")(page, texts);
      await expect(page.getByRole("option", { selected: true })).toBeVisible();
    },
  },
  {
    name: "reader-scenes-change",
    options: { ...READING, place: "alice:2:3000" },
    async prepare(page, texts) {
      await openPanel("music.title")(page, texts);
      await openPanel("scenes.title")(page, texts);
      await page.getByRole("option").nth(5).click();
      await openPanel("scenes.change")(page, texts);
      await page.getByRole("button", { name: /^Room two/ }).click();
      await openPanel("scenes.change")(page, texts);
      await expect(page.getByRole("listitem").first()).toBeVisible();
    },
  },
  {
    name: "reader-characters",
    options: { ...READING, place: "alice:2:3000", player: "theme" },
    async prepare(page, texts) {
      await openPanel("music.title")(page, texts);
      await openPanel("characters.title")(page, texts);
      await page.getByRole("region", { name: "Alice", exact: true }).locator("button.row").click();
      await expect(page.getByRole("listitem").first()).toBeVisible();
    },
  },
  {
    name: "reader-characters-change",
    options: { ...READING, place: "alice:2:3000" },
    async prepare(page, texts) {
      await openPanel("music.title")(page, texts);
      await openPanel("characters.title")(page, texts);
      await page.getByRole("region", { name: "Alice", exact: true }).locator("button.row").click();
      await openPanel("characters.choose")(page, texts);
      await expect(page.getByRole("button", { pressed: true })).not.toHaveCount(0);
    },
  },
  {
    name: "music",
    options: {},
    async prepare(page, texts) {
      await openPanel("music.title")(page, texts);
      await page.getByRole("button", { name: /^Lanterns/ }).click();
      await page.getByRole("button", { name: /^Paper Moon/ }).click();
    },
  },
  { name: "music-empty", options: { music: "none" }, prepare: openPanel("music.title") },
  {
    name: "music-working",
    options: { scan: "running", listening: "ask" },
    prepare: openPanel("music.title"),
  },
  {
    name: "music-youtube",
    options: { music: "none", youtube: "silent" },
    async prepare(page, texts) {
      await openPanel("music.title")(page, texts);
      await page.getByRole("button", { name: texts["youtube.setup"] }).click();
    },
  },
  {
    name: "music-youtube-ready",
    options: { youtube: "ready" },
    prepare: openPanel("music.title"),
  },
  {
    name: "music-videos",
    options: { youtube: "ready" },
    async prepare(page, texts) {
      await openPanel("music.title")(page, texts);
      await page.getByRole("button", { name: /^Snow over/ }).click();
      await page
        .getByRole("textbox", { name: texts["videos.paste"] })
        .fill("https://youtu.be/BBBBBBBBBB1 https://youtu.be/BBBBBBBBBB2");
      await page.getByRole("textbox", { name: /BBBBBBBBBB1/ }).fill("Ember road, Mirel Oda");
    },
  },
  {
    name: "music-tags",
    options: {},
    async prepare(page, texts) {
      await openPanel("music.title")(page, texts);
      await page.getByRole("button", { name: /Lanterns.*Soundtrack$/ }).click();
      await page.getByRole("radio", { name: texts["tags.mood.high"] }).check();
      await page.getByRole("checkbox", { name: texts["tags.settings.forest"] }).check();
    },
  },
];

/** The rules of accessibility that the screen breaks. */
async function findBarriers(page: Page): Promise<string[]> {
  // The content policy does not allow a script in the page, so the test calls the library directly.
  await page.evaluate(axe.source);
  return page.evaluate(async () => {
    const { violations } = await (window as unknown as { axe: typeof axe }).axe.run(document, {
      // The pages of a book are not a part of the interface.
      iframes: false,
    });
    return violations.map((rule) => `${rule.id}: ${rule.nodes.map((node) => node.html).join(" ")}`);
  });
}

for (const look of LOOKS) {
  test.describe(`${String(look.width)}-${look.theme}-${look.language}`, () => {
    test.use({
      viewport: { width: look.width, height: HEIGHT },
      locale: look.language,
      hasTouch: look.width < 600,
      isMobile: look.width < 600,
    });
    for (const screen of SCREENS) {
      test(screen.name, async ({ page }) => {
        const options = new URLSearchParams({ ...screen.options, theme: look.theme });
        await page.goto(`/?${options.toString()}`);
        const isReader = screen.name.startsWith("reader");
        await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
        if (isReader) await expect(page.locator("footer .percent")).not.toBeEmpty();
        await screen.prepare?.(page, CATALOGS[look.language]);
        await page.evaluate(async () => {
          await document.fonts.ready;
        });
        // The pages of a book fade in and turn with a short movement.
        await page.waitForTimeout(400);
        await page.screenshot({
          path: `dist-shots/${screen.name}-${String(look.width)}-${look.theme}-${look.language}.png`,
        });
        expect.soft(await findBarriers(page)).toEqual([]);
      });
    }
  });
}
