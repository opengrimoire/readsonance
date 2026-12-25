import type { Locator } from "../reader/locator.ts";

/** A book in the library. */
export interface BookEntry {
  readonly id: string;
  readonly title: string | null;
  readonly authors: readonly string[];
  readonly language: string | null;
  /** How much of the text is read, from 0 to 1, or `null` when the book was never opened. */
  readonly progress: number | null;
  readonly cover: boolean;
}

/** Why a command failed. Each code has a text in the catalogs. */
export const ERROR_CODES = [
  "not-a-book",
  "protected",
  "too-large",
  "file",
  "unknown-book",
  "request",
  "internal",
] as const;

/** One of the {@link ERROR_CODES}. */
export type ErrorCode = (typeof ERROR_CODES)[number];

/** An error of the backend that the interface can explain. */
export class BackendError extends Error {
  /** What kind of error it is. */
  readonly code: ErrorCode;

  /**
   * @param code - What kind of error it is.
   * @param detail - The technical reason.
   */
  constructor(code: ErrorCode, detail: string) {
    super(detail);
    this.name = "BackendError";
    this.code = code;
  }
}

/** What happened with one file that the person added. */
export interface AddedFile {
  /** The name of the file. */
  readonly name: string;
  /** The ID of the book, or `null` when it failed. */
  readonly book: string | null;
  /** Whether the library did not have the book. */
  readonly new: boolean;
  readonly error: { readonly code: ErrorCode; readonly detail: string } | null;
}

/** A section of a book, as Rust counts it. */
export interface SectionEntry {
  /** Its path in the archive. */
  readonly path: string;
  /** Its number of counted characters. */
  readonly length: number;
}

/** An entry of the table of contents. */
export interface Chapter {
  readonly title: string;
  /** How deep it is, from 0. */
  readonly depth: number;
  readonly start: Locator;
}

/** What the reader needs to show a book. */
export interface OpenedBook {
  readonly sections: readonly SectionEntry[];
  readonly chapters: readonly Chapter[];
  /** All files of the archive. */
  readonly files: readonly { readonly path: string; readonly size: number }[];
  /** The last place on this device. */
  readonly place: Locator | null;
}

/** A result of the search. */
export interface Found {
  readonly start: Locator;
  /** How many counted characters it has. */
  readonly length: number;
  readonly before: string;
  readonly text: string;
  readonly after: string;
}

/** What an analysis is about. */
export type Subject = "book" | "music";

/** What one of the analyses does now. */
export type AnalysisStatus =
  | { readonly state: "idle" | "stopped" | "complete" }
  | {
      readonly state: "needs-model";
      /** Size of the download. */
      readonly bytes: number;
      /** The person already said no, so the app does not ask again. */
      readonly declined: boolean;
    }
  | { readonly state: "downloading"; readonly done: number; readonly total: number }
  /** `done` is the part that is analyzed, from 0 to 1. A waiting one continues after the other. */
  | { readonly state: "working" | "waiting"; readonly done: number }
  | {
      readonly state: "failed";
      readonly problem: "download" | "disk" | "model" | "content";
      readonly detail: string;
    };

/** The groups of choices that the backend keeps. */
export type SettingName = "reading" | "interface";

/** Stops a subscription. */
export type Unsubscribe = () => void;

/** Everything that the interface asks from the app. The tests use another implementation. */
export interface Backend {
  listBooks(): Promise<readonly BookEntry[]>;
  /** Lets the person choose files. The result is empty when they choose nothing. */
  chooseBooks(): Promise<readonly AddedFile[]>;
  removeBook(id: string): Promise<void>;
  cover(id: string): Promise<Blob | null>;
  /** The file that the person opened together with the app. */
  openedWith(): Promise<AddedFile | null>;

  /**
   * Opens a book, and closes the one before.
   *
   * @param id - The book.
   * @param session - A number from `newSession`. An older one than the last does nothing and fails.
   */
  openBook(id: string, session: number): Promise<OpenedBook>;
  /** Closes the book of a session. Nothing happens when a newer one is open. */
  closeBook(session: number): Promise<void>;
  readText(id: string, path: string): Promise<string | null>;
  readFile(id: string, path: string): Promise<ArrayBuffer | null>;
  /**
   * Stores what the page shows. The music follows it too.
   *
   * @param id - The book.
   * @param place - The first text on the page.
   * @param end - The offset after the last text on the page, in the same section.
   */
  savePlace(id: string, place: Locator, end: number): Promise<void>;
  /** Finds a place in the whole book, when the text of its section changed. */
  resolvePlace(id: string, place: Locator): Promise<Locator | null>;
  search(id: string, query: string): Promise<readonly Found[]>;
  openLink(address: string): Promise<void>;

  analysisStatus(subject: Subject): Promise<AnalysisStatus>;
  /** Continues an analysis. It downloads the model when it is missing. */
  resumeAnalysis(subject: Subject): Promise<void>;
  /** Stops an analysis or its download until the person continues it. */
  stopAnalysis(subject: Subject): Promise<void>;
  /** Tells each change of an analysis. */
  onAnalysisChanged(
    subject: Subject,
    listener: (status: AnalysisStatus) => void,
  ): Promise<Unsubscribe>;

  /** Reads choices. The caller checks them, because an older version can have written them. */
  readSetting(name: SettingName): Promise<unknown>;
  saveSetting(name: SettingName, value: object): Promise<void>;

  /** Tells when files that the person dropped on the window were added. */
  onBooksAdded(listener: (files: readonly AddedFile[]) => void): Promise<Unsubscribe>;
  /** Tells when files are over the window, and when they leave it. */
  onFilesOver(listener: (over: boolean) => void): Promise<Unsubscribe>;
}
