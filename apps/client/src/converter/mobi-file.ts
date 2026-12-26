/**
 * Reads the records of a MOBI file with limits. A small file can describe an endless book: records
 * on top of each other, and phrases that hold phrases.
 */
import { MOBI } from "../vendor/foliate-js/mobi.js";
import { unzlibSync } from "../vendor/foliate-js/vendor/fflate.js";
import { ConversionError } from "./protocol.ts";

/** Where the start of the file has the number of its records, and their places after it. */
const RECORD_COUNT = 76;
const RECORD_PLACES = 78;
const PLACE_LENGTH = 8;

/** The compression with phrases, as the header of the book names it. */
const PHRASES = 17480;

/** The most bytes of a record of text, open. The header has two bytes for this number. */
const MOST_OF_RECORD = 0x10000;
/** The most bytes of a record of text in the file. Some tools write the text without compression in few records. */
const MOST_STORED = 1024 * 1024;
/** The most bytes of the text of a book. The longest novels have less than a tenth. */
const MOST_TEXT = 64 * 1024 * 1024;
/** How many times the phrases of a record can use the same bytes. */
const MOST_SHARED = 4;
/** The most bytes that all the phrases of a file have, open. */
const MOST_PHRASES = 16 * 1024 * 1024;
const MOST_FONT = 32 * 1024 * 1024;
/** How much larger a compressed file can become. The format does not allow more. */
const MOST_GROWTH = 1032;

/** A phrase, which can hold others until something needs it. */
interface Phrase {
  content: Uint8Array;
  state: "packed" | "opening" | "open";
}

function tooLarge(what: string): ConversionError {
  return new ConversionError("too-large", `${what} of the file is too large`);
}

function damaged(what: string): ConversionError {
  return new ConversionError("damaged", what);
}

/** Opens a compressed font. */
function openFont(content: Uint8Array): Uint8Array {
  const most = Math.min(MOST_FONT, content.length * MOST_GROWTH);
  const font = unzlibSync(content, { out: new Uint8Array(most + 1) });
  if (font.length > most) throw tooLarge("a font");
  // Without the copy, the memory of the largest font stays.
  return font.slice();
}

/** The records of a file must follow each other. Then all of them are not larger than the file. */
async function checkRecords(file: Blob): Promise<void> {
  const start = new DataView(await file.slice(0, RECORD_PLACES).arrayBuffer());
  if (start.byteLength < RECORD_PLACES) throw damaged("the file has no start");
  const length = start.getUint16(RECORD_COUNT) * PLACE_LENGTH;
  const list = new DataView(await file.slice(RECORD_PLACES, RECORD_PLACES + length).arrayBuffer());
  let before = 0;
  for (let at = 0; at + PLACE_LENGTH <= list.byteLength; at += PLACE_LENGTH) {
    const place = list.getUint32(at);
    if (place < before) throw damaged("the records are not in order");
    before = place;
  }
}

/**
 * Reads the phrases of a record.
 *
 * @param record - The record.
 * @param before - How many phrases the other records had.
 */
function phrasesOf(record: ArrayBuffer, before: number): Phrase[] {
  const view = new DataView(record);
  const start = view.getUint32(4);
  const count = Math.min(2 ** view.getUint32(12), view.getUint32(8) - before);
  const phrases: Phrase[] = [];
  let room = MOST_SHARED * record.byteLength;
  for (let index = 0; index < count; index += 1) {
    const at = start + view.getUint16(start + index * 2);
    const head = view.getUint16(at);
    const content = new Uint8Array(record.slice(at + 2, at + 2 + (head & 0x7fff)));
    room -= content.length;
    if (room < 0) throw damaged("the phrases are on top of each other");
    phrases.push({ content, state: head & 0x8000 ? "open" : "packed" });
  }
  return phrases;
}

/** The phrases of a file, and the code that says which one comes next. */
class Phrases {
  readonly #codes: DataView;
  readonly #phrases: Phrase[] = [];
  #room = MOST_PHRASES;

  /** @param codes - The record with the codes. */
  constructor(codes: ArrayBuffer) {
    this.#codes = new DataView(codes);
  }

  /** Adds the phrases of a record. */
  add(record: ArrayBuffer): void {
    this.#phrases.push(...phrasesOf(record, this.#phrases.length));
  }

  /**
   * Opens a text.
   *
   * @param packed - The codes of its phrases.
   */
  open(packed: Uint8Array): Uint8Array {
    const parts: Uint8Array[] = [];
    let length = 0;
    const bits = packed.length * 8;
    for (let at = 0; at < bits;) {
      const { used, phrase } = this.#next(packed, at);
      at += used;
      // The last bits can be the start of nothing.
      if (at > bits) break;
      const part = this.#read(phrase);
      length += part.length;
      if (length > MOST_OF_RECORD) throw tooLarge("a part of the text");
      parts.push(part);
    }
    const text = new Uint8Array(length);
    let at = 0;
    for (const part of parts) {
      text.set(part, at);
      at += part.length;
    }
    return text;
  }

  /** The number of the phrase at a bit, and how many bits it uses. */
  #next(packed: Uint8Array, at: number): { used: number; phrase: number } {
    const byte = at >>> 3;
    let window = 0;
    for (let index = byte; index < byte + 5; index += 1)
      window = window * 256 + (packed[index] ?? 0);
    // The 32 bits from this one. The operators of bits do not reach so far.
    const next = Math.floor(window / 2 ** (8 - (at & 7))) % 2 ** 32;
    const entry = this.#codes.getUint32(this.#codes.getUint32(8) + (next >>> 24) * 4);
    let used = entry & 0x1f;
    let last = entry >>> 8;
    if (used === 0) throw damaged("a code has no length");
    if (!(entry & 0x80)) {
      const lengths = this.#codes.getUint32(12);
      while (used <= 32 && next >>> (32 - used) < this.#codes.getUint32(lengths + (used - 1) * 8)) {
        used += 1;
      }
      if (used > 32) throw damaged("a code has no end");
      last = this.#codes.getUint32(lengths + (used - 1) * 8 + 4);
    }
    return { used, phrase: last - (next >>> (32 - used)) };
  }

  #read(index: number): Uint8Array {
    const phrase = this.#phrases[index];
    if (!phrase || phrase.state === "opening") throw damaged("a code has no phrase");
    if (phrase.state === "packed") {
      phrase.state = "opening";
      phrase.content = this.open(phrase.content);
      this.#take(phrase.content.length);
      phrase.state = "open";
    }
    return phrase.content;
  }

  #take(length: number): void {
    this.#room -= length;
    if (this.#room < 0) throw tooLarge("the list of phrases");
  }
}

/** The number at the end of a record, which says how many bytes at the end are not text. */
function lengthAtEnd(record: Uint8Array): number {
  let value = 0;
  for (const byte of record.subarray(-4)) {
    if (byte & 0x80) value = 0;
    value = value * 128 + (byte & 0x7f);
  }
  return value;
}

/** Removes what a record has after its text. Each bit of `flags` is a part. */
function withoutEnd(record: Uint8Array, flags: number): Uint8Array {
  let end = record.length;
  for (let rest = flags >>> 1; rest > 0; rest >>>= 1) {
    if (rest & 1) end = Math.max(0, end - lengthAtEnd(record.subarray(0, end)));
  }
  if (flags & 1) end = Math.max(0, end - ((record[end - 1] ?? 0) & 3) - 1);
  return record.subarray(0, end);
}

/** A MOBI file that cannot ask for more memory than a real book. */
export class MobiFile extends MOBI {
  /** The bytes of each record of text that was read, and of all. The parser can read one again. */
  readonly #texts = new Map<number, number>();
  #length = 0;
  #phrases: Promise<Phrases> | null = null;

  constructor() {
    super({ unzlib: openFont });
  }

  override async open(file: Blob): ReturnType<MOBI["open"]> {
    await checkRecords(file);
    return super.open(file);
  }

  override async loadRecord(index: number): Promise<ArrayBuffer> {
    const record = await super.loadRecord(index);
    // The parser reads all the phrases when it opens the file, before this class uses them.
    if (new TextDecoder().decode(record.slice(0, 4)) === "CDIC") phrasesOf(record, 0);
    return record;
  }

  override async loadText(index: number): Promise<Uint8Array> {
    const { palmdoc, mobi } = this.headers;
    const isPhrases = palmdoc.compression === PHRASES;
    const record = await this.loadRecord(index + 1);
    if (record.byteLength > MOST_STORED) throw tooLarge("a part of the text");
    let text: Uint8Array;
    if (isPhrases) {
      this.#phrases ??= this.#readPhrases();
      const phrases = await this.#phrases;
      text = phrases.open(withoutEnd(new Uint8Array(record), mobi.trailingFlags));
    } else text = await super.loadText(index);
    this.#length += text.length - (this.#texts.get(index) ?? 0);
    this.#texts.set(index, text.length);
    if (this.#length > MOST_TEXT) throw tooLarge("the text");
    return text;
  }

  async #readPhrases(): Promise<Phrases> {
    const { huffcdic, numHuffcdic } = this.headers.mobi;
    const phrases = new Phrases(await this.loadRecord(huffcdic));
    for (let index = 1; index < numHuffcdic; index += 1) {
      phrases.add(await this.loadRecord(huffcdic + index));
    }
    return phrases;
  }
}
