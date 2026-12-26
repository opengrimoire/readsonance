/** Turns the documents that the parsers make into strict pages of an EPUB. */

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
/** Characters that XML does not allow, also when they are written as numbers. */
const WRONG =
  // eslint-disable-next-line no-control-regex -- These characters are what it looks for.
  /[\0-\x08\x0b\x0c\x0e-\x1f\ufffe\uffff]|&#(?:x0*(?:[0-8bcef]|1[0-9a-f])|0*(?:[0-8]|1[124-9]|2\d|3[01]));/gi;

/** @param page - A document. @returns Whether it has text or a picture. */
export function hasContent(page: Document): boolean {
  const body = page.querySelector("body") ?? page.documentElement;
  return /\S/.test(body.textContent) || body.querySelector("img") !== null;
}

/**
 * Replaces the drawings that only hold a picture, such as many covers, with the picture.
 *
 * @param page - A document. It changes.
 */
export function inlinePictures(page: Document): void {
  for (const drawing of page.querySelectorAll("svg")) {
    const picture = drawing.querySelector("image");
    const address = picture?.getAttributeNS(XLINK, "href") ?? picture?.getAttribute("href");
    if (address) {
      const image = page.createElementNS(XHTML, "img");
      image.setAttribute("src", address);
      drawing.replaceWith(image);
    } else drawing.remove();
  }
}

/** Puts the content of an element in its place. */
function unwrap(element: Element): void {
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
 * @param page - A tidy document. Its content moves away.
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
  if (book.language) root.setAttribute("lang", book.language);
  const head = add(root, "head");
  add(head, "title").textContent = book.title ?? "";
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
  while (source.firstChild) {
    const node = source.firstChild;
    if (node instanceof ProcessingInstruction || node instanceof Comment) node.remove();
    else body.append(result.adoptNode(node));
  }
  const text = new XMLSerializer().serializeToString(result);
  return `<?xml version="1.0" encoding="UTF-8"?>\n${text.replace(WRONG, "").toWellFormed()}\n`;
}
