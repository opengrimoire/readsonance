/** Makes pictures of pages, in a worker. */
import type { PDFDocumentProxy } from "pdfjs-dist/legacy/build/pdf.mjs";

import type { Picture } from "../protocol.ts";
import type { Box } from "./page.ts";
import type { Painter } from "./write.ts";

/** How many points of a picture there are for a point of the page. */
const SCALE = 2;
/** The most points of a page. A larger one gets a smaller scale. */
const MOST_POINTS = 4_000_000;
/** A picture larger than this can be a photograph, which is smaller as a JPEG. */
const LARGE_BYTES = 100_000;
const JPEG_QUALITY = 0.85;

interface Painted {
  readonly page: number;
  readonly scale: number;
  readonly canvas: OffscreenCanvas;
}

/** Paints each page once and cuts its parts. The parts of a page come one after another. */
export class PagePainter implements Painter {
  readonly #document: PDFDocumentProxy;
  #last: Painted | null = null;

  /** @param document - The file. */
  constructor(document: PDFDocumentProxy) {
    this.#document = document;
  }

  async paint(page: number, box: Box | null): Promise<Picture | null> {
    try {
      const painted = await this.#page(page);
      return await encode(box ? cut(painted, box) : painted.canvas);
    } catch {
      // The writer counts it as lost, and the person sees the number.
      return null;
    }
  }

  async #page(index: number): Promise<Painted> {
    if (this.#last?.page === index) return this.#last;
    const page = await this.#document.getPage(index + 1);
    const { width, height } = page.getViewport({ scale: 1 });
    const scale = Math.min(SCALE, Math.sqrt(MOST_POINTS / (width * height)));
    const canvas = new OffscreenCanvas(
      Math.max(1, Math.round(width * scale)),
      Math.max(1, Math.round(height * scale)),
    );
    await page.render({
      // PDF.js takes any canvas. Its types know only the one of a document.
      canvas: canvas as unknown as HTMLCanvasElement,
      viewport: page.getViewport({ scale }),
    }).promise;
    page.cleanup();
    this.#last = { page: index, scale, canvas };
    return this.#last;
  }
}

function cut({ canvas, scale }: Painted, box: Box): OffscreenCanvas {
  const left = Math.max(0, Math.floor(box.left * scale));
  const top = Math.max(0, Math.floor(box.top * scale));
  const width = Math.max(1, Math.min(canvas.width, Math.ceil(box.right * scale)) - left);
  const height = Math.max(1, Math.min(canvas.height, Math.ceil(box.bottom * scale)) - top);
  const part = new OffscreenCanvas(width, height);
  part.getContext("2d")?.drawImage(canvas, left, top, width, height, 0, 0, width, height);
  return part;
}

async function encode(canvas: OffscreenCanvas): Promise<Picture> {
  const exact = await canvas.convertToBlob({ type: "image/png" });
  if (exact.size > LARGE_BYTES) {
    const small = await canvas.convertToBlob({ type: "image/jpeg", quality: JPEG_QUALITY });
    if (small.type === "image/jpeg" && small.size < exact.size)
      return { kind: "jpg", content: await small.arrayBuffer() };
  }
  return { kind: "png", content: await exact.arrayBuffer() };
}
