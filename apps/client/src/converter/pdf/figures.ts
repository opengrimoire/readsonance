import { lettersOf } from "./lines.ts";
import type { Box, PageContent, Shape, TextItem } from "./page.ts";
import { areaOf, around, isInside, shared, withMargin } from "./page.ts";

/** A picture this large is the paper of a scan or a background. */
const WHOLE = 0.85;
/** Pictures nearer than this, in points, are parts of one. */
const TOUCH = 3;
/** The sides of the smallest picture that says something, in sizes of the text. */
const LEAST_SIDE = 2;
/** Drawings with fewer parts than this are ornaments. */
const LEAST_PARTS = 5;
/** Text over more of a drawing than this is a page with colors or a table, not a figure. */
const MOST_TEXT = 0.3;
/** The share of pages where a picture in the same place is a decoration. */
const REPEATED = 0.3;
/** How far from a figure its labels can be, in sizes of the text. */
const LABEL_REACH = 1.7;
/** The same for labels that are drawings. */
const OUTLINE_REACH = 2;
/** The free space around a drawing, in sizes of the text. */
const MARGIN = 0.2;

interface Cluster extends Box {
  readonly parts: number;
}

function touches(first: Box, second: Box, reach: number): boolean {
  const { left, top, right, bottom } = shared(first, second);
  return right - left >= -reach && bottom - top >= -reach;
}

/** Joins boxes that touch until no more do. */
function cluster(shapes: readonly Box[], reach: number): Cluster[] {
  let clusters: Cluster[] = [];
  for (const shape of shapes) {
    let joined: Cluster = { ...around([shape]), parts: 1 };
    const apart: Cluster[] = [];
    for (const other of clusters) {
      if (touches(other, joined, reach)) {
        joined = { ...around([other, joined]), parts: other.parts + joined.parts };
      } else apart.push(other);
    }
    clusters = [...apart, joined];
  }
  // A cluster that grew can touch one that it passed before.
  return clusters.length < shapes.length && clusters.length > 1
    ? mergeClusters(clusters, reach)
    : clusters;
}

function mergeClusters(clusters: readonly Cluster[], reach: number): Cluster[] {
  for (const [index, first] of clusters.entries()) {
    for (const [offset, second] of clusters.slice(index + 1).entries()) {
      if (!touches(first, second, reach)) continue;
      const joined = { ...around([first, second]), parts: first.parts + second.parts };
      const others = clusters.filter((_, at) => at !== index && at !== index + 1 + offset);
      return mergeClusters([...others, joined], reach);
    }
  }
  return [...clusters];
}

/** The share of a box that text covers. */
function textShare(box: Box, items: readonly TextItem[]): number {
  const covered = items
    .filter((item) => isInside(item, box))
    .reduce((sum, item) => sum + (item.right - item.left) * item.size, 0);
  return covered / Math.max(1, areaOf(box));
}

const MOST_SHAPES = 4000;

/** Finds the pictures and the drawings of a page. */
function figuresOf(page: PageContent, size: number): Box[] {
  const area = page.width * page.height;
  const isBackground = (shape: Shape) => areaOf(shape) > WHOLE * area;
  const isLarge = ({ left, top, right, bottom }: Box) =>
    right - left >= LEAST_SIDE * size && bottom - top >= LEAST_SIDE * size;
  const hasText = page.items.some(({ text }) => lettersOf(text) > 0);
  const images = page.shapes.filter(
    (shape) => shape.kind === "picture" && !(hasText && isBackground(shape)),
  );
  const strokes = page.shapes
    .filter((shape) => shape.kind !== "picture" && !isBackground(shape))
    .slice(0, MOST_SHAPES);
  const clusters = cluster(strokes, size);
  const drawings = clusters.filter(
    (box) =>
      box.parts >= LEAST_PARTS &&
      strokes.some((shape) => shape.kind === "drawing" && isInside(shape, box)) &&
      isLarge(box) &&
      textShare(box, page.items) < MOST_TEXT,
  );
  const outlines = strokes.filter(
    (shape) =>
      shape.kind === "drawing" &&
      !drawings.some((box) => isInside(shape, box)) &&
      !page.items.some((item) => isInside(item, shape)),
  );
  const complete = drawings.map((box) =>
    withMargin(withOutlines(box, outlines, size), MARGIN * size),
  );
  return cluster([...cluster(images, TOUCH).filter(isLarge), ...complete], TOUCH).map((box) =>
    around([box]),
  );
}

/** Makes a drawing larger, so that it has the labels at its sides that are drawn, not written. */
function withOutlines(drawing: Box, outlines: readonly Box[], size: number): Box {
  let box = drawing;
  for (let round = 0; round < 2; round += 1) {
    const near = outlines.filter((shape) => touches(shape, box, OUTLINE_REACH * size));
    box = around([box, ...near]);
  }
  return box;
}

/** Makes a figure larger, so that it has the small labels at its sides. */
function withLabels(figure: Box, items: readonly TextItem[], size: number): Box {
  let box = figure;
  const sizes = items.filter((item) => isInside(item, figure)).map((item) => item.size);
  // The labels of a drawing can be larger than the text, but then some of them are inside it.
  const isLabel = (item: TextItem) =>
    item.size < 0.95 * size ||
    (Math.abs(item.size - size) > 0.05 * size &&
      sizes.some((other) => Math.abs(other - item.size) < 0.03 * item.size));
  for (let round = 0; round < 2; round += 1) {
    const labels = items.filter(
      (item) =>
        isLabel(item) &&
        item.text.trim().length <= 12 &&
        !isInside(item, box) &&
        touches(item, box, LABEL_REACH * item.size * (round === 0 ? 1 : 0.3)) &&
        shared(item, box).right - shared(item, box).left > -LABEL_REACH * item.size,
    );
    if (labels.length === 0 || sizes.length === 0) break;
    box = around([box, ...labels]);
  }
  return box;
}

/** What stays of a page after its figures have their text. */
export interface Illustrated {
  readonly figures: readonly Box[];
  readonly items: readonly TextItem[];
}

/**
 * Separates the figures of each page from the text that a person reads.
 *
 * @param pages - The pages of the file.
 * @param size - The size of the text of the book.
 * @returns For each page, its figures and the text outside them.
 */
export function findFigures(pages: readonly PageContent[], size: number): Illustrated[] {
  const found = pages.map((page) => figuresOf(page, size));
  const places = new Map<string, number>();
  const placeOf = (box: Box) =>
    [box.left, box.top, box.right, box.bottom].map((side) => Math.round(side / 4)).join(" ");
  for (const box of found.flat()) places.set(placeOf(box), (places.get(placeOf(box)) ?? 0) + 1);
  const least = Math.max(3, REPEATED * pages.length);
  return pages.map((page, index) => {
    const figures = (found[index] ?? [])
      .filter((box) => (places.get(placeOf(box)) ?? 0) < least)
      .map((box) => withLabels(box, page.items, size));
    const items = page.items.filter((item) => !figures.some((box) => isInside(item, box)));
    return { figures, items };
  });
}
