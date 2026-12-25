/** Elements that a page of a book never needs. */
const REMOVED = "script, base, meta[http-equiv], link:not([rel~='stylesheet' i])";

/** Attributes that load a file. After the loader, a file of the book is a `blob:` address. */
const SOURCES = ["src", "srcset", "poster", "data", "background", "action", "formaction", "ping"];

const LOCAL = /^(blob:|data:image\/)/i;
/** Schemes that a link can have. Without a scheme, it goes to another part of the book. */
const LINK = /^(https?:|mailto:|blob:|[^:]*$|[^:]*[/?#])/i;
/** A picture or a part of a drawing, for elements that are not links. */
const PART = /^(blob:|#|data:image\/)/i;

/** An address in a style that is not a file of the book, an image inside the style or a part of a drawing. */
const REMOTE_ADDRESS = /url\(\s*(["']?)(?!blob:|data:|#)[^)]*\)/gi;
const REMOTE_IMPORT = /@import\s+(["'])(?!blob:)[^"']*\1[^;]*;?/gi;

/** A size of the text in a fixed unit, which would ignore the size that the person chose. */
const FIXED_SIZE = /(font-size\s*:\s*)(\d*\.?\d+)(px|pt)\b/gi;
/** What a page calls a normal size, in each fixed unit. */
const NORMAL_SIZE: Readonly<Record<string, number>> = { px: 16, pt: 12 };

function isMarkup(type: string): type is DOMParserSupportedType {
  return ["application/xhtml+xml", "text/html", "image/svg+xml"].includes(type);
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
  return text
    .replace(REMOTE_IMPORT, "")
    .replace(REMOTE_ADDRESS, "none")
    .replace(FIXED_SIZE, scaledSize);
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
