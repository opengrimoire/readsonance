/** Turns the documents that the parsers make into strict pages of an EPUB. */
import { validText } from "./text.ts";

const XHTML = "http://www.w3.org/1999/xhtml";
const XLINK = "http://www.w3.org/1999/xlink";
const EPUB = "http://www.idpf.org/2007/ops";

/** Elements that go away with everything inside. */
const DROPPED =
  "script, style, link, meta, title, base, template, iframe, frame, object, embed, audio, video, source, track, canvas, input, button, select, textarea, noscript";
/** Elements that stay. Of any other, only the content stays. */
const KEPT = new Set(
  (
    "a abbr address area article aside b bdi bdo big blockquote br caption center cite code col " +
    "colgroup dd del dfn div dl dt em figcaption figure font footer h1 h2 h3 h4 h5 h6 header hr i " +
    "img ins kbd li main map mark nav ol p pre q rp rt ruby s samp section small span strike strong " +
    "sub sup table tbody td tfoot th thead time tr tt u ul var wbr"
  ).split(" "),
);
/** Attributes that stay. */
const ATTRIBUTES = new Set(
  "align alt class colspan coords dir height href id lang rowspan shape size src start style title type valign value width".split(
    " ",
  ),
);

/** What shows something in a drawing, other than pictures and text. */
const SHAPES = "path, rect, circle, ellipse, line, polyline, polygon, use";
/** What can hide an address in a style of one element. */
const ADDRESS = /url\s*\(|image-set|\\/i;

/**
 * Leaves only elements and text that XML can write. After this, the text of the page and its markup
 * cannot mix.
 *
 * @param page - A document. It changes.
 */
export function clean(page: Document): void {
  const walker = page.createTreeWalker(page);
  const nodes: Node[] = [];
  while (walker.nextNode()) nodes.push(walker.currentNode);
  for (const node of nodes) {
    if (node instanceof CDATASection) node.replaceWith(page.createTextNode(validText(node.data)));
    else if (node instanceof Text) {
      const text = validText(node.data);
      if (text !== node.data) node.data = text;
    } else if (node instanceof Comment || node instanceof ProcessingInstruction) node.remove();
    else if (node instanceof Element) {
      for (const attribute of node.attributes) {
        const value = validText(attribute.value);
        if (value !== attribute.value) attribute.value = value;
      }
    }
  }
}

/** @param page - A document. @returns Whether it has text or a picture. */
export function hasContent(page: Document): boolean {
  const body = page.querySelector("body") ?? page.documentElement;
  return /\S/.test(body.textContent) || body.querySelector("img") !== null;
}

/**
 * Replaces the drawings with their pictures and their text. Many covers are a drawing with only a
 * picture.
 *
 * @param page - A document. It changes.
 * @returns How many drawings had only shapes, which are lost.
 */
export function inlinePictures(page: Document): number {
  let lost = 0;
  for (const drawing of page.querySelectorAll("svg")) {
    const parts: Element[] = [];
    for (const part of drawing.querySelectorAll("image, text")) {
      if (part.localName === "text") {
        const text = page.createElementNS(XHTML, "span");
        text.textContent = ` ${part.textContent} `;
        parts.push(text);
        continue;
      }
      const address = part.getAttributeNS(XLINK, "href") ?? part.getAttribute("href");
      if (!address) continue;
      const image = page.createElementNS(XHTML, "img");
      image.setAttribute("src", address);
      parts.push(image);
    }
    const hasPicture = parts.some(({ localName }) => localName === "img");
    if (!hasPicture && drawing.querySelector(SHAPES)) lost += 1;
    drawing.replaceWith(...parts);
  }
  return lost;
}

/** Puts the content of an element in its place. A link can go to the element, so its ID stays. */
function unwrap(element: Element): void {
  if (element.id) {
    const place = element.ownerDocument.createElementNS(XHTML, "span");
    place.id = element.id;
    element.before(place);
  }
  while (element.firstChild) element.before(element.firstChild);
  element.remove();
}

/**
 * Leaves only what a page of a book needs. The text does not change.
 *
 * @param page - A document. It changes.
 */
export function tidy(page: Document): void {
  for (const element of page.querySelectorAll(DROPPED)) element.remove();
  const body = page.querySelector("body");
  for (const element of page.querySelectorAll("*")) {
    if (ADDRESS.test(element.getAttribute("style") ?? "")) element.removeAttribute("style");
    if (element === page.documentElement || element === body || element.localName === "head") {
      continue;
    }
    if (!KEPT.has(element.localName) || element.namespaceURI !== XHTML) {
      unwrap(element);
      continue;
    }
    for (const attribute of Array.from(element.attributes)) {
      const isNote = attribute.namespaceURI === EPUB && attribute.localName === "type";
      if (!isNote && (attribute.prefix || !ATTRIBUTES.has(attribute.name))) {
        element.removeAttributeNode(attribute);
      }
    }
  }
}

/**
 * Writes a page.
 *
 * @param page - A clean and tidy document. Its content moves away.
 * @param styles - The names of its styles.
 * @param book - The title and the language of the book.
 * @returns The text of the page, which is valid XML.
 */
export function toPage(
  page: Document,
  styles: readonly string[],
  book: { readonly title: string | null; readonly language: string | null },
): string {
  const result = document.implementation.createDocument(XHTML, "html");
  const add = (parent: Element, name: string): Element =>
    parent.appendChild(result.createElementNS(XHTML, name));
  const root = result.documentElement;
  if (book.language) root.setAttribute("lang", validText(book.language));
  const head = add(root, "head");
  add(head, "title").textContent = validText(book.title ?? "");
  for (const style of styles) {
    const link = add(head, "link");
    link.setAttribute("rel", "stylesheet");
    link.setAttribute("href", style);
  }
  const body = add(root, "body");
  const source = page.querySelector("body") ?? page.documentElement;
  for (const name of ["id", "class", "style", "dir", "lang"]) {
    const value = source.getAttribute(name);
    if (value) body.setAttribute(name, value);
  }
  while (source.firstChild) body.append(result.adoptNode(source.firstChild));
  const text = new XMLSerializer().serializeToString(result);
  return `<?xml version="1.0" encoding="UTF-8"?>\n${text}\n`;
}
