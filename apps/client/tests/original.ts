import type { Page } from "@playwright/test";

import { pageId } from "../src/converter/pdf/marks.ts";
import { makePdf, textBlock } from "./pdf.ts";

/** How many paragraphs of the sample book there are for each page of the invented file. */
const PARAGRAPHS = 7;
const PAGES = 22;
const SECTIONS = [1, 2, 3].map((section) => `OEBPS/text/${String(section)}.xhtml`);

/** Lines of the invented file. Each page has one more than the page before. */
const LINES = [
  "Alice was beginning to get very tired of sitting by her sister on the",
  "bank, and of having nothing to do: once or twice she had peeped into the",
  "book her sister was reading, but it had no pictures or conversations in it.",
];

/**
 * Makes the sample book of Alice a book that came from a PDF file. Its first section has the
 * pages 1 to 4, and the second one starts inside the page 4.
 *
 * @param page - The app, before it opens the book.
 */
export async function comeFromPdf(page: Page): Promise<void> {
  const pages = Array.from({ length: PAGES }, (_, index) =>
    textBlock(
      540,
      Array.from({ length: index + 1 }, (_, line) => LINES[line % LINES.length] ?? ""),
    ),
  );
  const file = Buffer.from(makePdf({ pages })).toString("base64");
  const ids = Array.from({ length: PAGES }, (_, index) => pageId(index));
  await page.waitForFunction(() => "fixtureBackend" in window);
  await page.evaluate(
    async ([file, ids, sections, paragraphs]) => {
      const { fixtureBackend } = window;
      let count = 0;
      for (const path of sections) {
        const text = (await fixtureBackend.readText("alice", path)) ?? "";
        const marked = text.replaceAll("<p>", () => {
          const id = count % paragraphs === 0 ? ids[count / paragraphs] : undefined;
          count += 1;
          return id === undefined ? "<p>" : `<p><span id="${id}"></span>`;
        });
        fixtureBackend.changes.set(path, marked);
      }
      const bytes = Uint8Array.from(atob(file), (letter) => letter.charCodeAt(0));
      fixtureBackend.originals.set("alice", bytes.buffer);
    },
    [file, ids, SECTIONS, PARAGRAPHS] as const,
  );
}
