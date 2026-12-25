import { describe, expect, it } from "vitest";

import { filterAddresses } from "./css.ts";

const all = (): boolean => true;
const none = (): boolean => false;

describe("filterAddresses", () => {
  it("does not change a normal style", () => {
    const style = `@font-face { src: url( "a b.otf" ) } p { background: URL(x.png) } i { background: url('y.png') }`;
    expect(filterAddresses(style, all)).toBe(style);
  });

  it("removes only the addresses that are not allowed", () => {
    const seen: string[] = [];
    const result = filterAddresses(`a{b:url("one")} c{d:url(two)} e{f:url('three')}`, (address) => {
      seen.push(address);
      return address === "two";
    });
    expect(seen).toEqual(["one", "two", "three"]);
    expect(result).toBe(`a{b:none} c{d:url(two)} e{f:none}`);
  });

  it.each([
    ["without an end", `a{b:url("x`, `a{b:none"x`],
    ["with two quotes that differ", `a{b:url("x')}`, `a{b:none"x')}`],
    ["one inside another", `url(url(x)`, `noneurl(x)`],
    ["with a long space", `url("x${" ".repeat(9)}y")`, `none`],
  ])("removes an address %s", (_, style, expected) => {
    expect(filterAddresses(style, all)).toBe(expected);
  });

  it("stays fast with hostile styles", () => {
    const count = 200_000;
    const styles = [
      `url(${" ".repeat(count)}`,
      `url(a${" ".repeat(count)}b`,
      "url(".repeat(count),
      `url("`.repeat(count),
      `url("a'url('b"`.repeat(count),
      `url(${"a".repeat(count)}`,
    ];
    const start = performance.now();
    for (const style of styles) {
      filterAddresses(style, all);
      filterAddresses(style, none);
    }
    expect(performance.now() - start).toBeLessThan(2000);
  });
});
