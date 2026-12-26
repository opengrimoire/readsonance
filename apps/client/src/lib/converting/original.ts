import type { PageReport } from "../../converter/protocol.ts";
import type { Backend } from "../backend/types.ts";
import { openFrame, sendOrder, Silence } from "./frame.ts";

/** Shows the pages of the PDF file that a book came from, until its signal ends it. */
export class OriginalPages {
  /** How many pages the file has. */
  readonly count: number;
  readonly #port: MessagePort;
  readonly #signal: AbortSignal;

  private constructor(count: number, port: MessagePort, signal: AbortSignal) {
    this.count = count;
    this.#port = port;
    this.#signal = signal;
  }

  /**
   * Opens the file in a frame of its own.
   *
   * @param backend - It gives the file.
   * @param id - The book.
   * @param signal - It closes the file, and ends everything that still runs in the frame.
   */
  static async open(backend: Backend, id: string, signal: AbortSignal): Promise<OriginalPages> {
    const content = await backend.originalFile(id);
    signal.throwIfAborted();
    const frame = await openFrame(backend.converterPage);
    const { port1: port, port2 } = new MessageChannel();
    const close = (): void => {
      port.close();
      frame.remove();
    };
    signal.addEventListener("abort", close);
    try {
      const report = await ask(port, signal, () => {
        sendOrder(frame, { wants: "pages", format: "pdf", content }, port2);
      });
      if (report.kind !== "open") throw new Error("the converter gave no pages");
      return new OriginalPages(report.pages, port, signal);
    } catch (error) {
      close();
      throw error;
    }
  }

  /**
   * Makes the picture of a page. Only one at a time.
   *
   * @param page - Its number, from 0.
   * @returns The picture, or `null` when the page cannot be shown.
   */
  async page(page: number): Promise<Blob | null> {
    const report = await ask(this.#port, this.#signal, () => {
      this.#port.postMessage(page);
    });
    if (report.kind !== "page" || !report.picture) return null;
    const { kind, content } = report.picture;
    return new Blob([content], { type: kind === "png" ? "image/png" : "image/jpeg" });
  }
}

/** Sends a question and waits for its answer. */
async function ask(port: MessagePort, signal: AbortSignal, send: () => void): Promise<PageReport> {
  signal.throwIfAborted();
  const { promise, resolve, reject } = Promise.withResolvers<PageReport>();
  const silence = new Silence(reject);
  const stop = (): void => {
    reject(new Error("the person closed the pages"));
  };
  signal.addEventListener("abort", stop);
  port.onmessage = ({ data }: MessageEvent<PageReport>) => {
    if (data.kind === "failed") reject(new Error(data.detail));
    else resolve(data);
  };
  silence.wait();
  send();
  try {
    return await promise;
  } finally {
    silence.end();
    signal.removeEventListener("abort", stop);
  }
}
