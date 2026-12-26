import { isPicture, kindOf, readAddress } from "./files.ts";
import type { Output } from "./output.ts";
import type { Outline, OutlineEntry, Warning } from "./protocol.ts";
import { ConversionError } from "./protocol.ts";
import { clean, hasContent, inlinePictures, tidy, toPage } from "./markup.ts";
import { oneLine } from "./text.ts";

/** The place of a link: a section, and the way to an element of it. */
export interface SourcePlace {
  readonly index: number;
  readonly find: (page: Document) => Element | null;
}

/** A document of the original. */
export interface SourceSection {
  read(): Promise<Document>;
  /** Whether it is outside the normal reading, such as notes. */
  readonly aside: boolean;
}

/** An entry of the table of contents of the original. */
export interface SourceEntry {
  readonly label: string;
  /** The address of its place, as the links of the text have it. */
  readonly href: string;
  readonly children: readonly SourceEntry[];
}

/** A book that a parser opened. */
export interface SourceBook {
  readonly title: string | null;
  readonly authors: readonly string[];
  readonly language: string | null;
  readonly sections: readonly SourceSection[];
  readonly contents: readonly SourceEntry[];
  /** Gives the picture of the cover. */
  cover(): Promise<ArrayBuffer | null>;
  /** Finds the place of a link. It gives `null` for a link that goes nowhere. */
  locate(href: string): Promise<SourcePlace | null>;
}

/** What a link outside the book can start with. */
const OUTSIDE = /^(https?|mailto):/i;
/** The most entries of the table of contents. Rust has the same limit. */
const MOST_ENTRIES = 10_000;
const DEEPEST = 8;
const STYLE_ADDRESS = /url\(\s*(?:"([^"]*)"|'([^']*)'|([^"')\s]*))\s*\)/gi;
const STYLE_IMPORT = /@import\b[^;]*;?/gi;
/** How much of the work is to read the original. The rest is to write the pages. */
const READING = 0.3;

/**
 * Lets the page of the app work. The frame can share its thread, and long books take seconds. Later
 * the wait for the app at each part does the same.
 */
function rest(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve));
}

/** Writes a book that a parser opened as the parts of an EPUB. */
class BookWriter {
  readonly #source: SourceBook;
  readonly #output: Output;
  /** The documents, or `null` for the ones with nothing to see. */
  readonly #pages: (Document | null)[] = [];
  /** The names of the parts of the addresses, or `null` for the files that the book cannot have. */
  readonly #files = new Map<string, string | null>();
  readonly #styles = new Map<string, string>();
  readonly #links = new Map<string, string | null>();
  #ids = 0;
  #lost = 0;

  constructor(source: SourceBook, output: Output) {
    this.#source = source;
    this.#output = output;
  }

  async write(): Promise<{ outline: Outline; warnings: Warning[] }> {
    const { sections, title, authors, language } = this.#source;
    for (const [index, section] of sections.entries()) {
      await rest();
      const page = await section.read();
      clean(page);
      this.#lost += inlinePictures(page);
      this.#pages.push(hasContent(page) ? page : null);
      this.#output.progress((READING * (index + 1)) / sections.length);
    }
    if (this.#pages.every((page) => page === null)) {
      throw new ConversionError("damaged", "the book has no text");
    }
    const contents = await this.#contents();
    // All links get their places before a page goes out, because a place can need a new ID.
    for (const page of this.#pages) if (page) await this.#link(page);
    const cover = await this.#cover();
    for (const [index, page] of this.#pages.entries()) {
      if (page) await this.#writePage(index, page);
      // Its content went to the new page, and now the memory is free for the next ones.
      this.#output.progress(READING + ((1 - READING) * (index + 1)) / sections.length);
    }
    return {
      outline: {
        title,
        authors,
        language,
        cover,
        pages: sections.flatMap(({ aside }, index) =>
          this.#pages[index] ? [{ name: pageName(index), aside }] : [],
        ),
        contents,
      },
      warnings: this.#lost > 0 ? [{ kind: "lost-pictures", count: this.#lost }] : [],
    };
  }

  /** The table of contents, or the titles in the text when the original has none. */
  async #contents(): Promise<OutlineEntry[]> {
    const entries: OutlineEntry[] = [];
    const add = async (sources: readonly SourceEntry[], depth: number): Promise<void> => {
      for (const { label, href, children } of sources) {
        if (entries.length >= MOST_ENTRIES) return;
        const title = oneLine(label);
        const target = title && (await this.#target(href));
        if (target) entries.push({ title, depth, target });
        if (depth < DEEPEST) await add(children, target ? depth + 1 : depth);
      }
    };
    await add(this.#source.contents, 0);
    if (entries.length > 0) return entries;
    for (const [index, page] of this.#pages.entries()) {
      for (const heading of page?.querySelectorAll("h1, h2") ?? []) {
        const title = oneLine(heading.textContent);
        if (!title || entries.length >= MOST_ENTRIES) continue;
        const depth = heading.localName === "h1" ? 0 : 1;
        entries.push({ title, depth, target: this.#address(index, heading) });
      }
    }
    return entries;
  }

  /** The address of an element in the new book. */
  #address(index: number, element: Element): string {
    if (!element.id) {
      this.#ids += 1;
      element.id = `place-${String(this.#ids)}`;
    }
    return `${pageName(index)}#${encodeURIComponent(element.id)}`;
  }

  /** The address in the new book of a link of the original. */
  async #target(href: string): Promise<string | null> {
    const known = this.#links.get(href);
    if (known !== undefined) return known;
    const target = await this.#newTarget(href);
    this.#links.set(href, target);
    return target;
  }

  async #newTarget(href: string): Promise<string | null> {
    const place = await this.#source.locate(href);
    if (!place) return null;
    const page = this.#pages[place.index];
    const element = page && place.find(page);
    if (element) return this.#address(place.index, element);
    // A section without anything to see is not in the new book.
    const next = this.#pages.findIndex((other, index) => other && index >= place.index);
    return next < 0 ? null : pageName(next);
  }

  async #link(page: Document): Promise<void> {
    for (const link of page.querySelectorAll("a[href], area[href]")) {
      const href = link.getAttribute("href") ?? "";
      if (OUTSIDE.test(href)) continue;
      const target = await this.#target(href);
      if (target) link.setAttribute("href", target);
      else link.removeAttribute("href");
    }
  }

  async #cover(): Promise<string | null> {
    const content = await this.#source.cover();
    const kind = content && kindOf(content);
    if (!kind || !isPicture(kind)) return null;
    const name = `cover.${kind}`;
    await this.#output.add(name, content);
    return name;
  }

  async #writePage(index: number, page: Document): Promise<void> {
    const styles = new Set<string>();
    for (const element of page.querySelectorAll("style, link[rel~='stylesheet' i]")) {
      const text =
        element.localName === "style"
          ? element.textContent
          : await this.#linkedStyle(element.getAttribute("href") ?? "");
      if (text?.trim()) styles.add(await this.#style(text));
    }
    for (const picture of page.querySelectorAll("img")) {
      const name = await this.#file(picture.getAttribute("src") ?? "", isPicture);
      if (name) picture.setAttribute("src", name);
      else {
        picture.remove();
        this.#lost += 1;
      }
    }
    tidy(page);
    await this.#output.add(pageName(index), toPage(page, [...styles], this.#source));
  }

  async #linkedStyle(address: string): Promise<string | null> {
    const content = await readAddress(address);
    return content && new TextDecoder().decode(content);
  }

  /** Adds a style once, with its fonts and pictures. */
  async #style(text: string): Promise<string> {
    const known = this.#styles.get(text);
    if (known) return known;
    const name = `style-${String(this.#styles.size + 1)}.css`;
    this.#styles.set(text, name);
    const files = new Map<string, string>();
    const own = text.replace(STYLE_IMPORT, "");
    for (const [, double, single, bare] of own.matchAll(STYLE_ADDRESS)) {
      const address = double ?? single ?? bare;
      const file = address && (await this.#file(address, () => true));
      if (file) files.set(address, file);
    }
    await this.#output.add(
      name,
      own.replace(STYLE_ADDRESS, (_, double?: string, single?: string, bare?: string) => {
        return `url("${files.get(double ?? single ?? bare ?? "") ?? "about:blank"}")`;
      }),
    );
    return name;
  }

  /** Adds the file of an address once. */
  async #file(address: string, isWanted: (kind: string) => boolean): Promise<string | null> {
    const known = this.#files.get(address);
    if (known !== undefined) return known;
    const content = await readAddress(address);
    const kind = content && kindOf(content);
    const name = kind && isWanted(kind) ? `file-${String(this.#files.size + 1)}.${kind}` : null;
    this.#files.set(address, name);
    if (name && content) await this.#output.add(name, content);
    return name;
  }
}

function pageName(index: number): string {
  return `page-${String(index + 1).padStart(4, "0")}.xhtml`;
}

/**
 * Writes a book that a parser opened.
 *
 * @param source - The original.
 * @param output - Where its pages, styles, pictures and fonts go.
 * @returns What the app must know about the whole book.
 */
export function writeBook(
  source: SourceBook,
  output: Output,
): Promise<{ outline: Outline; warnings: Warning[] }> {
  return new BookWriter(source, output).write();
}
