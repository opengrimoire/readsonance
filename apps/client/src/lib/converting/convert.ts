import type { Order, Report } from "../../converter/protocol.ts";
import type { Backend, Conversion } from "../backend/types.ts";

/** How long the frame can say nothing. A very slow page takes seconds, so this means a problem. */
const SILENCE_MS = 120_000;

/** Opens the page of the converters in a frame that can only run its own code. */
function openFrame(address: string): Promise<HTMLIFrameElement> {
  const frame = document.createElement("iframe");
  // Without `allow-same-origin` it has no origin: it cannot reach this page nor the app.
  frame.setAttribute("sandbox", "allow-scripts");
  frame.hidden = true;
  frame.src = address;
  return new Promise((resolve, reject) => {
    frame.onload = () => {
      resolve(frame);
    };
    frame.onerror = () => {
      reject(new Error("the page of the converters did not load"));
    };
    document.body.append(frame);
  });
}

/**
 * Converts a file, and tells the backend how it ended.
 *
 * @param backend - It gives the file and keeps the new book.
 * @param conversion - The file.
 * @param tell - It hears how much is done, from 0 to 1.
 * @param signal - It stops the conversion.
 */
export async function convert(
  backend: Backend,
  { job, format }: Conversion,
  tell: (done: number) => void,
  signal: AbortSignal,
): Promise<void> {
  let frame: HTMLIFrameElement | null = null;
  try {
    const content = await backend.conversionFile(job);
    frame = await openFrame(backend.converterPage);
    signal.throwIfAborted();
    const end = await follow(frame, { format, content }, signal, tell, (name, part) =>
      backend.addConverted(job, name, part),
    );
    if (end.kind === "end") await backend.endConversion(job, end.outline, end.warnings);
    else await backend.failConversion(job, end.reason, end.detail);
  } catch (error) {
    await backend.failConversion(job, signal.aborted ? "stopped" : "internal", String(error));
  } finally {
    // This also ends everything that still runs in the frame.
    frame?.remove();
  }
}

/** Sends the file to the frame and takes the parts, until it ends. */
function follow(
  frame: HTMLIFrameElement,
  order: Order,
  signal: AbortSignal,
  tell: (done: number) => void,
  add: (name: string, content: ArrayBuffer) => Promise<void>,
): Promise<Extract<Report, { kind: "end" | "failed" }>> {
  const { port1: port, port2 } = new MessageChannel();
  let timer: ReturnType<typeof setTimeout> | undefined;
  return new Promise<Extract<Report, { kind: "end" | "failed" }>>((resolve, reject) => {
    const waitAgain = (): void => {
      clearTimeout(timer);
      timer = setTimeout(() => {
        reject(new Error("the converter does not answer"));
      }, SILENCE_MS);
    };
    signal.addEventListener("abort", () => {
      reject(new Error("the person stopped it"));
    });
    port.onmessage = ({ data }: MessageEvent<Report>) => {
      waitAgain();
      switch (data.kind) {
        case "part":
          add(data.name, data.content).then(() => {
            port.postMessage(null);
          }, reject);
          break;
        case "progress":
          tell(data.done);
          break;
        case "end":
        case "failed":
          resolve(data);
      }
    };
    waitAgain();
    // A frame without an origin has no name to write here. Its page is a file of the app.
    frame.contentWindow?.postMessage(order, "*", [port2, order.content]);
  }).finally(() => {
    clearTimeout(timer);
    port.close();
  });
}
