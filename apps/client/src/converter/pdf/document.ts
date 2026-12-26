/** Opens a PDF file with PDF.js, in a worker. */
import type { PDFDocumentProxy } from "pdfjs-dist/legacy/build/pdf.mjs";
import { getDocument, PasswordException } from "pdfjs-dist/legacy/build/pdf.mjs";
import * as handler from "pdfjs-dist/legacy/build/pdf.worker.mjs";

import { ConversionError } from "../protocol.ts";
import { oneLine } from "../text.ts";
import type { RemoteFiles } from "./files.ts";
import type { Bookmark } from "./plan.ts";

/** A picture with more points than this stays out, because it would fill the memory. */
const MOST_POINTS = 100_000_000;
const MOST_BOOKMARKS = 10_000;
const DEEPEST_BOOKMARK = 8;
/** Titles that programs write when nobody gives one. */
const JUNK_TITLE =
  /^(?:microsoft (?:word|powerpoint)\b.*|untitled\b.*|sin t[ií]tulo\b.*|.*\.(?:docx?|odt|rtf|tex|dvi|indd|qxd|qxp|pdf|p65|fm|ps|txt|html?))$/i;
const LANGUAGE = /^[a-z]{2,3}(?:-[a-z\d]{2,8})*$/i;

// PDF.js looks here for the code that reads the file. With it, it starts no worker of its own.
(globalThis as { pdfjsWorker?: unknown }).pdfjsWorker = handler;

/** A canvas of PDF.js. */
interface CanvasPair {
  canvas: OffscreenCanvas | null;
  context: OffscreenCanvasRenderingContext2D | null;
}

/** Makes canvases without a document. */
class Canvases {
  getNoAlphaContext(canvas: OffscreenCanvas): OffscreenCanvasRenderingContext2D | null {
    return canvas.getContext("2d", { alpha: false, willReadFrequently: true });
  }
  create(width: number, height: number): CanvasPair {
    const canvas = new OffscreenCanvas(width, height);
    return { canvas, context: canvas.getContext("2d") };
  }
  reset({ canvas }: CanvasPair, width: number, height: number): void {
    if (canvas) Object.assign(canvas, { width, height });
  }
  destroy(pair: CanvasPair): void {
    pair.canvas = null;
    pair.context = null;
  }
}

/** The filters need a document. Without them, a few rare effects are missing in a picture. */
class NoFilters {
  addFilter = none;
  addHCMFilter = none;
  addAlphaFilter = none;
  addLuminosityFilter = none;
  addHighlightHCMFilter = none;
  destroy(): void {
    // There is nothing to free.
  }
}

function none(): string {
  return "none";
}

/** What a file says about itself. */
export interface Metadata {
  readonly title: string | null;
  readonly authors: readonly string[];
  readonly language: string | null;
}

function toError(error: unknown): ConversionError {
  const detail = String(error);
  // A method of encryption that PDF.js does not know has no error of its own.
  if (error instanceof PasswordException || /encrypt/i.test(detail))
    return new ConversionError("password", detail);
  return new ConversionError("damaged", detail);
}

/**
 * Opens a file.
 *
 * @param content - The file.
 * @param files - The maps, fonts and decoders.
 * @returns The document.
 */
export async function openDocument(
  content: ArrayBuffer,
  files: RemoteFiles,
): Promise<PDFDocumentProxy> {
  const { fonts } = globalThis as unknown as { fonts: FontFaceSet };
  const loading = getDocument({
    data: new Uint8Array(content),
    ownerDocument: {
      fonts,
      createElement: () => new OffscreenCanvas(1, 1),
    } as unknown as HTMLDocument,
    CanvasFactory: Canvases,
    FilterFactory: NoFilters,
    BinaryDataFactory: class {
      fetch({ filename }: { filename: string }): Promise<Uint8Array> {
        return files.get(filename);
      }
    },
    useWorkerFetch: false,
    useSystemFonts: false,
    disableFontFace: true,
    fontExtraProperties: true,
    enableXfa: false,
    maxImageSize: MOST_POINTS,
    verbosity: 0,
  });
  try {
    return await loading.promise;
  } catch (error) {
    throw toError(error);
  }
}

/** @returns The text of a field that the file controls. */
function textOf(info: object, name: string): string | null {
  const value = (info as Readonly<Record<string, unknown>>)[name];
  return typeof value === "string" ? oneLine(value) : null;
}

/** @param document - The file. @returns What it says about itself, without the names of programs. */
export async function readMetadata(document: PDFDocumentProxy): Promise<Metadata> {
  const { info } = await document.getMetadata();
  const title = textOf(info, "Title");
  const language = textOf(info, "Language");
  return {
    title: title && !JUNK_TITLE.test(title) ? title : null,
    authors: (textOf(info, "Author") ?? "").split(";").flatMap((name) => oneLine(name) ?? []),
    language: language && LANGUAGE.test(language) ? language : null,
  };
}

interface OutlineItem {
  readonly title: string;
  readonly dest: string | readonly unknown[] | null;
  readonly items: readonly OutlineItem[];
}

async function pageOf(
  document: PDFDocumentProxy,
  dest: OutlineItem["dest"],
): Promise<number | null> {
  try {
    const place: readonly unknown[] | null =
      typeof dest === "string" ? await document.getDestination(dest) : dest;
    const page = place?.[0];
    if (typeof page === "number") return page;
    if (typeof page !== "object" || page === null) return null;
    return await document.getPageIndex(page as Parameters<typeof document.getPageIndex>[0]);
  } catch {
    // The file has an entry that goes nowhere. The others are still good.
    return null;
  }
}

/** The types of PDF.js forget that a file can have no contents. */
function outlineOf(document: PDFDocumentProxy): Promise<readonly OutlineItem[] | null> {
  return document.getOutline();
}

/** @param document - The file. @returns Its contents, in order. */
export async function readBookmarks(document: PDFDocumentProxy): Promise<Bookmark[]> {
  const bookmarks: Bookmark[] = [];
  const read = async (items: readonly OutlineItem[], depth: number): Promise<void> => {
    for (const { title, dest, items: inside } of items) {
      if (bookmarks.length >= MOST_BOOKMARKS) return;
      const page = await pageOf(document, dest);
      const isReal = page !== null && page >= 0 && page < document.numPages;
      if (isReal) bookmarks.push({ title, depth, page });
      if (depth < DEEPEST_BOOKMARK) await read(inside, depth + 1);
    }
  };
  await read((await outlineOf(document)) ?? [], 0);
  return bookmarks;
}
