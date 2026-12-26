import { unzlibSync } from "../vendor/foliate-js/vendor/fflate.js";
import { MOBI } from "../vendor/foliate-js/mobi.js";
import type { SourceBook, SourceEntry } from "./book.ts";
import { oneLine } from "./text.ts";
import { readAddress } from "./files.ts";
import { ConversionError } from "./protocol.ts";

type Entry = NonNullable<Awaited<ReturnType<MOBI["open"]>>["toc"]>[number];

/** The sizes that the old format writes as attributes of a paragraph. */
const SIZE = /^-?\d{1,4}(?:\.\d{1,4})?(?:em|pt|px|%)?$/;
/** Links inside the book, in the old format and in the new one. */
const INSIDE = /^(?:filepos:\d+|kindle:pos:fid:\w+:off:\w+)/;

/** Writes the indent and the space above of the old format as a style, because HTML has no such attributes. */
function styleSpaces(page: Document): void {
  for (const [attribute, property] of [
    ["width", "text-indent"],
    ["height", "margin-top"],
  ] as const) {
    for (const element of page.querySelectorAll(
      `:is(p, div, blockquote, h1, h2, h3, h4)[${attribute}]`,
    )) {
      const size = element.getAttribute(attribute)?.trim() ?? "";
      element.removeAttribute(attribute);
      if (!SIZE.test(size)) continue;
      const unit = /\d$/.test(size) ? "px" : "";
      const style = element.getAttribute("style");
      element.setAttribute("style", `${style ? `${style};` : ""}${property}:${size}${unit}`);
    }
  }
}

async function readPage(address: string): Promise<Document> {
  const content = await readAddress(address);
  if (!content) throw new ConversionError("internal", "a section has no content");
  const text = new TextDecoder().decode(content);
  const page = new DOMParser().parseFromString(text, "application/xhtml+xml");
  const isStrict = !page.querySelector("parsererror") && page.querySelector("body") !== null;
  const result = isStrict ? page : new DOMParser().parseFromString(text, "text/html");
  styleSpaces(result);
  return result;
}

function toEntry({ label, href, subitems }: Entry): SourceEntry {
  return { label, href, children: subitems?.map(toEntry) ?? [] };
}

/**
 * Opens a MOBI or AZW3 file. A file with both formats gives the newer one.
 *
 * @param content - The file, without DRM.
 */
export async function openMobi(content: ArrayBuffer): Promise<SourceBook> {
  const book = await new MOBI({ unzlib: unzlibSync }).open(new Blob([content]));
  const { title, author, language } = book.metadata;
  const { sections } = book;
  return {
    title: oneLine(title),
    authors: author?.flatMap((name) => oneLine(name) ?? []) ?? [],
    language: oneLine([language].flat()[0]),
    contents: book.toc?.map(toEntry) ?? [],
    sections: sections.map(({ load }) => ({
      read: async () =>
        load ? readPage(await load()) : new DOMParser().parseFromString("", "text/html"),
      // The new format marks as such only the sections that are empty.
      aside: false,
    })),
    cover: async () => (await book.getCover())?.arrayBuffer() ?? null,
    locate: async (href) => {
      if (!INSIDE.test(href)) return null;
      const place = await book.resolveHref(href);
      if (!place || place.index < 0) return null;
      const { index, anchor } = place;
      return {
        index,
        find: (page) => {
          try {
            return anchor(page);
          } catch {
            // The file says where the place is, and it can say something wrong. The section is enough.
            return null;
          }
        },
      };
    },
  };
}
