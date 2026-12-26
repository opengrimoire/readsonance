/**
 * The worker that converts a PDF file, or shows its pages. PDF.js can need much time for a hostile file, so it has a
 * thread of its own, which ends with the frame.
 */
import { completePlatform } from "../../lib/platform.ts";
import type { Output } from "../output.ts";
import { PortOutput } from "../output.ts";
import type { Order, Outline, PageReport, Warning } from "../protocol.ts";
import { ConversionError } from "../protocol.ts";
import { openDocument, readBookmarks, readMetadata } from "./document.ts";
import type { FileAnswer, WorkerRequest } from "./files.ts";
import { RemoteFiles } from "./files.ts";
import { toFlow } from "./flow.ts";
import { readPage } from "./items.ts";
import type { PageContent } from "./page.ts";
import { PagePainter } from "./painter.ts";
import { planBook } from "./plan.ts";
import { writePages } from "./write.ts";

const MOST_PAGES = 5_000;
const MOST_ITEMS = 3_000_000;
/** With fewer letters than this in a page, on average, the file has only pictures of text. */
const LEAST_LETTERS = 30;
/** How much of the work is to read the pages. The rest is to write the book. */
const READING = 0.7;

/** What the frame sends: first the order, and then the files. */
export type WorkerMessage =
  | {
      readonly kind: "order";
      readonly wants: Order["wants"];
      readonly content: ArrayBuffer;
      readonly port: MessagePort;
    }
  | FileAnswer;

declare global {
  /** Tells PDF.js to give the place of each picture without decoding it. See `pdf-files.ts`. */
  var converterSkipsPictures: boolean | undefined;
}

type Pages = Awaited<ReturnType<typeof openDocument>>;

async function readPages(document: Pages, output: Output): Promise<PageContent[]> {
  const { numPages } = document;
  if (numPages > MOST_PAGES)
    throw new ConversionError("too-large", `it has ${String(numPages)} pages`);
  const pages: PageContent[] = [];
  let items = 0;
  let letters = 0;
  for (let number = 1; number <= numPages; number += 1) {
    const page = await document.getPage(number);
    const content = await readPage(page);
    page.cleanup();
    pages.push(content);
    items += content.items.length;
    if (items > MOST_ITEMS) throw new ConversionError("too-large", "it has too many texts");
    letters += content.items.reduce((sum, { text }) => sum + text.length, content.turned);
    output.progress((READING * number) / numPages);
  }
  if (letters < LEAST_LETTERS * numPages)
    throw new ConversionError("no-text", `it has ${String(letters)} letters`);
  return pages;
}

async function convert(
  content: ArrayBuffer,
  files: RemoteFiles,
  output: Output,
): Promise<{ outline: Outline; warnings: Warning[] }> {
  const document = await openDocument(content, files);
  const metadata = await readMetadata(document);
  globalThis.converterSkipsPictures = true;
  const contents = await readPages(document, output);
  globalThis.converterSkipsPictures = false;
  const flow = toFlow(contents);
  if (!flow.blocks.some((block) => "content" in block))
    throw new ConversionError("no-text", "it has no page that the converter can read");
  const plan = planBook(flow, await readBookmarks(document));
  const painter = new PagePainter(document);
  const picture = await painter.paint(0, null);
  const cover = picture && `cover.${picture.kind}`;
  if (picture && cover) await output.add(cover, picture.content);
  const { pages, warnings } = await writePages(
    { flow, plan, details: metadata },
    painter,
    output,
    (done) => {
      output.progress(READING + (1 - READING) * done);
    },
  );
  return { outline: { ...metadata, cover, pages, contents: plan.contents }, warnings };
}

/** Makes a picture of each page that the app asks for, one after another. */
async function showPages(
  content: ArrayBuffer,
  files: RemoteFiles,
  port: MessagePort,
): Promise<void> {
  const document = await openDocument(content, files);
  const painter = new PagePainter(document);
  let last = Promise.resolve();
  const send = (report: PageReport, moved: Transferable[] = []): void => {
    port.postMessage(report, moved);
  };
  port.onmessage = ({ data: page }: MessageEvent<number>) => {
    last = last.then(async () => {
      const picture = await painter.paint(page, null);
      send({ kind: "page", page, picture }, picture ? [picture.content] : []);
    });
  };
  send({ kind: "open", pages: document.numPages });
}

/** Does what the app wants, and says why when it fails. */
async function answer(
  { wants, content, port }: Extract<WorkerMessage, { kind: "order" }>,
  files: RemoteFiles,
): Promise<void> {
  const output = new PortOutput(port);
  try {
    if (wants === "pages") {
      await showPages(content, files, port);
      return;
    }
    const { outline, warnings } = await convert(content, files, output);
    output.end(outline, warnings);
  } catch (error) {
    const reason = error instanceof ConversionError ? error.reason : "damaged";
    output.fail({ kind: "failed", reason, detail: String(error) });
  }
}

completePlatform();

addEventListener(
  "message",
  ({ ports: [frame] }: MessageEvent) => {
    if (!frame) return;
    const files = new RemoteFiles(frame);
    frame.onmessage = ({ data }: MessageEvent<WorkerMessage>) => {
      if (data.kind === "file") {
        files.take(data);
        return;
      }
      void answer(data, files);
    };
    frame.postMessage({ kind: "ready" } satisfies WorkerRequest);
  },
  { once: true },
);
