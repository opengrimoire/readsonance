/** A line of a page. The place counts from the lower left corner, in points. */
export interface PdfLine {
  readonly left: number;
  readonly bottom: number;
  readonly text: string;
  readonly size?: number;
}

/** What a small PDF file has. */
export interface SmallPdf {
  readonly title?: string;
  readonly author?: string;
  /** The lines of each page. */
  readonly pages: readonly (readonly PdfLine[])[];
  /** A gray square on the first page: its left, its bottom and its side. */
  readonly picture?: readonly [number, number, number];
  /** Whether it needs a password that nobody knows. */
  readonly isLocked?: boolean;
}

const WIDTH = 420;
const HEIGHT = 600;

/**
 * Makes a small PDF file with a font that it does not bring, so a reader must have its own.
 *
 * @param book - Its pages, with letters of ASCII and without parentheses.
 */
export function makePdf(book: SmallPdf): Uint8Array {
  const { title = "", author = "", pages, picture, isLocked = false } = book;
  const objects = [
    "<< /Type /Catalog /Pages 2 0 R >>",
    `<< /Type /Pages /Count ${String(pages.length)} /Kids [${pages
      .map((_, index) => `${String(7 + 2 * index)} 0 R`)
      .join(" ")}] >>`,
    "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman /Encoding /WinAnsiEncoding >>",
    `<< /Title (${title}) /Author (${author}) >>`,
    stream(
      "/Type /XObject /Subtype /Image /Width 2 /Height 2 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /ASCIIHexDecode",
      "80A0A080>",
    ),
    `<< /Filter /Standard /V 1 /R 2 /P -4 /O <${"4f".repeat(32)}> /U <${"55".repeat(32)}> >>`,
  ];
  for (const [index, lines] of pages.entries()) {
    const text = lines.map(
      ({ left, bottom, text, size = 10 }) =>
        `BT /F1 ${String(size)} Tf ${String(left)} ${String(bottom)} Td (${text}) Tj ET`,
    );
    if (picture && index === 0) {
      const [left, bottom, side] = picture.map(String);
      text.push(`q ${side ?? ""} 0 0 ${side ?? ""} ${left ?? ""} ${bottom ?? ""} cm /P1 Do Q`);
    }
    objects.push(
      `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${String(WIDTH)} ${String(HEIGHT)}] /Contents ${String(8 + 2 * index)} 0 R /Resources << /Font << /F1 3 0 R >> /XObject << /P1 5 0 R >> >> >>`,
      stream("", text.join("\n")),
    );
  }
  let file = "%PDF-1.4\n";
  const places = objects.map((object, index) => {
    const place = file.length;
    file += `${String(index + 1)} 0 obj\n${object}\nendobj\n`;
    return place;
  });
  const start = file.length;
  const rows = places.map((place) => `${String(place).padStart(10, "0")} 00000 n \n`).join("");
  const lock = isLocked ? ` /Encrypt 6 0 R /ID [<${"00".repeat(16)}> <${"00".repeat(16)}>]` : "";
  file += `xref\n0 ${String(objects.length + 1)}\n0000000000 65535 f \n${rows}`;
  file += `trailer\n<< /Size ${String(objects.length + 1)} /Root 1 0 R /Info 4 0 R${lock} >>\n`;
  file += `startxref\n${String(start)}\n%%EOF\n`;
  return Buffer.from(file, "latin1");
}

function stream(entries: string, content: string): string {
  return `<< ${entries} /Length ${String(content.length)} >>\nstream\n${content}\nendstream`;
}

/** @returns The lines of a block of text, one under the other. */
export function textBlock(bottom: number, lines: readonly string[]): PdfLine[] {
  return lines.map((text, index) => ({
    left: text.startsWith("  ") ? 65 : 50,
    bottom: bottom - 12 * index,
    text: text.trim(),
  }));
}
