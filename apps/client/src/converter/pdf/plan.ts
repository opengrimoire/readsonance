/** Decides how the text of a PDF file becomes the sections and the contents of a book. */
import type { OutlineEntry } from "../protocol.ts";
import { oneLine } from "../text.ts";
import type { Block, Flow } from "./blocks.ts";
import { plainText } from "./blocks.ts";

/** A new section starts at a title only after this many letters, about three pages. */
const LEAST_SECTION = 5_000;
/** A section with more letters than this ends at the next paragraph. */
const MOST_SECTION = 100_000;
/** How deep the titles in the contents are, when the file has no contents of its own. */
const DEEPEST_TITLE = 3;
/** The most entries of the contents. Rust has the same limit. */
const MOST_ENTRIES = 10_000;
/** A shorter title can be a part of many others by accident. */
const LEAST_TITLE = 4;

/** An entry of the contents of the file. */
export interface Bookmark {
  readonly title: string;
  /** How deep it is, from 0. */
  readonly depth: number;
  /** The page, from 0. */
  readonly page: number;
}

/** A document of the new book. */
export interface Section {
  readonly name: string;
  readonly blocks: readonly Block[];
}

/** The parts of the new book. */
export interface Plan {
  readonly sections: readonly Section[];
  readonly contents: readonly OutlineEntry[];
  /** The IDs of the titles that the contents name. */
  readonly ids: ReadonlyMap<Block, string>;
}

/** @param page - A page of the original, from 0. @returns The ID of the place where it starts. */
export function pageId(page: number): string {
  return `p-${String(page + 1)}`;
}

/** The place of an entry: a block, and an ID inside it. */
interface Place {
  readonly block: number;
  readonly id: string;
}

interface Entry extends Place {
  readonly title: string;
  readonly depth: number;
}

/** Where the pages and the titles are. */
class Places {
  /** The first block with something of each page. */
  readonly #starts = new Map<number, number>();
  readonly #titles = new Map<number, { block: number; text: string }[]>();
  readonly #last: number;

  constructor(blocks: readonly Block[]) {
    let page = 0;
    for (const [index, block] of blocks.entries()) {
      const pages =
        "content" in block
          ? block.content.flatMap((part) => (part.kind === "page" ? [part.page] : []))
          : [block.page];
      for (const start of pages) if (!this.#starts.has(start)) this.#starts.set(start, index);
      page = pages[0] ?? page;
      if (block.kind === "heading") {
        const title = { block: index, text: lettersOnly(plainText(block.content)) };
        this.#titles.set(page, [...(this.#titles.get(page) ?? []), title]);
      }
      page = pages.at(-1) ?? page;
    }
    this.#last = Math.max(-1, ...this.#starts.keys());
  }

  /** The place of a bookmark: its title in the text, or the start of the page. */
  find({ title, page }: Bookmark): Place | null {
    const wanted = lettersOnly(title);
    const titles = this.#titles.get(page) ?? [];
    const found =
      titles.find(({ text }) => text === wanted) ??
      titles.find(
        ({ text }) =>
          Math.min(text.length, wanted.length) >= LEAST_TITLE &&
          (text.includes(wanted) || wanted.includes(text)),
      );
    if (found) return { block: found.block, id: titleId(found.block) };
    // A page without anything to see has no place of its own.
    for (let next = page; next <= this.#last; next += 1) {
      const block = this.#starts.get(next);
      if (block !== undefined) return { block, id: pageId(next) };
    }
    return null;
  }
}

function lettersOnly(text: string): string {
  return text
    .normalize("NFKD")
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]/gu, "");
}

function titleId(block: number): string {
  return `t-${String(block + 1)}`;
}

function entriesOf(blocks: readonly Block[], bookmarks: readonly Bookmark[]): Entry[] {
  const places = new Places(blocks);
  const entries = bookmarks.slice(0, MOST_ENTRIES).flatMap((bookmark): Entry[] => {
    const title = oneLine(bookmark.title);
    const place = title && places.find(bookmark);
    return place ? [{ title, depth: bookmark.depth, ...place }] : [];
  });
  if (entries.length > 0) return entries;
  const titles = blocks.flatMap((block, index): Entry[] => {
    if (block.kind !== "heading" || block.level > DEEPEST_TITLE) return [];
    const title = oneLine(plainText(block.content));
    return title ? [{ title, depth: block.level - 1, block: index, id: titleId(index) }] : [];
  });
  return titles.slice(0, MOST_ENTRIES);
}

/** The first depth with several entries, because many files have the name of the book over them. */
function mainDepth(entries: readonly Entry[]): number {
  const depths = [...new Set(entries.map(({ depth }) => depth))].sort((a, b) => a - b);
  return depths.find((depth) => entries.filter((entry) => entry.depth === depth).length > 1) ?? 0;
}

/** Whether a section can start here without a cut in a paragraph. */
function isStart(block: Block): boolean {
  return block.kind !== "paragraph" || block.content[0]?.kind === "page";
}

function toSections(blocks: readonly Block[], entries: readonly Entry[]): Section[] {
  const depth = mainDepth(entries);
  const starts = new Set(entries.filter((entry) => entry.depth <= depth).map(({ block }) => block));
  const sections: Block[][] = [];
  let letters = 0;
  let isAlone = true;
  for (const [index, block] of blocks.entries()) {
    const isWhole = block.kind === "whole-page";
    const isChapter = starts.has(index) && isStart(block) && letters >= LEAST_SECTION;
    const open = sections.at(-1);
    if (!open || isAlone || isWhole || isChapter || letters > MOST_SECTION) {
      sections.push([block]);
      letters = 0;
    } else open.push(block);
    isAlone = isWhole;
    if ("content" in block) letters += plainText(block.content).length;
  }
  return sections.map((inside, index) => ({
    name: `page-${String(index + 1).padStart(4, "0")}.xhtml`,
    blocks: inside,
  }));
}

/**
 * Plans a book.
 *
 * @param flow - The text in its reading order.
 * @param bookmarks - The contents of the file. Without them, the titles of the text are the contents.
 * @returns The sections, the contents and the IDs that the contents need.
 */
export function planBook({ blocks }: Flow, bookmarks: readonly Bookmark[]): Plan {
  const entries = entriesOf(blocks, bookmarks);
  const sections = toSections(blocks, entries);
  const names = new Map(sections.flatMap(({ name, blocks: all }) => all.map((one) => [one, name])));
  const ids = new Map<Block, string>();
  const contents = entries.flatMap(({ title, depth, block: index, id }): OutlineEntry[] => {
    const block = blocks[index];
    const name = block && names.get(block);
    if (!name) return [];
    if (id === titleId(index)) ids.set(block, id);
    return [{ title, depth, target: `${name}#${id}` }];
  });
  return { sections, contents, ids };
}
