/** Opens one fixture in the view alone, and gives the tests what they measure. */
import { fixtureBackend, FIXTURES } from "../src/lib/backend/fixtures.ts";
import type { Locator } from "../src/lib/reader/locator.ts";
import { newSession } from "../src/lib/reader/session.ts";
import type { ReadingStyle } from "../src/lib/reader/style.ts";
import { DEFAULT_STYLE } from "../src/lib/reader/style.ts";
import { SectionText } from "../src/lib/reader/text.ts";
import type { Place } from "../src/lib/reader/view.ts";
import { BookView } from "../src/lib/reader/view.ts";
import "../src/lib/styles/tokens.css";
import "../src/lib/styles/base.css";

const COLORS = { text: "#111", surface: "#fff", accent: "#175" };
const container = document.querySelector<HTMLElement>("#pages");
if (!container) throw new Error("The page has no element for the book");
container.style.height = "100vh";

/** What went wrong with a place. */
interface Mistake {
  readonly place: string;
  readonly problem: string;
}

/** What the tests can do. */
export class Harness {
  readonly moves: Place[] = [];
  readonly failures: string[] = [];
  readonly damages: string[] = [];
  #view: BookView | null = null;
  #id = "";

  /**
   * Opens a fixture.
   *
   * @param id - The fixture.
   * @param style - Choices that differ from the normal ones.
   * @param changes - Other content for some files. `null` makes a file fail.
   */
  async open(
    id: string,
    style: Partial<ReadingStyle> = {},
    changes: Readonly<Record<string, string | null>> = {},
  ): Promise<void> {
    this.#view?.close();
    this.#id = id;
    fixtureBackend.changes.clear();
    for (const [path, text] of Object.entries(changes)) fixtureBackend.changes.set(path, text);
    this.#view = await BookView.open(this.#container, {
      backend: fixtureBackend,
      id,
      opened: await fixtureBackend.openBook(id, newSession()),
      style: { ...DEFAULT_STYLE, ...style },
      colors: COLORS,
      events: {
        moved: (place) => this.moves.push(place),
        tapped: () => undefined,
        pressed: () => undefined,
        damaged: (reason) => this.damages.push(String(reason)),
        failed: (reason) => this.failures.push(String(reason)),
      },
    });
  }

  get #container(): HTMLElement {
    if (!container) throw new Error("The page has no element for the book");
    return container;
  }

  /** The view of the open book. */
  get view(): BookView {
    if (!this.#view) throw new Error("No book is open");
    return this.#view;
  }

  /** The document of the section on the screen. */
  get page(): Document {
    // The layout keeps its frame in a closed root, so the view is the only way to it.
    const document = this.view.documents[0];
    if (!document) throw new Error("No section is open");
    return document;
  }

  /** Says whether the character of a place is on the screen, or `null` when the book hides it. */
  isVisible(place: Locator): boolean | null {
    const range = new SectionText(this.page, place.section).range(place.offset);
    const box = Array.from(range?.getClientRects() ?? []).find(
      (rect) => rect.width > 0 && rect.height > 0,
    );
    const frame = this.page.defaultView?.frameElement?.getBoundingClientRect();
    if (!box || !frame) return null;
    const screen = this.#container.getBoundingClientRect();
    const left = frame.left + box.left;
    const top = frame.top + box.top;
    return (
      left >= screen.left - 1 && left < screen.right && top >= screen.top - 1 && top < screen.bottom
    );
  }

  /** The place of the paragraph that starts with a text. */
  placeOf(start: string): Locator {
    for (const [section, { paragraphs }] of (FIXTURES.get(this.#id)?.sections ?? []).entries()) {
      const found = paragraphs.find((paragraph) => paragraph.start.startsWith(start));
      if (found) return { section, offset: found.offset, context: found.context };
    }
    throw new Error(`No paragraph starts with ${start}`);
  }

  /** Waits until the layout has nothing more to do. */
  async settle(): Promise<void> {
    await new Promise((resolve) => setTimeout(resolve, 60));
    await new Promise((resolve) => requestAnimationFrame(resolve));
  }

  /** Goes to every paragraph and back to a locator, also after a change of the size. */
  async checkPlaces(sizes: readonly number[]): Promise<{ checked: number; mistakes: Mistake[] }> {
    const mistakes: Mistake[] = [];
    let checked = 0;
    const sections = FIXTURES.get(this.#id)?.sections ?? [];
    for (const [section, { paragraphs, length }] of sections.entries()) {
      for (const { offset, context, start } of paragraphs) {
        const place = { section, offset, context };
        const report = (problem: string): void => {
          mistakes.push({ place: `${String(section)}:${String(offset)} ${start}`, problem });
        };
        await this.view.goTo(place);
        const text = new SectionText(this.page, section);
        if (text.length !== length) report(`length ${String(text.length)}, not ${String(length)}`);
        if (text.locator(offset).context !== context) report("other context");
        if (JSON.stringify(this.view.place?.start) !== JSON.stringify(place)) report("other place");
        if (this.isVisible(place) === false) report("not on the screen");
        checked += 1;
      }
    }
    // A change of the layout is slow, so it checks one paragraph of each part of the book.
    for (const [section, { paragraphs }] of sections.entries()) {
      const middle = paragraphs[Math.floor(paragraphs.length / 2)];
      if (!middle) continue;
      const place = { section, offset: middle.offset, context: middle.context };
      await this.view.goTo(place);
      const moves = this.moves.length;
      for (const size of sizes) {
        this.view.setStyle({ ...DEFAULT_STYLE, size }, COLORS);
        await this.settle();
        if (this.isVisible(place) === false) {
          mistakes.push({ place: middle.start, problem: `lost at the size ${String(size)}` });
        }
      }
      if (this.moves.length !== moves) {
        mistakes.push({ place: middle.start, problem: "a new layout counted as a movement" });
      }
    }
    return { checked, mistakes };
  }
}

declare global {
  interface Window {
    harness: Harness;
    fixtureBackend: typeof fixtureBackend;
  }
}

window.harness = new Harness();
window.fixtureBackend = fixtureBackend;
