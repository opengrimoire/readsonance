import type { PDFPageProxy } from "pdfjs-dist/legacy/build/pdf.mjs";
import { AnnotationMode, normalizeUnicode, OPS } from "pdfjs-dist/legacy/build/pdf.mjs";

import { readSigns } from "./accents.ts";
import { SoftHyphens } from "./hyphens.ts";
import type { Box, FontLook, PageContent, Shape, TextItem } from "./page.ts";
import { around, shared } from "./page.ts";

/** A change of coordinates, as a PDF file writes it. */
type Matrix = readonly [number, number, number, number, number, number];

/** How far a letter goes over and under its line, for a size of 1. */
const RISE = 0.74;
const FALL = 0.22;
/** A line that goes up or down more than this is not horizontal. */
const MOST_SLOPE = 0.05;
/** A shape thinner than this is a line. */
const THIN = 3;
/** A path with more steps than a rectangle is a part of a drawing. */
const RECTANGLE_STEPS = 6;
const WHITE = "#ffffff";

const BOLD = /bold|black|heavy|semibold|demi(?!-?ital)|[-,]medi(?!um)|cmbx|cmb\d|\bbd\b|-bd/i;
const ITALIC = /ital|obli|cmti|cmsl|slant|[-,]it\b/i;
const MATH = /^(cm(mi|sy|ex|bsy)|mt(mi|sy|ex)|msam|msbm|eu[fr]m|rsfs|symbol)|math/i;

function multiply(outer: Matrix, inner: Matrix): Matrix {
  const [a, b, c, d, e, f] = outer;
  const [g, h, i, j, k, l] = inner;
  return [
    a * g + c * h,
    b * g + d * h,
    a * i + c * j,
    b * i + d * j,
    a * k + c * l + e,
    b * k + d * l + f,
  ];
}

function transform([a, b, c, d, e, f]: Matrix, box: Box): Box {
  const xs = [box.left, box.right];
  const ys = [box.top, box.bottom];
  return around(
    xs.flatMap((x) =>
      ys.map((y) => {
        const left = a * x + c * y + e;
        const top = b * x + d * y + f;
        return { left, top, right: left, bottom: top };
      }),
    ),
  );
}

function toMatrix(value: unknown): Matrix | null {
  if (!Array.isArray(value) && !ArrayBuffer.isView(value)) return null;
  const numbers = Array.from(value as ArrayLike<unknown>, Number);
  const [a, b, c, d, e, f] = numbers;
  if (numbers.length < 6 || numbers.some((number) => !Number.isFinite(number))) return null;
  return [a ?? 1, b ?? 0, c ?? 0, d ?? 1, e ?? 0, f ?? 0];
}

/** Reads the name of a font. The operators of the page must be there before. */
function lookOf(page: PDFPageProxy, id: string): FontLook {
  const font: unknown = page.commonObjs.has(id) ? page.commonObjs.get(id) : null;
  const name =
    typeof font === "object" && font !== null && "name" in font && typeof font.name === "string"
      ? font.name.replace(/^[A-Z]{6}\+/, "")
      : "";
  return { isBold: BOLD.test(name), isItalic: ITALIC.test(name), isMath: MATH.test(name) };
}

type Operators = Awaited<ReturnType<PDFPageProxy["getOperatorList"]>>;

interface State {
  readonly matrix: Matrix;
  readonly clip: Box;
  readonly fill: string;
}

const UNIT: Box = { left: 0, top: 0, right: 1, bottom: 1 };

/** Follows the operators of a page and finds what is not text. */
class ShapeReader {
  readonly shapes: Shape[] = [];
  readonly #stack: State[] = [];
  #state: State;
  #isClipping = false;

  constructor(matrix: Matrix, page: Box) {
    this.#state = { matrix, clip: page, fill: "" };
  }

  read(operator: number, values: readonly unknown[]): void {
    switch (operator) {
      case OPS.save:
      case OPS.beginGroup:
        this.#stack.push(this.#state);
        break;
      case OPS.restore:
      case OPS.endGroup:
      case OPS.paintFormXObjectEnd:
        this.#state = this.#stack.pop() ?? this.#state;
        break;
      case OPS.transform:
        this.#move(values);
        break;
      case OPS.paintFormXObjectBegin:
        this.#stack.push(this.#state);
        this.#move(values[0]);
        break;
      case OPS.setFillRGBColor:
        this.#state = { ...this.#state, fill: String(values[0]) };
        break;
      case OPS.clip:
      case OPS.eoClip:
        this.#isClipping = true;
        break;
      case OPS.constructPath:
        this.#path(values);
        break;
      case OPS.paintImageXObject:
      case OPS.paintInlineImageXObject:
      case OPS.paintImageMaskXObject:
        this.#add("picture", UNIT);
        break;
      case OPS.paintImageXObjectRepeat:
        this.#repeat(values);
        break;
      case OPS.shadingFill:
        this.#add("frame", null);
        break;
    }
  }

  #move(value: unknown): void {
    const matrix = toMatrix(value);
    if (matrix) this.#state = { ...this.#state, matrix: multiply(this.#state.matrix, matrix) };
  }

  /** Adds a shape in the coordinates of now. Without a box it fills all that it can. */
  #add(kind: Shape["kind"], box: Box | null): void {
    const { matrix, clip } = this.#state;
    const place = box ? shared(transform(matrix, box), clip) : clip;
    if (place.right < place.left || place.bottom < place.top) return;
    this.shapes.push({ kind, ...place });
  }

  #repeat([, width, height, places]: readonly unknown[]): void {
    if (!Array.isArray(places) && !ArrayBuffer.isView(places)) return;
    const numbers = Array.from(places as ArrayLike<unknown>, Number);
    for (let index = 0; index + 1 < numbers.length; index += 2) {
      const [left = 0, top = 0] = numbers.slice(index, index + 2);
      const [right, bottom] = [left + Number(width), top + Number(height)];
      this.#add(
        "picture",
        around([{ left, top, right: left, bottom: top }, corner(right, bottom)]),
      );
    }
  }

  #path([operator, steps, limits]: readonly unknown[]): void {
    const box = toBox(limits);
    if (box) {
      const isSeen =
        operator !== OPS.endPath &&
        !((operator === OPS.fill || operator === OPS.eoFill) && this.#state.fill === WHITE);
      if (isSeen) this.#add(this.#kindOf(box, steps), box);
      if (this.#isClipping) {
        const { matrix, clip } = this.#state;
        this.#state = { ...this.#state, clip: shared(clip, transform(matrix, box)) };
      }
    }
    this.#isClipping = false;
  }

  #kindOf(box: Box, steps: unknown): Shape["kind"] {
    const { left, top, right, bottom } = transform(this.#state.matrix, box);
    if (right - left < THIN || bottom - top < THIN) return "rule";
    const path: unknown = Array.isArray(steps) ? steps[0] : null;
    const count = countSteps(path);
    return count.curves > 0 || count.all > RECTANGLE_STEPS ? "drawing" : "frame";
  }
}

function corner(right: number, bottom: number): Box {
  return { left: right, top: bottom, right, bottom };
}

function toBox(limits: unknown): Box | null {
  if (!Array.isArray(limits) && !ArrayBuffer.isView(limits)) return null;
  const [left, top, right, bottom] = Array.from(limits as ArrayLike<unknown>, Number);
  if (left === undefined || top === undefined || right === undefined || bottom === undefined) {
    return null;
  }
  const box = { left, top, right, bottom };
  return Object.values(box).every(Number.isFinite) ? box : null;
}

/** Counts the steps of a path of PDF.js: a number that says what it is, and then its points. */
function countSteps(path: unknown): { all: number; curves: number } {
  const count = { all: 0, curves: 0 };
  if (!Array.isArray(path) && !ArrayBuffer.isView(path)) return count;
  const numbers = path as ArrayLike<unknown>;
  for (let index = 0; index < numbers.length;) {
    const step = Number(numbers[index]);
    const points = [2, 2, 6, 4, 0][step];
    if (points === undefined) break;
    count.all += 1;
    if (step === 2 || step === 3) count.curves += 1;
    index += points + 1;
  }
  return count;
}

/** The way of drawing text that leaves nothing to see. */
const INVISIBLE = 3;

/** Whether most of the text is invisible. A scan has such text over its picture, to find words. */
function isScan({ fnArray, argsArray }: Operators): boolean {
  let mode = 0;
  const modes: number[] = [];
  let shown = 0;
  let hidden = 0;
  fnArray.forEach((operator, index) => {
    if (operator === OPS.save) modes.push(mode);
    else if (operator === OPS.restore) mode = modes.pop() ?? mode;
    else if (operator === OPS.setTextRenderingMode)
      mode = Number((argsArray[index] as readonly unknown[] | null)?.[0]);
    else if (operator === OPS.showText) {
      if (mode === INVISIBLE) hidden += 1;
      else shown += 1;
    }
  });
  return hidden > shown;
}

/** The text of a piece as a person sees it. */
function textOf(text: string, isMath: boolean): string {
  const whole = normalizeUnicode(text) as string;
  return isMath ? readSigns(whole) : whole;
}

/**
 * Reads the text and the shapes of a page.
 *
 * @param page - The page of PDF.js.
 * @returns Its content, in the coordinates that a person sees.
 */
export async function readPage(page: PDFPageProxy): Promise<PageContent> {
  const view = page.getViewport({ scale: 1 });
  const { width, height } = view;
  const matrix = toMatrix(view.transform);
  if (!matrix) throw new Error("The page has no size");
  const edges: Box = { left: 0, top: 0, right: width, bottom: height };
  const operators = await page.getOperatorList({ annotationMode: AnnotationMode.DISABLE });
  const shapes = new ShapeReader(matrix, edges);
  operators.fnArray.forEach((operator, index) => {
    shapes.read(operator, (operators.argsArray[index] as readonly unknown[] | null) ?? []);
  });
  const fonts = new Map<string, FontLook>();
  const items: TextItem[] = [];
  let turned = 0;
  let isAfterSpace = false;
  // The space after a hyphen that the text lacks is the place of the hyphen.
  let isAfterHyphen = false;
  const hyphens = new SoftHyphens(operators);
  const { items: pieces } = await page.getTextContent({ disableNormalization: true });
  for (const piece of pieces) {
    if (!("str" in piece) || !piece.str) continue;
    const hyphen = hyphens.after(piece.str);
    const hadSpace = isAfterSpace && !isAfterHyphen;
    if (piece.str.trim()) isAfterHyphen = hyphen !== null;
    isAfterSpace = /\s$/.test(piece.str);
    if (!piece.str.trim()) continue;
    const place = toMatrix(piece.transform);
    if (!place) continue;
    const [a, b, c, d, left, baseline] = multiply(matrix, place);
    if (a <= 0 || Math.abs(b) > MOST_SLOPE * a) {
      turned += piece.str.length;
      continue;
    }
    const size = Math.hypot(c, d);
    const font = fonts.get(piece.fontName) ?? lookOf(page, piece.fontName);
    fonts.set(piece.fontName, font);
    const item: TextItem = {
      text: `${textOf(piece.str, font.isMath)}${hyphen === null ? "" : "-"}`,
      left,
      right: left + piece.width + (hyphen ?? 0) * size,
      top: baseline - RISE * size,
      bottom: baseline + FALL * size,
      baseline,
      size,
      font,
      isAfterSpace: hadSpace,
      isRtl: piece.dir === "rtl",
    };
    const seen = shared(item, edges);
    if (size > 0 && seen.right > seen.left && seen.bottom > seen.top) items.push(item);
  }
  return { width, height, items, shapes: shapes.shapes, turned, isScan: isScan(operators) };
}
