/** The files inside a book: what kind they are, and what their addresses hold. */

/** The ends of the names of the pictures that an EPUB can have here. */
const PICTURES = ["jpg", "png", "gif", "webp", "svg"];

const STARTS: readonly (readonly [end: string, start: string])[] = [
  ["jpg", "\xff\xd8\xff"],
  ["png", "\x89PNG\r\n\x1a\n"],
  ["gif", "GIF8"],
  ["ttf", "\x00\x01\x00\x00"],
  ["ttf", "true"],
  ["otf", "OTTO"],
  ["woff", "wOFF"],
  ["woff2", "wOF2"],
];
/** How far the first element of a drawing can be. */
const DRAWING_START = 1024;

/**
 * Finds what a file is by its first bytes, because books often name them wrong.
 *
 * @param content - The file.
 * @returns The end of its name, or `null` for a kind that the app does not show.
 */
export function kindOf(content: ArrayBuffer): string | null {
  const start = String.fromCharCode(...new Uint8Array(content.slice(0, DRAWING_START)));
  if (start.startsWith("RIFF") && start.slice(8, 12) === "WEBP") return "webp";
  const known = STARTS.find(([, bytes]) => start.startsWith(bytes));
  if (known) return known[0];
  return /^(?:\xef\xbb\xbf)?\s*(?:<\?xml|<!--|<!DOCTYPE svg|<svg)/i.test(start) &&
    /<svg[\s>]/i.test(start)
    ? "svg"
    : null;
}

/** @param kind - The end of a name. @returns Whether it is a picture. */
export function isPicture(kind: string): boolean {
  return PICTURES.includes(kind);
}

/** The files that the parsers made in the memory, by their addresses. */
const made = new Map<string, Blob>();

/**
 * Keeps the files that the parsers make. They only give an address, and the policy of the page
 * refuses to open any address, so this is the way to read them. It must run before the parsers.
 */
export function watchAddresses(): void {
  const create = URL.createObjectURL.bind(URL);
  URL.createObjectURL = (file) => {
    const address = create(file);
    if (file instanceof Blob) made.set(address, file);
    return address;
  };
}

/**
 * Reads the file of an address.
 *
 * @param address - A `blob:` or `data:` address.
 * @returns The content, or `null` when the address goes anywhere else or its data is damaged.
 */
export async function readAddress(address: string): Promise<ArrayBuffer | null> {
  const file = made.get(address);
  if (file) return file.arrayBuffer();
  const [, options, data] = /^data:([^,]*),([^]*)$/.exec(address) ?? [];
  if (options === undefined || !data) return null;
  try {
    if (!options.endsWith(";base64"))
      return new TextEncoder().encode(decodeURIComponent(data)).buffer;
    return Uint8Array.from(atob(data), (letter) => letter.charCodeAt(0)).buffer;
  } catch {
    // One damaged picture must not stop the whole book. The caller counts it as lost.
    return null;
  }
}
