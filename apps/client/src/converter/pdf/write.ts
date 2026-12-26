/** Writes the text of a PDF file as the parts of an EPUB. A worker has no document to build pages. */
import type { Output } from "../output.ts";
import type { OutlinePage, Warning } from "../protocol.ts";
import { escapeXml, validXml } from "../text.ts";
import type { Block, Flow, Inline, Note, PictureBlock, WholePage } from "./blocks.ts";
import type { Box } from "./page.ts";
import type { Plan, Section } from "./plan.ts";
import { pageId } from "./plan.ts";

const STYLE_NAME = "style.css";
const NOTES_NAME = "notes.xhtml";
const STYLE = `h1, h2, h3, h4 { margin: 1.4em 0 0.7em; line-height: 1.25; }
p { margin: 0; text-indent: 1.3em; }
h1 + p, h2 + p, h3 + p, h4 + p, figure + p, .caption + p { text-indent: 0; }
figure { margin: 1em 0; text-align: center; text-indent: 0; }
figure img { max-width: 100%; }
.caption { margin: 0.6em 0 1.2em; font-size: 0.88em; text-indent: 0; }
.note { margin: 0 0 0.6em; text-indent: 0; }
sup, sub { line-height: 0; }
`;
/** Letters that a web view must read from the right. */
const FROM_RIGHT = /[\p{Script=Hebrew}\p{Script=Arabic}\p{Script=Syriac}\p{Script=Thaana}]/u;

/** A picture of a page, or of a part of one. */
export interface Picture {
  /** The end of its name. */
  readonly kind: "png" | "jpg";
  readonly content: ArrayBuffer;
}

/** Makes the pictures. */
export interface Painter {
  /**
   * @param page - The page, from 0.
   * @param box - The part of the page, or `null` for all of it.
   * @returns The picture, or `null` when it is not possible.
   */
  paint(page: number, box: Box | null): Promise<Picture | null>;
}

/** What the pages say about the book. */
export interface Details {
  readonly title: string | null;
  readonly language: string | null;
}

/** Writes the parts in order, and remembers what has a place already. */
class PageWriter {
  readonly #flow: Flow;
  readonly #plan: Plan;
  readonly #details: Details;
  readonly #painter: Painter;
  readonly #output: Output;
  readonly #pages = new Set<number>();
  /** The places of the marks of the notes, for the way back. */
  readonly #marks = new Map<number, string>();
  #pictures = 0;
  #whole = 0;
  #lost = 0;

  constructor(flow: Flow, plan: Plan, details: Details, painter: Painter, output: Output) {
    this.#flow = flow;
    this.#plan = plan;
    this.#details = details;
    this.#painter = painter;
    this.#output = output;
  }

  async write(
    tell: (done: number) => void,
  ): Promise<{ pages: OutlinePage[]; warnings: Warning[] }> {
    const { sections } = this.#plan;
    const pages: OutlinePage[] = [];
    await this.#output.add(STYLE_NAME, STYLE);
    for (const [index, section] of sections.entries()) {
      await this.#output.add(section.name, await this.#section(section));
      pages.push({ name: section.name, aside: false });
      tell((index + 1) / sections.length);
    }
    if (this.#flow.notes.length > 0) {
      const notes = this.#flow.notes.map((note, index) => this.#note(note, index));
      await this.#output.add(NOTES_NAME, this.#document(notes.join("\n")));
      pages.push({ name: NOTES_NAME, aside: true });
    }
    const warnings: Warning[] = [];
    if (this.#whole > 0) warnings.push({ kind: "picture-pages", count: this.#whole });
    if (this.#lost > 0) warnings.push({ kind: "lost-pictures", count: this.#lost });
    return { pages, warnings };
  }

  #document(body: string): string {
    const { title, language } = this.#details;
    const lang = language ? ` lang="${escapeXml(language)}" xml:lang="${escapeXml(language)}"` : "";
    return validXml(`<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"${lang}>
<head><title>${escapeXml(title ?? "")}</title><link rel="stylesheet" href="${STYLE_NAME}"/></head>
<body>
${body}
</body>
</html>
`);
  }

  async #section({ name, blocks }: Section): Promise<string> {
    const parts: string[] = [];
    for (const block of blocks) parts.push(await this.#block(block, name));
    return this.#document(parts.join("\n"));
  }

  async #block(block: Block, name: string): Promise<string> {
    if (!("content" in block)) return this.#picture(block);
    const { kind, content, level } = block;
    const id = this.#plan.ids.get(block);
    const text = this.#inline(content, name, kind === "heading");
    const dir = FROM_RIGHT.test(text) ? ' dir="auto"' : "";
    if (kind === "heading") {
      const tag = `h${String(Math.min(4, Math.max(1, level)))}`;
      return `<${tag}${id ? ` id="${id}"` : ""}${dir}>${text}</${tag}>`;
    }
    return `<p${kind === "caption" ? ' class="caption"' : ""}${dir}>${text}</p>`;
  }

  async #picture(block: PictureBlock | WholePage): Promise<string> {
    const box = block.kind === "picture" ? block.box : null;
    const mark = this.#page(block.page);
    if (!box) this.#whole += 1;
    const picture = await this.#painter.paint(block.page, box);
    if (!picture) {
      this.#lost += 1;
      return mark && `<div>${mark}</div>`;
    }
    this.#pictures += 1;
    const file = `picture-${String(this.#pictures)}.${picture.kind}`;
    await this.#output.add(file, picture.content);
    // The size goes with the size of the text, as in a formula.
    const width = box ? `${((box.right - box.left) / this.#flow.size).toFixed(1)}em` : "100%";
    return `<figure>${mark}<img src="${file}" alt="" style="width:${width}"/></figure>`;
  }

  /** The place where a page starts. Each page has one. */
  #page(page: number): string {
    if (this.#pages.has(page)) return "";
    this.#pages.add(page);
    return `<span id="${pageId(page)}"></span>`;
  }

  #inline(content: readonly Inline[], name: string | null, isHeading = false): string {
    return content
      .map((part) => {
        if (part.kind === "page") return this.#page(part.page);
        if (part.kind === "note") return this.#mark(part.note, part.text, name);
        let text = escapeXml(part.text);
        if (part.isItalic) text = `<i>${text}</i>`;
        if (part.isBold && !isHeading) text = `<b>${text}</b>`;
        if (part.shift) {
          const tag = part.shift === "up" ? "sup" : "sub";
          text = `<${tag}>${text}</${tag}>`;
        }
        return text;
      })
      .join("");
  }

  #mark(note: number, label: string, name: string | null): string {
    let id = "";
    if (name && !this.#marks.has(note)) {
      const place = `m-${String(note + 1)}`;
      this.#marks.set(note, `${name}#${place}`);
      id = ` id="${place}"`;
    }
    const target = `${NOTES_NAME}#n-${String(note + 1)}`;
    return `<sup><a${id} epub:type="noteref" href="${target}">${escapeXml(label)}</a></sup>`;
  }

  #note({ label, content }: Note, index: number): string {
    const back = this.#marks.get(index);
    const name = escapeXml(label);
    const start = back ? `<a href="${back}">${name}</a>` : name;
    const text = this.#inline(content, null);
    const dir = FROM_RIGHT.test(text) ? ' dir="auto"' : "";
    return `<aside epub:type="footnote" id="n-${String(index + 1)}"><p class="note"${dir}>${start} ${text}</p></aside>`;
  }
}

/**
 * Writes the pages, the style, the pictures and the notes.
 *
 * @param book - The text, its plan and what the pages say about the book.
 * @param painter - Makes the pictures.
 * @param output - Where the parts go.
 * @param tell - Hears how much is done, from 0 to 1.
 * @returns The pages in their order, and what the new book does not have.
 */
export function writePages(
  book: { readonly flow: Flow; readonly plan: Plan; readonly details: Details },
  painter: Painter,
  output: Output,
  tell: (done: number) => void,
): Promise<{ pages: OutlinePage[]; warnings: Warning[] }> {
  return new PageWriter(book.flow, book.plan, book.details, painter, output).write(tell);
}
