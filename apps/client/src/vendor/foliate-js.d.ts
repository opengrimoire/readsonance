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

declare module "*/vendor/foliate-js/fb2.js" {
  /** An entry of the table of contents. */
  export interface Fb2Entry {
    readonly label: string;
    readonly href: string;
    readonly subitems: readonly Fb2Entry[] | null;
  }

  /** A book in the FB2 format. */
  export interface Fb2Book {
    readonly metadata: {
      readonly title: string;
      readonly language: string;
      readonly author: readonly { readonly name: string }[];
    };
    readonly sections: readonly {
      readonly linear: "no" | undefined;
      createDocument(): Document;
    }[];
    readonly toc: readonly Fb2Entry[];
    resolveHref(href: string): {
      readonly index: number | undefined;
      readonly anchor: (page: Document) => Element | null;
    };
  }

  export function makeFB2(file: Blob): Promise<Fb2Book>;
}

declare module "*/vendor/foliate-js/mobi.js" {
  /** An entry of the table of contents. */
  export interface MobiEntry {
    readonly label: string;
    readonly href: string;
    readonly subitems?: readonly MobiEntry[] | null;
  }

  /** The place of a link. */
  export interface MobiPlace {
    readonly index: number;
    readonly anchor: (page: Document) => Element | null;
  }

  /** A book in the old or in the new format of Kindle. */
  export interface MobiBook {
    readonly metadata: {
      readonly title?: string;
      readonly author?: readonly string[];
      /** One, or a list from the additional data of the file. */
      readonly language?: string | readonly string[];
    };
    /** A section without `load` is empty. */
    readonly sections: readonly { readonly load?: () => Promise<string> }[];
    readonly toc?: readonly MobiEntry[] | null;
    getCover(): Promise<Blob | undefined>;
    resolveHref(href: string): MobiPlace | undefined | Promise<MobiPlace | undefined>;
  }

  export class MOBI {
    constructor(options: { unzlib: (content: Uint8Array) => Uint8Array });
    /** The headers of the book that is open. */
    headers: {
      readonly palmdoc: { readonly compression: number };
      readonly mobi: {
        /** The record with the codes, how many records it and the phrases have. */
        readonly huffcdic: number;
        readonly numHuffcdic: number;
        readonly trailingFlags: number;
      };
    };
    loadRecord(index: number): Promise<ArrayBuffer>;
    /** Gives a part of the text, open. */
    loadText(index: number): Promise<Uint8Array>;
    open(file: Blob): Promise<MobiBook>;
  }
}

declare module "*/vendor/foliate-js/vendor/fflate.js" {
  export function unzlibSync(
    content: Uint8Array,
    options: { readonly out: Uint8Array },
  ): Uint8Array;
}
