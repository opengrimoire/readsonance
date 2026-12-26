import { makeFB2 } from "../vendor/foliate-js/fb2.js";
import type { SourceBook, SourceEntry } from "./book.ts";
import { oneLine } from "./text.ts";
import { readAddress } from "./files.ts";
import { ConversionError } from "./protocol.ts";

/** An `&` that is not the start of a name or a number. */
const LOOSE_AND = /&(?!#\d+;|#x[\da-f]+;|\w+;)/gi;
/** The names that XML knows without a list. */
const NAMED = /&(?!(?:amp|lt|gt|quot|apos);)(\w+);/g;
// eslint-disable-next-line no-control-regex -- These characters are what it looks for.
const CONTROLS = /[\0-\x08\x0b\x0c\x0e-\x1f]/g;

function decode(content: ArrayBuffer): string {
  const start = new Uint8Array(content.slice(0, 200));
  // The mark of the encoding, or the first `<` when there is no mark.
  const isLittle = start[0] === 0xff || (start[0] === 0x3c && start[1] === 0);
  const isBig = start[0] === 0xfe || (start[0] === 0 && start[1] === 0x3c);
  const mark = isLittle ? "utf-16le" : isBig ? "utf-16be" : null;
  const declared = /^[^>]*\bencoding\s*=\s*["']([\w.-]+)["']/.exec(
    String.fromCharCode(...start),
  )?.[1];
  try {
    return new TextDecoder(mark ?? declared ?? "utf-8").decode(content);
  } catch (reason) {
    throw new ConversionError("damaged", String(reason));
  }
}

function parse(text: string): Document | null {
  const page = new DOMParser().parseFromString(text, "application/xml");
  return page.querySelector("parsererror") ? null : page;
}

/** Gives an element another name. */
function rename(element: Element, name: string): Element {
  const other = element.ownerDocument.createElementNS(element.namespaceURI, name);
  if (element.id) other.id = element.id;
  other.append(...element.childNodes);
  element.replaceWith(other);
  return other;
}

/** Writes the titles of poems and the notes of sections in a way that the parser does not lose. */
function withKnownNames(text: string, page: Document): string {
  const titles = page.querySelectorAll("poem > title");
  const notes = page.querySelectorAll("section > annotation");
  if (titles.length + notes.length === 0) return text;
  for (const title of titles) {
    const lines = Array.from(title.children).filter(({ localName }) => localName === "p");
    title.replaceWith(...lines.map((line) => rename(line, "subtitle")));
  }
  for (const note of notes) rename(note, "cite");
  return new XMLSerializer().serializeToString(page);
}

/** The character of a name of HTML, which many files use without a right to it. */
function character(name: string): string {
  const page = new DOMParser().parseFromString(`&${name};`, "text/html");
  return page.body.textContent.replaceAll("&", "&amp;").replaceAll("<", "&lt;");
}

/** The text as XML in Unicode. It repairs the mistakes that are frequent and have one answer. */
function readXml(content: ArrayBuffer): string {
  const text = decode(content).replace(/^\s*<\?xml[^>]*\?>/, "");
  const page = parse(text);
  if (page) return withKnownNames(text, page);
  const repaired = text
    .replace(CONTROLS, "")
    .replace(LOOSE_AND, "&amp;")
    .replace(NAMED, (_, name: string) => character(name));
  const other = parse(repaired);
  if (other) return withKnownNames(repaired, other);
  throw new ConversionError("damaged", "the file is not valid XML");
}

/** The notes come as a body inside another one. The inner one has the class for the style. */
function withOneBody(page: Document): Document {
  const inner = page.querySelector("body body");
  if (inner) page.querySelector("body")?.replaceWith(inner);
  return page;
}

/**
 * Opens an FB2 file.
 *
 * @param content - The XML.
 */
export async function openFb2(content: ArrayBuffer): Promise<SourceBook> {
  const text = readXml(content);
  const book = await makeFB2(new Blob([text]));
  const { title, author, language } = book.metadata;
  const toEntry = ({ label, href, subitems }: (typeof book.toc)[number]): SourceEntry => ({
    label,
    // The links of the text are `#id`, and only the contents have the number of a section.
    href,
    children: subitems?.map(toEntry) ?? [],
  });
  return {
    title: oneLine(title),
    authors: author.map(({ name }) => name).filter((name) => name !== ""),
    language: oneLine(language),
    contents: book.toc.map(toEntry),
    sections: book.sections.map((section) => ({
      read: () => Promise.resolve(withOneBody(section.createDocument())),
      aside: section.linear === "no",
    })),
    cover: () => {
      const page = new DOMParser().parseFromString(text, "application/xml");
      const id = page
        .querySelector("coverpage image")
        ?.getAttributeNS("http://www.w3.org/1999/xlink", "href")
        ?.replace(/^#/, "");
      const binary = [...page.getElementsByTagName("binary")].find((element) => element.id === id);
      return binary ? readAddress(`data:;base64,${binary.textContent}`) : Promise.resolve(null);
    },
    locate: (href) => {
      if (!/^\d+$|^\d*#/.test(href)) return Promise.resolve(null);
      const { index, anchor } = book.resolveHref(href);
      return Promise.resolve(
        index === undefined || !(index in book.sections) ? null : { index, find: anchor },
      );
    },
  };
}
