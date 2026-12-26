import { filterAddresses, hasLongSpace } from "./css.ts";

/** Elements that a page of a book never needs. */
const REMOVED = "script, base, meta[http-equiv], link:not([rel~='stylesheet' i])";

/** Attributes that load a file. After the loader, a file of the book is a `blob:` address. */
const SOURCES = ["src", "srcset", "poster", "data", "background", "action", "formaction", "ping"];

const LOCAL = /^(blob:|data:image\/)/i;
/** Schemes that a link can have. Without a scheme, it goes to another part of the book. */
const LINK = /^(https?:|mailto:|blob:|[^:]*$|[^:]*[/?#])/i;
/** A picture or a part of a drawing, for elements that are not links. */
const PART = /^(blob:|#|data:image\/)/i;

/** An address that a style can have: a file of the book, a file inside the style or a part of a drawing. */
const STYLE_ADDRESS = /^(blob:|data:|#)/i;
const REMOTE_IMPORT = /@import\s*(["'])(?!blob:)[^"']*\1[^;]*;?/gi;
/** The loader changes these parts of a page. Only a page with them needs care before. */
const PARTS_WITH_ADDRESSES = /\bstyle\b|srcset|:href|<\?xml-/i;
const XLINK = "http://www.w3.org/1999/xlink";
/** A longer style is not from a real book. */
const MAX_STYLE = 8_000_000;

/** A size of the text in a fixed unit, which would ignore the size that the person chose. */
const FIXED_SIZE = /(font-size\s*:\s*)(\d{1,6}(?:\.\d{1,10})?|\.\d{1,10})(px|pt)\b/gi;
/** What a page calls a normal size, in each fixed unit. */
const NORMAL_SIZE: Readonly<Record<string, number>> = { px: 16, pt: 12 };

/** @param type - A media type. @returns Whether the layout can show it as a page. */
export function isMarkup(type: string): type is DOMParserSupportedType {
  return ["application/xhtml+xml", "text/html", "image/svg+xml"].includes(type);
}

/** Types that a web view shows without running anything, once `cleanFile` cleaned the markup. */
const SAFE_TYPE = /^(image|audio|video|font)\/|^text\/css$|^application\/(x-)?font/i;

/**
 * Gives a file of a book a type that cannot run code. A frame would show any other XML file as a
 * page, and guess the type of a file that has none.
 */
export function safeType(type: string): string {
  return isMarkup(type) || SAFE_TYPE.test(type) ? type : "text/plain";
}

function isBadAttribute(element: Element, name: string, value: string): boolean {
  if (name.startsWith("on") || name === "srcdoc" || name === "target") return true;
  if (SOURCES.includes(name)) return !LOCAL.test(value);
  if (name !== "href") return false;
  return !(["a", "area"].includes(element.localName) ? LINK : PART).test(value);
}

function scaledSize(size: string, start: string, value: string, unit: string): string {
  const normal = NORMAL_SIZE[unit.toLowerCase()];
  return normal ? `${start}${String(Number(value) / normal)}rem` : size;
}

function cleanStyle(text: string): string {
  return filterAddresses(text.replace(REMOTE_IMPORT, ""), (address) =>
    STYLE_ADDRESS.test(address),
  ).replace(FIXED_SIZE, scaledSize);
}

function cleanMarkup(page: Document): void {
  for (const element of page.querySelectorAll(REMOVED)) element.remove();
  for (const element of page.querySelectorAll("*")) {
    for (const attribute of Array.from(element.attributes)) {
      if (isBadAttribute(element, attribute.localName.toLowerCase(), attribute.value.trim())) {
        element.removeAttributeNode(attribute);
      }
    }
    if (element.localName === "style") element.textContent = cleanStyle(element.textContent);
    const inline = element.getAttribute("style");
    if (inline) element.setAttribute("style", cleanStyle(inline));
  }
}

/**
 * Puts the content of a file inside a page with a body. The page layout stops without an end on a
 * section that has no body, such as a drawing.
 */
function withBody(content: Document): Document {
  const page = document.implementation.createHTMLDocument();
  page.body.append(page.adoptNode(content.documentElement));
  return page;
}

/** A file of a book that is ready for the web view. */
export interface CleanFile {
  readonly text: string;
  readonly type: string;
}

/**
 * Removes what can run code or call another computer from a file of a book.
 *
 * The content policy of the app already blocks all of it. This is a second wall, for a web view
 * with a mistake. The text does not change, so the positions stay the same.
 *
 * It also turns the fixed sizes of the text into relative ones, so that the person can change them.
 *
 * @param text - A page or a style.
 * @param type - Its media type. Other types return without changes.
 * @param isSection - If the file is a section of the book, which always gets a body.
 */
export function cleanFile(text: string, type: string, isSection: boolean): CleanFile {
  if (type === "text/css") return { text: cleanStyle(text), type };
  if (!isMarkup(type)) return { text, type };
  const page = new DOMParser().parseFromString(text, type);
  cleanMarkup(page);
  const hasBody = page.querySelector(":root > body, :root > frameset") !== null;
  const serializer = new XMLSerializer();
  if (hasBody || !isSection) return { text: serializer.serializeToString(page), type };
  return { text: serializer.serializeToString(withBody(page)), type: "application/xhtml+xml" };
}

/**
 * Removes the addresses that would make the loader slow, and protects the links of drawings. Says whether the page changed.
 */
function prepareMarkup(page: Document): boolean {
  let hasChanged = false;
  const tidy = (text: string, save: (tidied: string) => void): void => {
    const tidied = filterAddresses(text, () => true);
    if (tidied === text) return;
    save(tidied);
    hasChanged = true;
  };
  for (const element of page.querySelectorAll("style")) {
    tidy(element.textContent, (text) => (element.textContent = text));
  }
  for (const element of page.querySelectorAll("[style]")) {
    tidy(element.getAttribute("style") ?? "", (text) => {
      element.setAttribute("style", text);
    });
  }
  for (const element of page.querySelectorAll("[srcset]")) {
    if (!hasLongSpace(element.getAttribute("srcset") ?? "")) continue;
    element.removeAttribute("srcset");
    hasChanged = true;
  }
  // The loader would load the other page as if it was a picture.
  for (const link of page.querySelectorAll("a:not([href])")) {
    const address = link.getAttributeNS(XLINK, "href");
    if (address === null) continue;
    link.removeAttributeNS(XLINK, "href");
    link.setAttribute("href", address);
    hasChanged = true;
  }
  for (const node of Array.from(page.childNodes)) {
    if (!(node instanceof ProcessingInstruction) || !hasLongSpace(node.data)) continue;
    node.remove();
    hasChanged = true;
  }
  return hasChanged;
}

/**
 * Prepares a file of a book for the loader, which would take minutes with some hostile addresses.
 * A normal file does not change.
 *
 * @param text - A page or a style.
 * @param type - Its media type.
 */
export function prepareFile(text: string, type: string): string {
  if (type === "text/css") {
    if (text.length > MAX_STYLE) throw new Error("A style is too long");
    return filterAddresses(text, () => true);
  }
  if (!isMarkup(type) || !PARTS_WITH_ADDRESSES.test(text)) return text;
  const parser = new DOMParser();
  let page = parser.parseFromString(text, type);
  // The loader also reads a page with a mistake as HTML.
  if (page.querySelector("parsererror")) page = parser.parseFromString(text, "text/html");
  return prepareMarkup(page) ? new XMLSerializer().serializeToString(page) : text;
}
