/**
 * The page that converts a file. It runs in a frame without rights: no network, no commands of the
 * app and no way to its page. It gets one file through a port and sends back the parts of an EPUB.
 */
import "./watch.ts";
import { completePlatform } from "../lib/platform.ts";
import { writeBook } from "./book.ts";
import { openFb2 } from "./fb2.ts";
import { openMobi } from "./mobi.ts";
import { PortOutput } from "./output.ts";
import { startPdf } from "./pdf/start.ts";
import type { Order, SourceFormat } from "./protocol.ts";
import { ConversionError } from "./protocol.ts";

async function convert(order: Order, port: MessagePort): Promise<void> {
  const { format, content } = order;
  // A worker answers for PDF files.
  if (format === "pdf") return startPdf(order, port);
  const output = new PortOutput(port);
  const book = await open(format, content);
  const { outline, warnings } = await writeBook(book, output);
  output.end(outline, warnings);
}

function open(
  format: Exclude<SourceFormat, "pdf">,
  content: ArrayBuffer,
): ReturnType<typeof openFb2> {
  switch (format) {
    case "fb2":
      return openFb2(content);
    case "mobi":
      return openMobi(content);
  }
}

completePlatform();

addEventListener(
  "message",
  ({ data, ports: [port] }: MessageEvent<Order>) => {
    if (!port) return;
    convert(data, port).catch((error: unknown) => {
      // A parser that fails without a reason of its own met something that it did not expect.
      const reason = error instanceof ConversionError ? error.reason : "damaged";
      new PortOutput(port).fail({ kind: "failed", reason, detail: String(error) });
    });
  },
  { once: true },
);
