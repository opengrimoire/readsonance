import type { Box } from "./page.ts";

/** Text with one style. */
export interface Words {
  readonly kind: "words";
  readonly text: string;
  readonly isBold: boolean;
  readonly isItalic: boolean;
  /** Whether the text is over or under the line, as in a formula. */
  readonly shift: "up" | "down" | null;
}

/** A place in the text that belongs to a note. */
export interface NoteMark {
  readonly kind: "note";
  readonly text: string;
  /** The place of the note in the list of the book. */
  readonly note: number;
}

/** The place where a page of the original starts. All the pages here count from 0. */
export interface PageStart {
  readonly kind: "page";
  readonly page: number;
}

export type Inline = Words | NoteMark | PageStart;

/** A part of the book with text. */
export interface TextBlock {
  readonly kind: "heading" | "paragraph" | "caption";
  /** How deep a heading is, from 1. It is 0 for the others. */
  readonly level: number;
  readonly content: readonly Inline[];
}

/** A part of a page that stays as a picture. */
export interface PictureBlock {
  readonly kind: "picture";
  readonly page: number;
  readonly box: Box;
}

/** A page that the converter cannot read, so it stays as a picture. */
export interface WholePage {
  readonly kind: "whole-page";
  readonly page: number;
}

export type Block = TextBlock | PictureBlock | WholePage;

/** A note of the book, which is outside the normal reading. */
export interface Note {
  /** The number or the sign of the note, as the book writes it. */
  readonly label: string;
  readonly content: readonly Inline[];
}

/** The text of a file in its reading order. */
export interface Flow {
  /** The size of most of the text, in points. */
  readonly size: number;
  readonly blocks: readonly Block[];
  readonly notes: readonly Note[];
}

/** @returns The text of a block, without the marks of its notes. */
export function plainText(content: readonly Inline[]): string {
  return content.map((part) => (part.kind === "words" ? part.text : "")).join("");
}
