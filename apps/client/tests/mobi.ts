/** The place of the fields in the first record. The parts of a MOBI file are records of a PalmDB. */
const FIELDS = { compression: 0, textLength: 4, records: 8, recordSize: 10, magic: 16, length: 20 };
const HEADER = { type: 24, encoding: 28, version: 36, title: 84, titleLength: 88, resources: 108 };
const HEADER_LENGTH = 232;
const RECORD_SIZE = 4096;

/**
 * Makes a small MOBI file in the old format, without compression.
 *
 * @param title - The title of the book.
 * @param html - Its text. A `filepos` counts its bytes in UTF-8.
 */
export function makeMobi(title: string, html: string): Uint8Array {
  const text = Buffer.from(html);
  const texts = Array.from({ length: Math.ceil(text.length / RECORD_SIZE) }, (_, index) =>
    text.subarray(index * RECORD_SIZE, (index + 1) * RECORD_SIZE),
  );
  const name = Buffer.from(title);
  const first = Buffer.alloc(16 + HEADER_LENGTH + name.length);
  first.writeUInt16BE(1, FIELDS.compression);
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
  first.writeUInt32BE(texts.length + 1, HEADER.resources);
  name.copy(first, 16 + HEADER_LENGTH);

  const records = [first, ...texts];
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
