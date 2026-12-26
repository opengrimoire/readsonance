import { describe, expect, it } from "vitest";

import { ago } from "./ago.ts";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const NOW = 1_800_000_000_000;

describe("ago", () => {
  it("has no number for the last minute, or when the clock went back", () => {
    expect(ago(NOW - MINUTE + 1, NOW, "en")).toBeNull();
    expect(ago(NOW + HOUR, NOW, "en")).toBeNull();
  });

  it("uses the largest unit that fits", () => {
    expect(ago(NOW - MINUTE, NOW, "en")).toBe("1 minute ago");
    expect(ago(NOW - 59 * MINUTE, NOW, "en")).toBe("59 minutes ago");
    expect(ago(NOW - 60 * MINUTE, NOW, "en")).toBe("1 hour ago");
    expect(ago(NOW - 47 * HOUR, NOW, "en")).toBe("1 day ago");
    expect(ago(NOW - 400 * 24 * HOUR, NOW, "en")).toBe("400 days ago");
  });

  it("writes in the language of the interface", () => {
    expect(ago(NOW - 3 * HOUR, NOW, "es")).toBe("hace 3 horas");
  });
});
