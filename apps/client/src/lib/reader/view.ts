import { lastPage, pageOf } from "../../converter/pdf/marks.ts";
import type { EPUB } from "../../vendor/foliate-js/epub.js";
import { FixedLayout } from "../../vendor/foliate-js/fixed-layout.js";
import type { RelocateDetail, Target } from "../../vendor/foliate-js/paginator.js";
import { Paginator } from "../../vendor/foliate-js/paginator.js";
import type { Backend, OpenedBook } from "../backend/types.ts";
import type { Locator } from "./locator.ts";
import { SectionMap } from "./section-map.ts";
import { loadBook } from "./source.ts";
import type { PageColors, ReadingStyle } from "./style.ts";
import { lineWidth, pageStyles } from "./style.ts";
import { SectionText } from "./text.ts";

/** Space above and below the text, in pixels. */
const VERTICAL_MARGIN = 44;
/** Space at the sides and between two columns, in parts of the width. */
const SIDE_GAP = "7%";
/** The part of the width, at each side, where a tap turns the page. */
const TURN_ZONE = 0.3;
/** Time without a new turn after one with the wheel, in milliseconds. */
const WHEEL_PAUSE = 250;
/** How far an arrow key moves the text when it scrolls, in pixels. */
const LINE_STEP = 64;
/** The layout counts the text as complete this near to its end, in pixels. */
const SCROLL_END = 2;

/** What a person sees now. */
export interface Place {
  /** The first text on the screen. */
  readonly start: Locator;
  /** The offset after the last text on the screen, in the same section. */
  readonly end: number;
  /** Whether the person jumped here, instead of reading on. */
  readonly jump: boolean;
}

/** What the view tells the screen around it. */
export interface ViewEvents {
  /** The person moved. A new layout is not a movement. */
  readonly moved: (place: Place) => void;
  /** The person touched the middle of the page. */
  readonly tapped: () => void;
  /** The person pressed a key while the page had the focus. */
  readonly pressed: (event: KeyboardEvent) => void;
  /** A part of the book does not appear, because its file is damaged or missing. */
  readonly damaged: (reason: unknown) => void;
  /** Something failed after the book opened. */
  readonly failed: (reason: unknown) => void;
}

/** What a view needs to show a book. */
export interface ViewOptions {
  readonly backend: Backend;
  readonly id: string;
  readonly opened: OpenedBook;
  readonly style: ReadingStyle;
  readonly colors: PageColors;
  readonly events: ViewEvents;
}

/** A part of a section that stays marked. */
interface Mark {
  readonly start: Locator;
  readonly length: number;
}

/** Shows the pages of one book. All places that go in and out are locators. */
export class BookView {
  readonly #options: ViewOptions;
  readonly #book: EPUB;
  readonly #sections: SectionMap;
  readonly #layout: Paginator | FixedLayout;
  readonly #texts = new WeakMap<Document, SectionText>();
  /** Where the last jump goes, until the page shows it. */
  #target: Locator | null = null;
  #place: Place | null = null;
  /** The page on the screen. */
  #page: Pick<RelocateDetail, "index" | "fraction"> | null = null;
  #mark: Mark | null = null;
  #lastWheel = 0;

  private constructor(options: ViewOptions, book: EPUB) {
    this.#options = options;
    this.#book = book;
    this.#sections = new SectionMap(
      options.opened.sections.map((section) => section.path),
      book.sections,
    );
    this.#layout = book.rendition?.layout === "pre-paginated" ? new FixedLayout() : new Paginator();
    this.#layout.style.cssText = "display: block; width: 100%; height: 100%";
    this.#layout.addEventListener("load", (event) => {
      const { doc, index } = (event as CustomEvent<{ doc: Document; index: number }>).detail;
      this.#prepare(doc, index);
    });
    this.#layout.addEventListener("relocate", (event) => {
      this.#relocated((event as CustomEvent<RelocateDetail>).detail);
    });
  }

  /**
   * Opens a book and shows its last place, or its start.
   *
   * @param container - The element that holds the pages.
   * @param options - The book and how to show it.
   */
  static async open(container: Element, options: ViewOptions): Promise<BookView> {
    const { backend, id, opened, events } = options;
    const book = await loadBook(backend, id, opened, events.damaged);
    const view = new BookView(options, book);
    try {
      container.replaceChildren(view.#layout);
      view.#layout.open(book);
      view.setStyle(options.style, options.colors);
      await view.goTo(opened.place ?? { section: 0, offset: 0, context: 0 });
    } catch (reason) {
      view.close();
      throw reason;
    }
    return view;
  }

  /** What the person sees now, or `null` before the first page. */
  get place(): Place | null {
    return this.#place;
  }

  /** The documents on the screen. A fixed layout can have two. */
  get documents(): readonly Document[] {
    return this.#layout.getContents().map(({ doc }) => doc);
  }

  /**
   * Changes how the text looks. The person stays on the same text.
   *
   * @param style - The new choices.
   * @param colors - The colors of the theme.
   */
  setStyle(style: ReadingStyle, colors: PageColors): void {
    const layout = this.#layout;
    if (layout instanceof FixedLayout) return;
    layout.setStyles(pageStyles(style, colors));
    layout.setAttribute("margin", `${String(VERTICAL_MARGIN)}px`);
    layout.setAttribute("gap", SIDE_GAP);
    layout.setAttribute("max-inline-size", `${String(lineWidth(style))}px`);
    layout.setAttribute("flow", style.flow === "scroll" ? "scrolled" : "paginated");
  }

  /** Shows the next page. */
  async next(): Promise<void> {
    await this.#move(1);
  }

  /** Shows the page before. */
  async previous(): Promise<void> {
    await this.#move(-1);
  }

  /**
   * Shows a place of the book.
   *
   * @param locator - The place.
   */
  async goTo(locator: Locator): Promise<void> {
    if (await this.#show(locator)) return;
    const { backend, id } = this.#options;
    const found = await backend.resolvePlace(id, locator);
    if (found) await this.#show(found);
  }

  /**
   * Shows a part of the text and marks it.
   *
   * @param start - Where it starts.
   * @param length - Its counted characters.
   */
  async goToMark(start: Locator, length: number): Promise<void> {
    this.#mark = { start, length };
    await this.goTo(start);
    this.#paintMark();
  }

  /** Removes the mark of {@link goToMark}. */
  clearMark(): void {
    this.#mark = null;
    this.#paintMark();
  }

  /**
   * Finds the page of the original where the first text on the screen is.
   *
   * @returns Its number, from 0, or `null` when the book does not say it.
   */
  async originalPage(): Promise<number | null> {
    const start = this.#place?.start;
    if (!start) return null;
    for (const { doc, index } of this.#layout.getContents()) {
      if (this.#sections.toLocator(index) !== start.section) continue;
      const text = this.#text(doc, index);
      const pages = Array.from(doc.querySelectorAll("[id^='p-']"))
        .filter((element) => text.offsetAt(element, 0) <= start.offset)
        .map((element) => pageOf(element.id))
        .filter((page) => page !== null);
      const last = pages.at(-1);
      if (last !== undefined) return last;
    }
    // The page started in a section before.
    const { backend, id, opened } = this.#options;
    for (const { path } of opened.sections.slice(0, start.section).reverse()) {
      const page = lastPage((await backend.readText(id, path)) ?? "");
      if (page !== null) return page;
    }
    return null;
  }

  /** Removes the pages and frees the files of the book. */
  close(): void {
    this.#layout.destroy();
    this.#layout.remove();
    this.#book.destroy();
  }

  /** Moves by a page, or by a distance when the text scrolls. */
  async #move(direction: 1 | -1, distance?: number): Promise<void> {
    if (this.#isAtEdge(direction)) return;
    await (direction > 0 ? this.#layout.next(distance) : this.#layout.prev(distance));
  }

  /**
   * Whether a text that scrolls has nothing more on one side. The layout would look for a section
   * that does not exist, and would not move again.
   */
  #isAtEdge(direction: 1 | -1): boolean {
    const layout = this.#layout;
    if (layout instanceof FixedLayout || !layout.scrolled) return false;
    const { start, end, viewSize } = layout;
    if (direction > 0 ? viewSize - end > SCROLL_END : start > 0) return false;
    const index = layout.getContents()[0]?.index;
    if (index === undefined) return true;
    const { sections } = this.#book;
    const others = direction > 0 ? sections.slice(index + 1) : sections.slice(0, index);
    return !others.some((section) => section.linear !== "no");
  }

  /** Moves to a place. Says whether the text around it is really there. */
  async #show(locator: Locator): Promise<boolean> {
    const index = this.#sections.toLayout(locator.section) ?? 0;
    // Zero is the context of a place that never had one, such as the start of a new book.
    let isExact = locator.context === 0;
    // A layout with pages sets the target below, because it ignores a jump during another movement.
    if (this.#layout instanceof FixedLayout) this.#target = locator;
    await this.#jump({
      index,
      anchor: (document) => {
        const text = this.#text(document, index);
        const offset = isExact ? locator.offset : text.find(locator);
        isExact ||= offset !== null;
        const place = offset ?? locator.offset;
        this.#target = text.locator(place);
        // The start of a section can have a picture before its first text.
        return place === 0 ? 0 : text.shownFrom(place);
      },
    });
    return isExact;
  }

  #text(document: Document, index: number): SectionText {
    let text = this.#texts.get(document);
    if (!text) {
      text = new SectionText(document, this.#sections.toLocator(index) ?? 0);
      this.#texts.set(document, text);
    }
    return text;
  }

  #relocated(detail: RelocateDetail): void {
    const page = { index: detail.index, fraction: detail.fraction };
    const wasShown = page.index === this.#page?.index && page.fraction === this.#page.fraction;
    this.#page = page;
    // A new size or style shows the same place again.
    if (detail.reason === "anchor") return;
    // The layout aligns the page after each touch, also when the finger did not move it.
    if (detail.reason === "snap" && wasShown) return;
    // Between two sections, the layout stops for a moment on an empty page before or after the text.
    if (detail.size !== undefined && (detail.fraction < 0 || detail.fraction >= 1)) return;
    const section = this.#sections.toLocator(detail.index);
    if (section === undefined) return;
    const target = this.#target;
    this.#target = null;
    let start: Locator = target ?? { section, offset: 0, context: 0 };
    let end = this.#options.opened.sections[section]?.length ?? 0;
    const { range } = detail;
    const document = range?.startContainer.ownerDocument;
    if (range && document) {
      const text = this.#text(document, detail.index);
      start = target ?? text.locator(text.offsetAt(range.startContainer, range.startOffset));
      end = text.offsetAt(range.endContainer, range.endOffset);
    }
    this.#place = { start, end: Math.max(end, start.offset), jump: target !== null };
    this.#options.events.moved(this.#place);
  }

  /** Prepares a section that has just loaded. */
  #prepare(document: Document, index: number): void {
    const text = this.#text(document, index);
    const section = this.#sections.toLocator(index);
    const expected = section === undefined ? null : this.#options.opened.sections[section];
    if (expected && expected.length !== text.length) {
      // The hash of the context still finds the places, but this is a mistake to correct.
      console.warn(
        `The section ${String(index)} has ${String(text.length)} characters and not ${String(expected.length)}.`,
      );
    }
    document.addEventListener("click", (event) => {
      this.#clicked(event, document, index);
    });
    document.addEventListener("auxclick", (event) => {
      // The middle button must not open a window.
      event.preventDefault();
    });
    document.addEventListener("keydown", (event) => {
      this.#options.events.pressed(event);
    });
    document.addEventListener("wheel", (event) => {
      this.#wheeled(event);
    });
    this.#paintMark();
  }

  #clicked(event: MouseEvent, document: Document, index: number): void {
    const element = event.target as Element | null;
    const link = element?.closest("a[href], area[href]");
    if (link) {
      event.preventDefault();
      this.#follow(link, index).catch(this.#options.events.failed);
      return;
    }
    if (document.getSelection()?.type === "Range") return;
    const frame = document.defaultView?.frameElement?.getBoundingClientRect();
    const page = this.#layout.getBoundingClientRect();
    const part = ((frame?.left ?? 0) + event.clientX - page.left) / page.width;
    this.tap(part);
  }

  /**
   * Answers to a touch on the page.
   *
   * @param part - Where it was, from 0 at the left side to 1 at the right side.
   */
  tap(part: number): void {
    const turnsBack = part < TURN_ZONE;
    if (this.#isScrolled || (!turnsBack && part <= 1 - TURN_ZONE)) {
      this.#options.events.tapped();
      return;
    }
    this.turn(turnsBack ? "left" : "right");
  }

  /**
   * Turns to the page at one side. A book that goes from right to left has the next one at the left.
   *
   * @param side - The side of the page.
   */
  turn(side: "left" | "right"): void {
    const isNext = (side === "right") !== (this.#book.dir === "rtl");
    (isNext ? this.next() : this.previous()).catch(this.#options.events.failed);
  }

  /**
   * Moves the text by some lines, when it scrolls.
   *
   * @param lines - How many lines, and up when it is negative.
   * @returns Whether the text scrolls.
   */
  scrollLines(lines: number): boolean {
    if (!this.#isScrolled) return false;
    const distance = Math.abs(lines) * LINE_STEP;
    this.#move(lines > 0 ? 1 : -1, distance).catch(this.#options.events.failed);
    return true;
  }

  get #isScrolled(): boolean {
    return this.#layout.getAttribute("flow") === "scrolled";
  }

  #wheeled(event: WheelEvent): void {
    const now = event.timeStamp;
    if (this.#isScrolled || event.ctrlKey || event.deltaY === 0) return;
    if (now - this.#lastWheel < WHEEL_PAUSE) return;
    this.#lastWheel = now;
    (event.deltaY > 0 ? this.next() : this.previous()).catch(this.#options.events.failed);
  }

  async #follow(link: Element, index: number): Promise<void> {
    const href = link.getAttribute("href");
    const section = this.#book.sections[index];
    if (!href || !section) return;
    if (/^https?:/i.test(href)) {
      await this.#options.backend.openLink(href);
      return;
    }
    if (this.#book.isExternal(href)) return;
    const [path = "", fragment = ""] = section.resolveHref(href).split("#", 2);
    const target = this.#book.sections.findIndex((candidate) => candidate.id === decode(path));
    if (target < 0) return;
    await this.#goToElement(target, decode(fragment));
  }

  async #goToElement(index: number, id: string): Promise<void> {
    const anchor: Target["anchor"] = (document) => {
      const element = id ? document.getElementById(id) : null;
      const text = this.#text(document, index);
      const offset = element ? text.offsetAt(element, 0) : 0;
      this.#target = text.locator(offset);
      return element ?? 0;
    };
    await this.#jump({ index, anchor });
  }

  /** Goes to a place. A later movement must not take its target, also when the jump fails. */
  async #jump(target: Target): Promise<void> {
    try {
      await this.#layout.goTo(target);
    } finally {
      this.#target = null;
    }
  }

  #paintMark(): void {
    const mark = this.#mark;
    for (const { doc, index } of this.#layout.getContents()) {
      const page = doc.defaultView;
      // An older web view has no highlights. The page still shows the place.
      if (!page || !("highlights" in page.CSS)) continue;
      page.CSS.highlights.delete("found");
      if (!mark || this.#sections.toLocator(index) !== mark.start.section) continue;
      const text = this.#text(doc, index);
      const range = text.range(text.find(mark.start) ?? mark.start.offset, mark.length);
      if (range) page.CSS.highlights.set("found", new page.Highlight(range));
    }
  }
}

function decode(part: string): string {
  try {
    return decodeURIComponent(part);
  } catch {
    // A percent sign that is not an escape is part of the name.
    return part;
  }
}
