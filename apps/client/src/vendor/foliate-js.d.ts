/** The parts of the vendored `foliate-js` files that the reader uses. */

declare module "*/vendor/foliate-js/epub.js" {
  /** One document in the reading order. */
  export interface EpubSection {
    /** Its path in the archive. */
    readonly id: string;
    readonly linear: string | null;
    readonly size: number;
    /** Gives the address of the page. It is empty when the book does not have it. */
    load: () => Promise<string | null>;
    unload: () => void;
    createDocument(): Promise<Document>;
    /** Gives the path in the archive of a link in this section. */
    resolveHref(href: string): string;
  }

  /** A file that the package lists. */
  export interface ManifestItem {
    /** Its path in the archive. */
    readonly href: string;
    mediaType: string | null;
  }

  /** What the book asks the loader. */
  export interface EpubLoader {
    loadText(path: string): Promise<string | null>;
    loadBlob(path: string): Promise<Blob | null>;
    getSize(path: string): number;
    sha1?(text: string): Promise<Uint8Array>;
  }

  /** The event before a file loads. */
  export interface LoadDetail {
    readonly type: string;
    readonly isScript: boolean;
    allow: boolean;
  }

  /** The event before a file reaches the page. */
  export interface DataDetail {
    readonly name: string;
    data: string | Blob | Promise<string | Blob>;
    type: string;
  }

  export class EPUB {
    constructor(loader: EpubLoader);
    init(): Promise<this>;
    readonly sections: readonly EpubSection[];
    readonly resources: { readonly manifest: readonly ManifestItem[] };
    readonly rendition?: { readonly layout?: string };
    readonly dir?: string;
    readonly transformTarget: EventTarget;
    isExternal(href: string): boolean;
    destroy(): void;
  }
}

declare module "*/vendor/foliate-js/paginator.js" {
  import type { EPUB } from "*/vendor/foliate-js/epub.js";

  /** Where to go: a section, and a place in its document. */
  export interface Target {
    index: number;
    anchor?: number | ((document: Document) => Range | Element | number | null);
  }

  /** What is on the screen after a movement. */
  export interface RelocateDetail {
    readonly reason: string | null;
    readonly range: Range | null;
    readonly index: number;
    readonly fraction: number;
    readonly size?: number;
  }

  export class Paginator extends HTMLElement {
    open(book: EPUB): void;
    goTo(target: Target): Promise<void>;
    prev(distance?: number): Promise<void>;
    next(distance?: number): Promise<void>;
    setStyles(styles: string | readonly [string, string]): void;
    /** Whether the text scrolls, instead of turning pages. */
    readonly scrolled: boolean;
    /** Where the screen starts in the section, in pixels. */
    readonly start: number;
    /** Where the screen ends in the section, in pixels. */
    readonly end: number;
    /** The size of the section, in pixels. */
    readonly viewSize: number;
    getContents(): { index: number; doc: Document }[];
    destroy(): void;
  }
}

declare module "*/vendor/foliate-js/fixed-layout.js" {
  import type { EPUB } from "*/vendor/foliate-js/epub.js";
  import type { Target } from "*/vendor/foliate-js/paginator.js";

  export class FixedLayout extends HTMLElement {
    open(book: EPUB): void;
    goTo(target: Target): Promise<void>;
    prev(distance?: number): Promise<void>;
    next(distance?: number): Promise<void>;
    getContents(): { index: number; doc: Document }[];
    destroy(): void;
  }
}
