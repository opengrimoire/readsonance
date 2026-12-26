import type { Outline, Report, Warning } from "./protocol.ts";

/** Where a converter puts the new book. */
export interface Output {
  /**
   * Adds a page, a style, a picture or a font. It waits until the app has it, so a large book does
   * not fill the memory.
   */
  add(name: string, content: string | ArrayBuffer): Promise<void>;
  /** @param done - How much of the work is done, from 0 to 1. */
  progress(done: number): void;
}

/** Sends the new book through the port of the frame. */
export class PortOutput implements Output {
  readonly #port: MessagePort;
  #taken: (() => void) | null = null;

  /** @param port - The way to the app. */
  constructor(port: MessagePort) {
    this.#port = port;
    port.onmessage = () => {
      this.#taken?.();
    };
  }

  async add(name: string, content: string | ArrayBuffer): Promise<void> {
    const bytes = typeof content === "string" ? new TextEncoder().encode(content).buffer : content;
    const taken = new Promise<void>((resolve) => (this.#taken = resolve));
    this.#send({ kind: "part", name, content: bytes }, [bytes]);
    await taken;
  }

  progress(done: number): void {
    this.#send({ kind: "progress", done });
  }

  /** Says that the book is complete. */
  end(outline: Outline, warnings: readonly Warning[]): void {
    this.#send({ kind: "end", outline, warnings });
  }

  /** Says that there is no book. */
  fail(report: Extract<Report, { kind: "failed" }>): void {
    this.#send(report);
  }

  #send(report: Report, moved: Transferable[] = []): void {
    this.#port.postMessage(report, moved);
  }
}
