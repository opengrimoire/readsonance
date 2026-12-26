import type { Line } from "./lines.ts";
import { textOf } from "./lines.ts";
import type { Box, PageContent, Shape } from "./page.ts";
import { around, isInside, shared, withMargin } from "./page.ts";

/** Lines of the page nearer than this, in points, are in the same place. */
const SAME_LINE = 1.5;
/** Two lines with edges nearer than this, in points, belong to the same table. */
const SAME_EDGE = 5;
/** The narrowest table, in sizes of the text. */
const LEAST_WIDTH = 8;
/** The cells of a table are narrower than this, in sizes of the text. A column of text is not. */
const MOST_CELL = 9;
/** The rows with cells that a table has. */
const LEAST_ROWS = 3;
/** The cells of a row, when no lines show the table. */
const LEAST_CELLS = 3;
/** The share of the cells of such a table that are in line with another row. */
const LEAST_ALIGNED = 0.7;
/** The rows that can be between two rows with cells, such as a title inside the table. */
const MOST_PLAIN_ROWS = 2;
/** The space between two rows of a table, in sizes of the text. */
const MOST_ROW_GAP = 2.6;
/** The share of pages where a line in the same place is a decoration. */
const REPEATED = 0.3;
/** How far a table reaches over its first and its last line of text, in sizes of the text. */
const MARGIN = 0.2;
/** The start of the text that says what a table is. */
export const TABLE_TITLE = /^(?:tables?|tablas?|cuadros?)\s*\.?\s*(?:\d|[ivxlc]+\b)/i;

/** The pieces of text on one baseline. */
interface Row extends Box {
  readonly cells: readonly Line[];
}

function toRows(lines: readonly Line[]): Row[] {
  const rows: Line[][] = [];
  for (const line of [...lines].sort((a, b) => a.baseline - b.baseline)) {
    const first = rows.at(-1)?.[0];
    if (first && line.baseline - first.baseline <= 0.3 * first.size) rows.at(-1)?.push(line);
    else rows.push([line]);
  }
  return rows.map((cells) => {
    cells.sort((a, b) => a.left - b.left);
    return { ...around(cells), cells };
  });
}

function widthOf(box: Box): number {
  return box.right - box.left;
}

function isNarrow(cell: Line): boolean {
  return widthOf(cell) < MOST_CELL * cell.size;
}

/** Whether a row has several cells, and not the lines of several columns of text. */
function hasCells({ cells }: Row): boolean {
  const width = cells.reduce((sum, cell) => sum + widthOf(cell) / cell.size, 0);
  return cells.length > 1 && width < MOST_CELL * cells.length;
}

/** The horizontal lines of a page. The parts of one that touch are together. */
function horizontals(shapes: readonly Shape[]): Box[] {
  const edges = shapes.flatMap((shape): Box[] => {
    if (shape.kind === "rule") {
      return shape.bottom - shape.top < widthOf(shape) ? [shape] : [];
    }
    if (shape.kind !== "frame") return [];
    return [
      { ...shape, bottom: shape.top },
      { ...shape, top: shape.bottom },
    ];
  });
  const joined: Box[] = [];
  for (const edge of edges.sort((a, b) => a.top - b.top || a.left - b.left)) {
    const at = joined.findLastIndex(
      (other) =>
        Math.abs(other.top - edge.top) <= SAME_LINE &&
        edge.left <= other.right + SAME_LINE &&
        edge.right >= other.left - SAME_LINE,
    );
    const other = joined[at];
    if (other) joined[at] = around([other, edge]);
    else joined.push(edge);
  }
  return joined;
}

/** Finds the tables between horizontal lines that are as wide as the table. */
function ruledTables(lines: readonly Line[], edges: readonly Box[], size: number): Box[] {
  const groups: Box[][] = [];
  for (const edge of edges.filter((box) => widthOf(box) >= LEAST_WIDTH * size)) {
    const group = groups.find(
      ([first]) =>
        first !== undefined &&
        Math.abs(first.left - edge.left) <= SAME_EDGE &&
        Math.abs(first.right - edge.right) <= SAME_EDGE,
    );
    if (group) group.push(edge);
    else groups.push([edge]);
  }
  return groups.flatMap((group) => {
    const tables: Box[] = [];
    let open: { boxes: Box[]; count: number } | null = null;
    const close = () => {
      if (open && open.count >= LEAST_ROWS) tables.push(around(open.boxes));
      open = null;
    };
    for (const [index, below] of group.entries()) {
      const above = group[index - 1];
      if (!above) continue;
      const band = around([above, below]);
      const rows = toRows(lines.filter((line) => isInside(line, band)));
      const count = rows.filter(hasCells).length;
      const isTitle = rows.some(({ cells: [first] }) => first && TABLE_TITLE.test(textOf(first)));
      const isPart = count >= rows.length / 2 || (rows.length <= MOST_PLAIN_ROWS && !isTitle);
      if (!isPart) {
        close();
        continue;
      }
      open ??= { boxes: [], count: 0 };
      open.boxes.push(band);
      open.count += count;
    }
    close();
    return tables;
  });
}

/** The cells of a row that are side by side, without the text of a column next to them. */
function runOf({ cells }: Row): Line[] {
  let best: Line[] = [];
  let run: Line[] = [];
  for (const cell of cells) {
    run = isNarrow(cell) ? [...run, cell] : [];
    if (run.length > best.length) best = run;
  }
  return best;
}

/** Whether most cells have an edge or their middle in the same place as a cell of another row. */
function isAligned(cells: readonly Line[]): boolean {
  const sidesOf = ({ left, right }: Line) => [left, (left + right) / 2, right];
  const aligned = cells.filter((cell) =>
    cells.some(
      (other) =>
        Math.abs(other.baseline - cell.baseline) > 0.5 * cell.size &&
        sidesOf(other).some((side, at) => Math.abs(side - (sidesOf(cell)[at] ?? 0)) <= SAME_LINE),
    ),
  );
  return aligned.length >= LEAST_ALIGNED * cells.length;
}

/** Finds the tables that have no lines, from rows with many cells. */
function plainTables(lines: readonly Line[]): Box[] {
  const tables: Box[] = [];
  let open: { cells: Line[]; rows: number; plain: number; bottom: number } | null = null;
  const close = () => {
    if (open && open.rows >= LEAST_ROWS && isAligned(open.cells)) tables.push(around(open.cells));
    open = null;
  };
  for (const row of toRows(lines)) {
    const run = runOf(row);
    const size = row.cells[0]?.size ?? 0;
    if (open && row.top - open.bottom > MOST_ROW_GAP * size) close();
    if (run.length >= LEAST_CELLS) {
      open ??= { cells: [], rows: 0, plain: 0, bottom: 0 };
      open.cells.push(...run);
      open.rows += 1;
      open.plain = 0;
      open.bottom = row.bottom;
    } else if (open) {
      open.plain += 1;
      open.bottom = row.bottom;
      if (open.plain > MOST_PLAIN_ROWS) close();
    }
  }
  close();
  return tables;
}

function overlaps(first: Box, second: Box): boolean {
  const { left, top, right, bottom } = shared(first, second);
  return right > left && bottom > top;
}

/** Joins the boxes that share a part, such as a table and the lines of some of its rows. */
function joined([box, ...others]: readonly Box[]): Box[] {
  if (!box) return [];
  const shares = others.filter((other) => overlaps(box, other));
  const apart = others.filter((other) => !overlaps(box, other));
  return shares.length > 0 ? joined([around([box, ...shares]), ...apart]) : [box, ...joined(apart)];
}

/**
 * Finds the tables of each page. They stay as pictures, because their text has no reading order.
 *
 * @param pages - The pages of the file.
 * @param lines - The lines of each page, cut at each wide space.
 * @param size - The size of the text of the book.
 * @returns The places of the tables of each page.
 */
export function findTables(
  pages: readonly PageContent[],
  lines: readonly (readonly Line[])[],
  size: number,
): Box[][] {
  const edges = pages.map(({ shapes }) => horizontals(shapes));
  const placeOf = (box: Box) =>
    [box.left, box.top, box.right].map((side) => Math.round(side / 4)).join(" ");
  const places = new Map<string, number>();
  for (const inside of edges) {
    for (const place of new Set(inside.map(placeOf)))
      places.set(place, (places.get(place) ?? 0) + 1);
  }
  const least = Math.max(3, REPEATED * pages.length);
  return pages.map(({ isScan }, page) => {
    if (isScan) return [];
    const text = lines[page] ?? [];
    const own = (edges[page] ?? []).filter((edge) => (places.get(placeOf(edge)) ?? 0) < least);
    const ruled = ruledTables(text, own, size);
    const plain = plainTables(text.filter((line) => !ruled.some((box) => isInside(line, box))));
    return joined([...ruled, ...plain]).map((box) => withMargin(box, MARGIN * size));
  });
}
