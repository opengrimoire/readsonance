import type { DataDetail, LoadDetail } from "../../vendor/foliate-js/epub.js";
import { EPUB } from "../../vendor/foliate-js/epub.js";
import type { Backend, OpenedBook } from "../backend/types.ts";
import { cleanFile } from "./clean.ts";

/**
 * Opens a book for the page layout. Its files come from the backend one by one, so the whole book is
 * never in memory and the limits of the archive also protect the web view.
 *
 * @param backend - Where the files come from.
 * @param id - The ID of the book, which must be open in the backend.
 * @param opened - What the backend said about the book.
 */
export async function loadBook(backend: Backend, id: string, opened: OpenedBook): Promise<EPUB> {
  const sizes = new Map(opened.files.map((file) => [file.path, file.size]));
  const epub = new EPUB({
    loadText: (path) => (sizes.has(path) ? backend.readText(id, path) : Promise.resolve(null)),
    async loadBlob(path) {
      const bytes = sizes.has(path) ? await backend.readFile(id, path) : null;
      return bytes && new Blob([bytes]);
    },
    getSize: (path) => sizes.get(path) ?? 0,
  });
  const book = await epub.init();
  const sections = new Set(book.sections.map((section) => section.id));
  book.transformTarget.addEventListener("load", (event) => {
    const { detail } = event as CustomEvent<LoadDetail>;
    if (detail.isScript) detail.allow = false;
  });
  book.transformTarget.addEventListener("data", (event) => {
    const { detail } = event as CustomEvent<DataDetail>;
    if (typeof detail.data !== "string") return;
    const file = cleanFile(detail.data, detail.type, sections.has(detail.name));
    detail.data = file.text;
    detail.type = file.type;
  });
  return book;
}
