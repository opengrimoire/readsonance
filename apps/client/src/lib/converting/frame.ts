import type { Order } from "../../converter/protocol.ts";

/** How long the frame can say nothing. A very slow page takes seconds, so this means a problem. */
const SILENCE_MS = 120_000;

/**
 * Opens the page of the converters in a frame that can only run its own code.
 *
 * @param address - The page.
 * @param signal - It stops the wait.
 * @returns The frame. When it does not load, nothing of it stays.
 */
export async function openFrame(address: string, signal: AbortSignal): Promise<HTMLIFrameElement> {
  signal.throwIfAborted();
  const frame = document.createElement("iframe");
  // Without `allow-same-origin` it has no origin: it cannot reach this page nor the app.
  frame.setAttribute("sandbox", "allow-scripts");
  frame.hidden = true;
  frame.src = address;
  const { promise, resolve, reject } = Promise.withResolvers<undefined>();
  const silence = new Silence(reject);
  const stop = (): void => {
    reject(new Error("the person stopped it"));
  };
  signal.addEventListener("abort", stop);
  frame.onload = () => {
    resolve(undefined);
  };
  frame.onerror = () => {
    reject(new Error("the page of the converters did not load"));
  };
  silence.wait();
  document.body.append(frame);
  try {
    await promise;
    return frame;
  } catch (error) {
    frame.remove();
    throw error;
  } finally {
    silence.end();
    signal.removeEventListener("abort", stop);
  }
}

/** Gives the first message to a frame, with the way for all the others. */
export function sendOrder(frame: HTMLIFrameElement, order: Order, port: MessagePort): void {
  // A frame without an origin has no name to write here. Its page is a file of the app.
  frame.contentWindow?.postMessage(order, "*", [port, order.content]);
}

/** Notices when the frame says nothing for too long. */
export class Silence {
  readonly #tooLong: (reason: Error) => void;
  #timer: ReturnType<typeof setTimeout> | undefined;

  /** @param tooLong - Hears it. */
  constructor(tooLong: (reason: Error) => void) {
    this.#tooLong = tooLong;
  }

  /** Starts to wait, again when it already waits. */
  wait(): void {
    this.end();
    this.#timer = setTimeout(() => {
      this.#tooLong(new Error("the converter does not answer"));
    }, SILENCE_MS);
  }

  /** Stops the wait. */
  end(): void {
    clearTimeout(this.#timer);
  }
}
