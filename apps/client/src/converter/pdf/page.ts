/** What the geometry knows about a page. Lengths are in points, from the top left corner. */

/** A rectangle of a page. */
export interface Box {
  readonly left: number;
  readonly top: number;
  readonly right: number;
  readonly bottom: number;
}

/** How a font looks, from its name. */
export interface FontLook {
  readonly isBold: boolean;
  readonly isItalic: boolean;
  /** A font with the signs of formulas. */
  readonly isMath: boolean;
}

/** A piece of text on one line. PDF.js decides where it starts and ends. */
export interface TextItem extends Box {
  readonly text: string;
  readonly baseline: number;
  readonly size: number;
  readonly font: FontLook;
  /** Whether the file has a space just before it. */
  readonly isAfterSpace: boolean;
  /** Whether the text goes from right to left. */
  readonly isRtl: boolean;
}

/** Something that is not text: a picture, a drawing of lines, or one straight line. */
export interface Shape extends Box {
  readonly kind: "picture" | "drawing" | "frame" | "rule";
}

/** All that a page has. */
export interface PageContent {
  readonly width: number;
  readonly height: number;
  readonly items: readonly TextItem[];
  readonly shapes: readonly Shape[];
  /** The number of letters that are not on a horizontal line. */
  readonly turned: number;
  /** Whether its text is invisible over a picture. The places of such letters are not exact. */
  readonly isScan: boolean;
}

/** @returns The smallest box with all the others. The list is not empty. */
export function around(boxes: readonly Box[]): Box {
  let { left, top, right, bottom } = boxes[0] ?? { left: 0, top: 0, right: 0, bottom: 0 };
  for (const box of boxes) {
    left = Math.min(left, box.left);
    top = Math.min(top, box.top);
    right = Math.max(right, box.right);
    bottom = Math.max(bottom, box.bottom);
  }
  return { left, top, right, bottom };
}

/** @returns A box that is larger at each side. */
export function withMargin({ left, top, right, bottom }: Box, margin: number): Box {
  return { left: left - margin, top: top - margin, right: right + margin, bottom: bottom + margin };
}

/** @returns The surface of a box. */
export function areaOf({ left, top, right, bottom }: Box): number {
  return Math.max(0, right - left) * Math.max(0, bottom - top);
}

/** @returns The part that two boxes share. It has no surface when they do not touch. */
export function shared(first: Box, second: Box): Box {
  return {
    left: Math.max(first.left, second.left),
    top: Math.max(first.top, second.top),
    right: Math.min(first.right, second.right),
    bottom: Math.min(first.bottom, second.bottom),
  };
}

/** @returns Whether the center of a box is inside another one. */
export function isInside(box: Box, outer: Box): boolean {
  const x = (box.left + box.right) / 2;
  const y = (box.top + box.bottom) / 2;
  return x > outer.left && x < outer.right && y > outer.top && y < outer.bottom;
}

/**
 * The value that has the most weight, when near values count as the same one.
 *
 * @param values - Pairs of a value and its weight.
 * @param step - How near the values are.
 * @returns The value, or `null` for an empty list.
 */
export function mostCommon(
  values: Iterable<readonly [number, number]>,
  step: number,
): number | null {
  const weights = new Map<number, { weight: number; sum: number }>();
  for (const [value, weight] of values) {
    const key = Math.round(value / step);
    const group = weights.get(key) ?? { weight: 0, sum: 0 };
    group.weight += weight;
    group.sum += value * weight;
    weights.set(key, group);
  }
  let best: { weight: number; value: number } | null = null;
  // Two neighbors can share the same real value, so each group counts the next one too.
  for (const [key, group] of [...weights].sort(([a], [b]) => a - b)) {
    const next = weights.get(key + 1) ?? { weight: 0, sum: 0 };
    const weight = group.weight + next.weight;
    if (weight > 0 && (!best || weight > best.weight)) {
      best = { weight, value: (group.sum + next.sum) / weight };
    }
  }
  return best?.value ?? null;
}
