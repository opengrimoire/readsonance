import { expect, it } from "vitest";

import { chapterAt, progressAt } from "./progress.ts";

const chapters = [
  { title: "One", depth: 0, start: { section: 1, offset: 0, context: 1 } },
  { title: "Two", depth: 0, start: { section: 1, offset: 50, context: 2 } },
  { title: "Three", depth: 0, start: { section: 3, offset: 0, context: 3 } },
];

it("finds the chapter that a place belongs to", () => {
  const at = (section: number, offset: number): number =>
    chapterAt(chapters, { section, offset, context: 0 });
  expect(at(0, 10)).toBe(-1);
  expect(at(1, 49)).toBe(0);
  expect(at(1, 50)).toBe(1);
  expect(at(2, 0)).toBe(1);
  expect(at(9, 0)).toBe(2);
});

it("measures the progress over the text of all sections", () => {
  const sections = [
    { path: "a", length: 100 },
    { path: "b", length: 300 },
  ];
  expect(progressAt(sections, 0, 0)).toBe(0);
  expect(progressAt(sections, 1, 100)).toBe(0.5);
  expect(progressAt(sections, 1, 300)).toBe(1);
  expect(progressAt([], 0, 0)).toBe(0);
});
