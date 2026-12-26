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
import type { Order, SourceFormat } from "./protocol.ts";
import { ConversionError } from "./protocol.ts";

async function convert({ format, content }: Order, output: PortOutput): Promise<void> {
  const book = await open(format, content);
  const { outline, warnings } = await writeBook(book, output);
  output.end(outline, warnings);
}

function open(format: SourceFormat, content: ArrayBuffer): ReturnType<typeof openFb2> {
  switch (format) {
    case "fb2":
      return openFb2(content);
    case "mobi":
      return openMobi(content);
    case "pdf":
      throw new ConversionError("internal", "there is no converter for PDF");
  }
}

completePlatform();

addEventListener(
  "message",
  ({ data, ports: [port] }: MessageEvent<Order>) => {
    if (!port) return;
    const output = new PortOutput(port);
    convert(data, output).catch((error: unknown) => {
      // A parser that fails without a reason of its own met something that it did not expect.
      const reason = error instanceof ConversionError ? error.reason : "damaged";
      output.fail({ kind: "failed", reason, detail: String(error) });
    });
  },
  { once: true },
);
