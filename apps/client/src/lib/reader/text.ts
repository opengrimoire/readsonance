import type { Locator } from "./locator.ts";
import { contextAt, findContext, isCounted } from "./locator.ts";

/** Elements whose text never counts. Rust skips the same ones. */
const SKIPPED = new Set(["script", "style", "template", "rt", "rp", "title"]);

/** The text of a section on the screen, with the place of each character. */
export class SectionText {
  readonly #section: number;
  readonly #document: Document;
  readonly #nodes: Text[] = [];
  /** Counted characters before each node. */
  readonly #starts: number[] = [];
  readonly #codes: Uint32Array;

  /**
   * Reads the text of a section.
   *
   * @param document - The document of the section.
   * @param section - Its index in the reading order.
   */
  constructor(document: Document, section: number) {
    this.#section = section;
    this.#document = document;
    const codes: number[] = [];
    const body = document.querySelector("body");
    if (body) this.#read(body, codes);
    this.#codes = Uint32Array.from(codes);
  }

  /** Number of counted characters. */
  get length(): number {
    return this.#codes.length;
  }

  /**
   * Gives the locator of an offset. An offset after the end becomes the end.
   *
   * @param offset - Counted characters before the place.
   */
  locator(offset: number): Locator {
    const place = Math.min(Math.max(0, offset), this.length);
    return { section: this.#section, offset: place, context: contextAt(this.#codes, place) };
  }

  /**
   * Finds the offset of a locator of this section.
   *
   * @param locator - The locator.
   * @returns The offset, or `null` when the text around it is not in this section.
   */
  find(locator: Locator): number | null {
    return findContext(this.#codes, locator.context, locator.offset);
  }

  /**
   * Counts the characters before a point of the document.
   *
   * @param node - The node of the point.
   * @param index - The index inside the node, as in a `Range`.
   */
  offsetAt(node: Node, index: number): number {
    const point = this.#document.createRange();
    point.setStart(node, index);
    let low = 0;
    let high = this.#nodes.length;
    while (low < high) {
      const middle = (low + high) >> 1;
      const text = this.#nodes[middle];
      if (text && point.comparePoint(text, 0) < 0) low = middle + 1;
      else high = middle;
    }
    // The point can be inside the last node that starts before it, or at its start.
    const before = this.#nodes[low] === node ? low : low - 1;
    const text = this.#nodes[before];
    const start = this.#starts[before];
    if (!text || start === undefined) return 0;
    const end = text === node ? index : text.data.length;
    return start + countIn(text.data, end);
  }

  /**
   * Gives the part of the document that holds some characters.
   *
   * @param offset - Counted characters before the part.
   * @param count - How many counted characters it has.
   * @returns The range, or `null` when the section has no text.
   */
  range(offset: number, count = 1): Range | null {
    if (this.length === 0) return null;
    const first = Math.min(Math.max(0, offset), this.length - 1);
    const last = Math.min(first + Math.max(1, count), this.length) - 1;
    const start = this.#character(first);
    const end = this.#character(last);
    if (!start || !end) return null;
    const range = this.#document.createRange();
    range.setStart(start.node, start.index);
    range.setEnd(end.node, end.index + end.size);
    return range;
  }

  /**
   * Gives the first character that the screen can show from an offset on. A style can hide a text.
   *
   * @param offset - Counted characters before the place.
   */
  shownFrom(offset: number): Range | null {
    const isShown = (range: Range | null): boolean =>
      Array.from(range?.getClientRects() ?? []).some((box) => box.width > 0 && box.height > 0);
    const first = this.range(offset);
    if (isShown(first)) return first;
    for (const start of this.#starts) {
      const next = start > offset ? this.range(start) : null;
      if (isShown(next)) return next;
    }
    return first;
  }

  #read(parent: Element, codes: number[]): void {
    for (let node = parent.firstChild; node; node = node.nextSibling) {
      if (node.nodeType === Node.TEXT_NODE || node.nodeType === Node.CDATA_SECTION_NODE) {
        const text = node as Text;
        const start = codes.length;
        for (const character of text.data) {
          const code = character.codePointAt(0) ?? 0;
          if (isCounted(code)) codes.push(code);
        }
        if (codes.length > start) {
          this.#nodes.push(text);
          this.#starts.push(start);
        }
      } else if (node.nodeType === Node.ELEMENT_NODE) {
        const element = node as Element;
        if (!SKIPPED.has(element.localName)) this.#read(element, codes);
      }
    }
  }

  /** Finds one counted character: its node, its index and its size in UTF-16 units. */
  #character(offset: number): { node: Text; index: number; size: number } | null {
    let low = 0;
    let high = this.#starts.length;
    while (low < high) {
      const middle = (low + high) >> 1;
      if ((this.#starts[middle] ?? 0) <= offset) low = middle + 1;
      else high = middle;
    }
    const node = this.#nodes[low - 1];
    let left = offset - (this.#starts[low - 1] ?? 0);
    if (!node) return null;
    let index = 0;
    for (const character of node.data) {
      if (isCounted(character.codePointAt(0) ?? 0)) {
        if (left === 0) return { node, index, size: character.length };
        left -= 1;
      }
      index += character.length;
    }
    return null;
  }
}

function countIn(text: string, end: number): number {
  let count = 0;
  let index = 0;
  for (const character of text) {
    if (index >= end) break;
    if (isCounted(character.codePointAt(0) ?? 0)) count += 1;
    index += character.length;
  }
  return count;
}
