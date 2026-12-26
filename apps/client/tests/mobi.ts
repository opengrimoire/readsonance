/** The place of the fields in the first record. The parts of a MOBI file are records of a PalmDB. */
const FIELDS = { compression: 0, textLength: 4, records: 8, recordSize: 10, magic: 16, length: 20 };
const HEADER = { type: 24, encoding: 28, version: 36, title: 84, titleLength: 88, resources: 108 };
const HEADER_LENGTH = 232;
const PHRASES = { compression: 17480, record: 112, records: 116, trailing: 240 };
const RECORD_SIZE = 4096;

/** The list of codes where each byte is the phrase with its own number. */
function codesOfBytes(): Buffer {
  const record = Buffer.alloc(24 + 256 * 4 + 32 * 8);
  record.write("HUFF", 0);
  record.writeUInt32BE(24, 8);
  record.writeUInt32BE(24 + 256 * 4, 12);
  for (let byte = 0; byte < 256; byte += 1) {
    // Eight bits that end here, and the number from which the code is subtracted.
    record.writeUInt32BE(((2 * byte) << 8) | 0x80 | 8, 24 + byte * 4);
  }
  return record;
}

/** The phrases of the bytes. The others are only themselves. */
function phrasesOfBytes(packed: Readonly<Record<number, Buffer>>): Buffer {
  const starts = Buffer.alloc(256 * 2);
  const phrases: Buffer[] = [];
  let at = starts.length;
  for (let byte = 0; byte < 256; byte += 1) {
    const content = packed[byte] ?? Buffer.of(byte);
    const head = Buffer.alloc(2);
    head.writeUInt16BE(content.length | (packed[byte] ? 0 : 0x8000));
    starts.writeUInt16BE(at, byte * 2);
    phrases.push(head, content);
    at += head.length + content.length;
  }
  const start = Buffer.alloc(16);
  start.write("CDIC", 0);
  start.writeUInt32BE(start.length, 4);
  start.writeUInt32BE(256, 8);
  start.writeUInt32BE(8, 12);
  return Buffer.concat([start, starts, ...phrases]);
}

/**
 * Makes a small MOBI file in the old format.
 *
 * @param title - The title of the book.
 * @param html - Its text. A `filepos` counts its bytes in UTF-8.
 * @param packed - With it, the text is compressed: these bytes are phrases, which can hold others.
 */
export function makeMobi(
  title: string,
  html: string,
  packed?: Readonly<Record<number, Buffer>>,
): Uint8Array {
  const text = Buffer.from(html);
  const texts = Array.from({ length: Math.ceil(text.length / RECORD_SIZE) }, (_, index) =>
    // The last byte says that one byte is not text.
    Buffer.concat([
      text.subarray(index * RECORD_SIZE, (index + 1) * RECORD_SIZE),
      Buffer.from(packed ? [0x81] : []),
    ]),
  );
  const phrases = packed ? [codesOfBytes(), phrasesOfBytes(packed)] : [];
  const name = Buffer.from(title);
  const first = Buffer.alloc(16 + HEADER_LENGTH + name.length);
  first.writeUInt16BE(packed ? PHRASES.compression : 1, FIELDS.compression);
  first.writeUInt32BE(text.length, FIELDS.textLength);
  first.writeUInt16BE(texts.length, FIELDS.records);
  first.writeUInt16BE(RECORD_SIZE, FIELDS.recordSize);
  first.write("MOBI", FIELDS.magic);
  first.writeUInt32BE(HEADER_LENGTH, FIELDS.length);
  first.writeUInt32BE(2, HEADER.type);
  first.writeUInt32BE(65001, HEADER.encoding);
  first.writeUInt32BE(6, HEADER.version);
  first.writeUInt32BE(16 + HEADER_LENGTH, HEADER.title);
  first.writeUInt32BE(name.length, HEADER.titleLength);
  first.writeUInt32BE(texts.length + phrases.length + 1, HEADER.resources);
  if (packed) {
    first.writeUInt32BE(texts.length + 1, PHRASES.record);
    first.writeUInt32BE(phrases.length, PHRASES.records);
    first.writeUInt32BE(0b10, PHRASES.trailing);
  }
  name.copy(first, 16 + HEADER_LENGTH);

  const records = [first, ...texts, ...phrases];
  const start = Buffer.alloc(78 + records.length * 8 + 2);
  start.write("test", 0);
  start.write("BOOKMOBI", 60);
  start.writeUInt16BE(records.length, 76);
  let offset = start.length;
  for (const [index, record] of records.entries()) {
    start.writeUInt32BE(offset, 78 + index * 8);
    offset += record.length;
  }
  return Buffer.concat([start, ...records]);
}
