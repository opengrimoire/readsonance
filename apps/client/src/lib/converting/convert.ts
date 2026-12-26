import type { Order, Report } from "../../converter/protocol.ts";
import type { Backend, Conversion } from "../backend/types.ts";
import { openFrame, sendOrder, Silence } from "./frame.ts";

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
    const end = await follow(
      frame,
      { wants: "book", format, content },
      signal,
      tell,
      (name, part) => backend.addConverted(job, name, part),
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
  const { promise, resolve, reject } =
    Promise.withResolvers<Extract<Report, { kind: "end" | "failed" }>>();
  const { port1: port, port2 } = new MessageChannel();
  const silence = new Silence(reject);
  signal.addEventListener("abort", () => {
    reject(new Error("the person stopped it"));
  });
  port.onmessage = ({ data }: MessageEvent<Report>) => {
    silence.wait();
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
  silence.wait();
  sendOrder(frame, order, port2);
  return promise.finally(() => {
    silence.end();
    port.close();
  });
}
