/**
 * Compares the text of converted PDF files with their answers.
 *
 * Usage: `node scripts/measure-pdf.ts FOLDER [NAME...]`. The folder has `NAME.pdf` and `NAME.json`.
 * The pieces of text of each page arrive mixed, so the order of the file does not help the result.
 */

import { readdir, readFile } from "node:fs/promises";
import { join } from "node:path";
import { env, stdout } from "node:process";

import { getDocument } from "pdfjs-dist/legacy/build/pdf.mjs";

import type { Block } from "../src/converter/pdf/blocks.ts";
import { plainText } from "../src/converter/pdf/blocks.ts";
import { toFlow } from "../src/converter/pdf/flow.ts";
import { readPage } from "../src/converter/pdf/items.ts";
import type { PageContent } from "../src/converter/pdf/page.ts";

interface Answer {
  readonly columns: number;
  readonly blocks: readonly {
    readonly kind: string;
    readonly text: string;
    readonly note: string;
  }[];
}

/** Words in a row, and the places where a block starts. */
interface Sequence {
  readonly words: string[];
  readonly starts: Set<number>;
  readonly headings: Set<number>;
}

const SEED = 20251225;

/** @returns The words of a text without case, signs and optional hyphens. */
function wordsOf(text: string): string[] {
  return (
    text
      .normalize("NFKC")
      .replaceAll("\u00ad", "")
      .toLowerCase()
      .match(/[\p{L}\p{M}\p{N}]+/gu) ?? []
  );
}

function sequence(blocks: readonly { readonly kind: string; readonly text: string }[]): Sequence {
  const result: Sequence = { words: [], starts: new Set(), headings: new Set() };
  for (const { kind, text } of blocks) {
    const words = wordsOf(text);
    if (words.length === 0) continue;
    result.starts.add(result.words.length);
    if (kind === "heading") result.headings.add(result.words.length);
    for (const word of words) result.words.push(word);
  }
  return result;
}

/** One row of the table of the longest common sequence, for the first list against the second. */
function lastRow(first: Int32Array, second: Int32Array): Int32Array {
  const row = new Int32Array(second.length + 1);
  for (const word of first) {
    let diagonal = 0;
    for (let index = 1; index <= second.length; index += 1) {
      const above = row[index] ?? 0;
      row[index] = word === second[index - 1] ? diagonal + 1 : Math.max(above, row[index - 1] ?? 0);
      diagonal = above;
    }
  }
  return row;
}

/** Finds pairs of equal words in the same order, as many as possible, with little memory. */
function align(
  first: Int32Array,
  second: Int32Array,
  at: number,
  to: number,
  pairs: Map<number, number>,
): void {
  let [start, firstEnd, secondEnd] = [0, first.length, second.length];
  while (start < firstEnd && start < secondEnd && first[start] === second[start]) {
    pairs.set(at + start, to + start);
    start += 1;
  }
  while (firstEnd > start && secondEnd > start && first[firstEnd - 1] === second[secondEnd - 1]) {
    firstEnd -= 1;
    secondEnd -= 1;
    pairs.set(at + firstEnd, to + secondEnd);
  }
  const a = first.subarray(start, firstEnd);
  const b = second.subarray(start, secondEnd);
  if (a.length === 0 || b.length === 0) return;
  if (a.length === 1) {
    const found = b.indexOf(a[0] ?? -1);
    if (found >= 0) pairs.set(at + start, to + start + found);
    return;
  }
  const middle = a.length >> 1;
  const before = lastRow(a.subarray(0, middle), b);
  const after = lastRow(a.slice(middle).reverse(), b.slice().reverse());
  let [cut, best] = [0, -1];
  for (let index = 0; index <= b.length; index += 1) {
    const total = (before[index] ?? 0) + (after[b.length - index] ?? 0);
    if (total > best) [cut, best] = [index, total];
  }
  align(a.subarray(0, middle), b.subarray(0, cut), at + start, to + start, pairs);
  align(a.subarray(middle), b.subarray(cut), at + start + middle, to + start + cut, pairs);
}

function compare(answer: readonly string[], output: readonly string[]): Map<number, number> {
  const numbers = new Map<string, number>();
  const encode = (words: readonly string[]) =>
    Int32Array.from(words, (word) => {
      const known = numbers.get(word) ?? numbers.size;
      numbers.set(word, known);
      return known;
    });
  const pairs = new Map<number, number>();
  align(encode(output), encode(answer), 0, 0, pairs);
  return pairs;
}

/** The balance between the starts that are right and the ones that are missing. */
function balance(found: Set<number>, expected: Set<number>, pairs: Map<number, number>): number {
  const right = [...found].filter((start) => expected.has(pairs.get(start) ?? -1)).length;
  return found.size + expected.size === 0 ? 1 : (2 * right) / (found.size + expected.size);
}

/** A mixer with a fixed seed, so that each run gives the same order. */
function mixed<Value>(values: readonly Value[]): Value[] {
  let state = SEED;
  const result = [...values];
  for (let index = result.length - 1; index > 0; index -= 1) {
    state = (Math.imul(state, 1103515245) + 12345) >>> 0;
    const other = Math.floor((state / 2 ** 32) * (index + 1));
    const kept = result[index] as Value;
    result[index] = result[other] as Value;
    result[other] = kept;
  }
  return result;
}

/** Reads the pages of a file. */
async function pagesOf(file: string): Promise<PageContent[]> {
  const loading = getDocument({
    data: new Uint8Array(await readFile(file)),
    fontExtraProperties: true,
    verbosity: 0,
  });
  const document = await loading.promise;
  const pages: PageContent[] = [];
  for (let number = 1; number <= document.numPages; number += 1) {
    const page = await document.getPage(number);
    const content = await readPage(page);
    pages.push({ ...content, items: mixed(content.items) });
    page.cleanup();
  }
  await loading.destroy();
  return pages;
}

function textOf(block: Block): string {
  return "content" in block ? plainText(block.content) : "";
}

function share(part: number, whole: number): string {
  return whole === 0 ? "-" : `${((100 * part) / whole).toFixed(1)}%`;
}

const [folder, ...chosen] = process.argv.slice(2);
if (!folder) throw new Error("Usage: node scripts/measure-pdf.ts FOLDER [NAME...]");
const names =
  chosen.length > 0
    ? chosen
    : (await readdir(folder))
        .filter((name) => name.endsWith(".json"))
        .map((name) => name.slice(0, -".json".length))
        .sort();
console.log(
  [
    "name",
    "columns",
    "in order",
    "extra",
    "notes",
    "captions",
    "starts",
    "headings",
    "pictures",
    "seconds",
  ].join("\t"),
);
for (const name of names) {
  const answer = JSON.parse(await readFile(join(folder, `${name}.json`), "utf8")) as Answer;
  const pages = await pagesOf(join(folder, `${name}.pdf`));
  const started = performance.now();
  const flow = toFlow(pages);
  const seconds = (performance.now() - started) / 1000;
  const texts = flow.blocks.map((block) => ({ kind: block.kind, text: textOf(block) }));
  const isBody = ({ kind }: { readonly kind: string }) => kind !== "caption";
  const expected = sequence(answer.blocks.filter(isBody));
  const found = sequence(texts.filter(isBody));
  const pairs = compare(expected.words, found.words);
  const part = (truth: readonly string[], output: readonly string[]) => {
    const [a, b] = [wordsOf(truth.join("\n")), wordsOf(output.join("\n"))];
    return share(compare(a, b).size, a.length);
  };
  const isCaption = ({ kind }: { readonly kind: string }) => kind === "caption";
  const pictures = flow.blocks.filter(({ kind }) => kind === "picture").length;
  const whole = flow.blocks.filter(({ kind }) => kind === "whole-page").length;
  console.log(
    [
      name.slice(0, 15),
      answer.columns || "?",
      share(pairs.size, expected.words.length),
      share(found.words.length - pairs.size, expected.words.length),
      part(
        answer.blocks.map(({ note }) => note),
        flow.notes.map((note) => plainText(note.content)),
      ),
      part(
        answer.blocks.filter(isCaption).map(({ text }) => text),
        texts.filter(isCaption).map(({ text }) => text),
      ),
      balance(found.starts, expected.starts, pairs).toFixed(3),
      balance(found.headings, expected.headings, pairs).toFixed(3),
      `${String(pictures)}+${String(whole)}`,
      seconds.toFixed(2),
    ].join("\t"),
  );
  if (env["SHOW"] === "text") {
    for (const { kind, text } of texts) stdout.write(`[${kind}] ${text}\n`);
    for (const note of flow.notes)
      stdout.write(`[note ${note.label}] ${plainText(note.content)}\n`);
  }
  if (env["SHOW"] === "gaps") showGaps(expected.words, found.words, pairs);
  if (env["SHOW"] === "starts") showStarts(expected, found, pairs);
}

/** Prints the words that only one of the two texts has. */
function showGaps(
  expected: readonly string[],
  found: readonly string[],
  pairs: Map<number, number>,
): void {
  let [output, answer] = [0, 0];
  for (const [at, to] of [...pairs, [found.length, expected.length] as const].sort(
    ([a], [b]) => a - b,
  )) {
    const extra = found.slice(output, at);
    const missing = expected.slice(answer, to);
    if (extra.length + missing.length > 0) {
      stdout.write(`${String(output)}: +[${cut(extra)}] -[${cut(missing)}]\n`);
    }
    [output, answer] = [at + 1, to + 1];
  }
}

function cut(words: readonly string[]): string {
  const most = 14;
  return words.length <= most
    ? words.join(" ")
    : `${words.slice(0, most).join(" ")} … ${String(words.length)} words`;
}

/** Prints the places where only one of the two texts starts a paragraph. */
function showStarts(expected: Sequence, found: Sequence, pairs: Map<number, number>): void {
  const matched = new Set<number>();
  for (const start of found.starts) {
    const answer = pairs.get(start) ?? -1;
    if (expected.starts.has(answer)) matched.add(answer);
    else
      stdout.write(
        `+ ${cut(found.words.slice(start - 6, start))} | ${cut(found.words.slice(start, start + 6))}\n`,
      );
  }
  for (const start of expected.starts) {
    if (matched.has(start)) continue;
    stdout.write(
      `- ${cut(expected.words.slice(Math.max(0, start - 6), start))} | ${cut(expected.words.slice(start, start + 6))}\n`,
    );
  }
}
