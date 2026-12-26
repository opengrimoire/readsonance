import { afterEach, beforeEach, expect, test } from "vitest";

import { completePlatform } from "./platform.ts";

const FUNCTIONS: readonly (readonly [object, string])[] = [
  [Map, "groupBy"],
  [Object, "groupBy"],
  [Promise, "withResolvers"],
  [URL, "canParse"],
  [String.prototype, "toWellFormed"],
];
const own = FUNCTIONS.map(([owner, name]) => Object.getOwnPropertyDescriptor(owner, name));

beforeEach(() => {
  for (const [owner, name] of FUNCTIONS) Reflect.deleteProperty(owner, name);
  completePlatform();
});

afterEach(() => {
  FUNCTIONS.forEach(([owner, name], index) => {
    const property = own[index];
    if (property) Object.defineProperty(owner, name, property);
  });
});

test("things are grouped as the language does it", () => {
  const sizes = Map.groupBy([1, 2, 3], (value) => (value > 1 ? "large" : null));
  expect([...sizes]).toEqual([
    [null, [1]],
    ["large", [2, 3]],
  ]);
  const groups = Object.groupBy(["a", "b"], (_, index) => index);
  expect({ ...groups }).toEqual({ 0: ["a"], 1: ["b"] });
  expect(Object.getPrototypeOf(groups)).toBeNull();
});

test("a promise gives its answers from outside", async () => {
  const good = Promise.withResolvers<number>();
  good.resolve(1);
  await expect(good.promise).resolves.toBe(1);
  const bad = Promise.withResolvers<number>();
  bad.reject(new Error("no"));
  await expect(bad.promise).rejects.toThrow("no");
});

test("an address is checked without an error", () => {
  expect(URL.canParse("https://example.org")).toBe(true);
  expect(URL.canParse("example")).toBe(false);
  expect(URL.canParse("example", "https://example.org")).toBe(true);
});

test("half of a character becomes the sign for an unknown one", () => {
  expect("a\u{1f3b5}b".toWellFormed()).toBe("a\u{1f3b5}b");
  expect("a\ud83cb".toWellFormed()).toBe("a\ufffdb");
});
