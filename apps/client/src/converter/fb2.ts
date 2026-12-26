import { makeFB2 } from "../vendor/foliate-js/fb2.js";
import type { SourceBook, SourceEntry } from "./book.ts";
import { oneLine } from "./book.ts";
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
  const mark = start[0] === 0xff ? "utf-16le" : start[0] === 0xfe ? "utf-16be" : null;
  const declared = /^[^>]*\bencoding\s*=\s*["']([\w.-]+)["']/.exec(
    String.fromCharCode(...start),
  )?.[1];
  try {
    return new TextDecoder(mark ?? declared ?? "utf-8").decode(content);
  } catch (reason) {
    throw new ConversionError("damaged", String(reason));
  }
}

function isXml(text: string): boolean {
  const page = new DOMParser().parseFromString(text, "application/xml");
  return page.querySelector("parsererror") === null;
}

/** The character of a name of HTML, which many files use without a right to it. */
function character(name: string): string {
  const page = new DOMParser().parseFromString(`&${name};`, "text/html");
  return page.body.textContent.replaceAll("&", "&amp;").replaceAll("<", "&lt;");
}

/** The text as XML in Unicode. It repairs the mistakes that are frequent and have one answer. */
function readXml(content: ArrayBuffer): string {
  const text = decode(content).replace(/^\s*<\?xml[^>]*\?>/, "");
  if (isXml(text)) return text;
  const repaired = text
    .replace(CONTROLS, "")
    .replace(LOOSE_AND, "&amp;")
    .replace(NAMED, (_, name: string) => character(name));
  if (isXml(repaired)) return repaired;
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
