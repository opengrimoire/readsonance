/** The messages between the app and the frame that converts a file. */

/** The formats that the frame converts, as Rust names them. */
export type SourceFormat = "fb2" | "mobi" | "pdf";

/**
 * The number of the converters. It goes up when the same file gives another text, so that the app
 * knows which books came from an older one.
 */
export const CONVERTER_VERSION = 1;

/** The file to convert. It is the first message, and it brings the port for all the others. */
export interface Order {
  /** A new book, or pictures of the pages of a PDF file, which the frame then makes one by one. */
  readonly wants: "book" | "pages";
  readonly format: SourceFormat;
  readonly content: ArrayBuffer;
}

/** A document in the reading order. */
export interface OutlinePage {
  readonly name: string;
  /** Whether it is outside the normal reading, such as notes. */
  readonly aside: boolean;
}

/** An entry of the table of contents. */
export interface OutlineEntry {
  readonly title: string;
  /** How deep it is, from 0. */
  readonly depth: number;
  /** The name of a page, with or without `#` and an ID. */
  readonly target: string;
}

/** What the converter says about the whole book, as `Outline` in Rust. */
export interface Outline {
  readonly title: string | null;
  readonly authors: readonly string[];
  readonly language: string | null;
  /** The name of the picture of the cover. */
  readonly cover: string | null;
  readonly pages: readonly OutlinePage[];
  readonly contents: readonly OutlineEntry[];
}

/** Something that the new book does not have as the original. */
export interface Warning {
  /** Pages that are a picture, or pictures that are not in the book. */
  readonly kind: "picture-pages" | "lost-pictures";
  readonly count: number;
}

/** Why a file has no conversion. */
export type FailureReason = "damaged" | "too-large" | "password" | "no-text" | "internal";

/** What the frame says. After a `part` it waits for an answer, which has no content. */
export type Report =
  | { readonly kind: "part"; readonly name: string; readonly content: ArrayBuffer }
  /** How much is done, from 0 to 1. */
  | { readonly kind: "progress"; readonly done: number }
  | { readonly kind: "end"; readonly outline: Outline; readonly warnings: readonly Warning[] }
  | { readonly kind: "failed"; readonly reason: FailureReason; readonly detail: string };

/** What the frame says when the app wants pages. The app sends the number of each page, from 0. */
export type PageReport =
  /** The file is open. */
  | { readonly kind: "open"; readonly pages: number }
  | { readonly kind: "page"; readonly page: number; readonly picture: Picture | null }
  | Extract<Report, { kind: "failed" }>;

/** A picture of a page, or of a part of one. */
export interface Picture {
  /** The end of its name. */
  readonly kind: "png" | "jpg";
  readonly content: ArrayBuffer;
}

/** A file that a converter cannot convert. */
export class ConversionError extends Error {
  /** Why, for the person. */
  readonly reason: FailureReason;

  /**
   * @param reason - Why, for the person.
   * @param detail - Why, for the log.
   */
  constructor(reason: FailureReason, detail: string) {
    super(detail);
    this.name = "ConversionError";
    this.reason = reason;
  }
}
