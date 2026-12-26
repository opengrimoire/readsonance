import type { DataDetail, EpubSection, LoadDetail } from "../../vendor/foliate-js/epub.js";
import { EPUB } from "../../vendor/foliate-js/epub.js";
import type { Backend, OpenedBook } from "../backend/types.ts";
import { cleanFile, isMarkup, prepareFile, safeType } from "./clean.ts";

/** Media types of old books, and what they are for a web view. */
const OLD_TYPES: Readonly<Record<string, string>> = { "text/x-oeb1-document": "text/html" };

/** The page for a section that the book does not have. The layout cannot go past an empty address. */
let emptyPage: string | null = null;

function emptyAddress(): string {
  emptyPage ??= URL.createObjectURL(
    new Blob(["<!doctype html><title></title><body></body>"], { type: "text/html" }),
  );
  return emptyPage;
}

/** Makes a section always give a page, so that a damaged one does not stop the reading. */
function protectSection(
  section: EpubSection,
  type: string | undefined,
  damaged: (reason: unknown) => void,
): void {
  if (type === undefined || !isMarkup(type)) {
    section.load = () => Promise.resolve(emptyAddress());
    section.unload = () => undefined;
    return;
  }
  const load = section.load.bind(section);
  section.load = async () => {
    try {
      const address = await load();
      if (address) return address;
      damaged(new Error(`The section ${section.id} is missing or empty`));
    } catch (reason) {
      damaged(reason);
    }
    return emptyAddress();
  };
}

/**
 * Opens a book for the page layout. Its files come from the backend one by one, so the whole book is
 * never in memory and the limits of the archive also protect the web view.
 *
 * @param backend - Where the files come from.
 * @param id - The ID of the book, which must be open in the backend.
 * @param opened - What the backend said about the book.
 * @param damaged - Gets why a part of the book does not appear. The rest stays readable.
 */
export async function loadBook(
  backend: Backend,
  id: string,
  opened: OpenedBook,
  damaged: (reason: unknown) => void,
): Promise<EPUB> {
  const sizes = new Map(opened.files.map((file) => [file.path, file.size]));
  const types = new Map<string, string>();
  const epub = new EPUB({
    async loadText(path) {
      const read = (): Promise<string | null> =>
        sizes.has(path) ? backend.readText(id, path) : Promise.resolve(null);
      const type = types.get(path);
      // Without the files that describe the book, it cannot open.
      if (type === undefined) return read();
      try {
        const text = await read();
        return text && prepareFile(text, type);
      } catch (reason) {
        damaged(reason);
        return null;
      }
    },
    async loadBlob(path) {
      try {
        const bytes = sizes.has(path) ? await backend.readFile(id, path) : null;
        if (bytes) return new Blob([bytes]);
      } catch (reason) {
        damaged(reason);
      }
      return new Blob([]);
    },
    getSize: (path) => sizes.get(path) ?? 0,
  });
  const book = await epub.init();
  for (const item of book.resources.manifest) {
    const type = item.mediaType?.trim().toLowerCase() ?? "";
    item.mediaType = OLD_TYPES[type] ?? type;
    types.set(item.href, item.mediaType);
  }
  for (const section of book.sections) protectSection(section, types.get(section.id), damaged);
  const sections = new Set(book.sections.map((section) => section.id));
  book.transformTarget.addEventListener("load", (event) => {
    const { detail } = event as CustomEvent<LoadDetail>;
    if (detail.isScript) detail.allow = false;
  });
  book.transformTarget.addEventListener("data", (event) => {
    const { detail } = event as CustomEvent<DataDetail>;
    if (typeof detail.data !== "string") {
      detail.type = safeType(detail.type);
      return;
    }
    const file = cleanFile(detail.data, detail.type, sections.has(detail.name));
    detail.data = file.text;
    detail.type = safeType(file.type);
  });
  return book;
}
