import { describe, expect, it, vi } from "vitest";

import type { Player, Reason } from "../backend/player.ts";
import { explainPlayer, explainReasons } from "./reasons.ts";

// Svelte is not a part of these tests, and the language never changes in them.
vi.hoisted(() => {
  Object.assign(globalThis, { $state: (value: unknown) => value });
});

const DARK: Reason = { why: "fits", what: { kind: "mood", tag: "low" } };
const MEDIUM: Reason = { why: "fits", what: { kind: "energy", tag: "middle" } };
const COMBAT: Reason = { why: "fits", what: { kind: "function", tag: "combat" } };
const CELTIC: Reason = { why: "fits", what: { kind: "color", tag: "celtic" } };

describe("explainReasons", () => {
  it("names what the track shares with the scene, without the levels that say nothing", () => {
    expect(explainReasons([DARK, MEDIUM, COMBAT, CELTIC], null)).toBe(
      "It fits this scene: dark, combat, Celtic",
    );
    expect(explainReasons([MEDIUM], null)).toBe("It fits this scene");
  });

  it("adds how the track follows the one before", () => {
    const reasons: Reason[] = [DARK, { why: "same-soundtrack" }];
    expect(explainReasons(reasons, null)).toBe(
      "It fits this scene: dark, same soundtrack as before",
    );
  });

  it("names the character of a theme, unless a choice of the person is before it", () => {
    const theme: Reason = { why: "theme", what: "tense" };
    expect(explainReasons([theme, DARK], "Dantès")).toBe("Theme of Dantès, tense version");
    expect(explainReasons([theme], null)).toBe("Theme of a character, tense version");
    expect(explainReasons([{ why: "book-lock" }, theme], "Dantès")).toBe(
      "You chose it for this book",
    );
  });

  it("says when another track plays for the one that the person chose", () => {
    expect(explainReasons([{ why: "stand-in" }, DARK], null)).toBe(
      "The one you chose cannot play on this device. This one is from the same soundtrack",
    );
  });

  it("puts the choice of the person before everything", () => {
    expect(explainReasons([{ why: "scene-lock" }, DARK], null)).toBe("You chose it for this scene");
  });
});

describe("explainPlayer", () => {
  const player = (status: Player["status"]): Player => ({
    status,
    track: null,
    theme: null,
    volume: 1,
    available: [],
    wanted: [],
    book: null,
  });
  const play = { play: 1, track: "a", source: { file: 1 }, reasons: [DARK] } as const;

  it("says what the player waits for before the reason", () => {
    const blocked = player({ state: "playing", sound: "blocked", ...play });
    expect(explainPlayer(blocked)).toContain("Click once");
    const planned = player({ state: "planned", sound: "sounding", ...play });
    expect(explainPlayer(planned)).toContain("Another track follows");
    const paused = player({ state: "paused", sound: "holding", ...play });
    expect(explainPlayer(paused)).toBe("It fits this scene: dark");
  });
});
