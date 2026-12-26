/** Starts the worker for PDF files, in the frame. */
import { ConversionError } from "../protocol.ts";
import type { WorkerRequest } from "./files.ts";
import { loadFile } from "./files.ts";
import type { WorkerMessage } from "./worker.ts";

/** The name of the code of the worker. */
const WORKER = "worker.js";

/**
 * Gives a PDF file to a new worker, which answers to the app.
 *
 * @param content - The file.
 * @param port - The way to the app. The worker gets it when it runs, so until then the frame can
 *   say what failed.
 */
export async function convertPdf(content: ArrayBuffer, port: MessagePort): Promise<void> {
  const code = await loadFile(WORKER);
  if (code === null) throw new ConversionError("internal", "the code of the worker is missing");
  // A frame without an origin can start a worker only from its own memory.
  const address = URL.createObjectURL(new Blob([code], { type: "text/javascript" }));
  const worker = new Worker(address);
  const { port1: own, port2: other } = new MessageChannel();
  await new Promise<void>((resolve, reject) => {
    worker.onerror = ({ message }) => {
      reject(new ConversionError("internal", `the worker failed: ${message}`));
    };
    own.onmessage = ({ data }: MessageEvent<WorkerRequest>) => {
      if (data.kind === "ready") {
        const order: WorkerMessage = { kind: "order", content, port };
        own.postMessage(order, [content, port]);
        resolve();
        return;
      }
      const { name } = data;
      void loadFile(name).then((text) => {
        own.postMessage({ kind: "file", name, text } satisfies WorkerMessage);
      });
    };
    // PDF.js hears this message too, and expects an object.
    worker.postMessage({}, [other]);
  });
}
