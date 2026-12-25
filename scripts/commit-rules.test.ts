import { describe, expect, it } from "vitest";
import { findCommitProblems } from "./commit-rules.ts";

describe("findCommitProblems", () => {
  it.each([
    "feat: add search",
    "fix(reader): keep the position",
    "docs(music-data): explain tags\n",
  ])("accepts %j", (message) => {
    expect(findCommitProblems(message)).toEqual([]);
  });

  it("ignores the comments that Git adds", () => {
    expect(findCommitProblems("feat: add search\n\n# Please enter the message\n")).toEqual([]);
  });

  it.each([
    ["Add search", "subject"],
    ["feat: add search\n\nMore text", "one line"],
    ["feat: add search with Claude", "assistant"],
    ["feat: add search\n\nCo-authored-by: Codex <a@b.c>", "assistant"],
    [`feat: ${"a".repeat(100)}`, "characters"],
  ])("rejects %j", (message, reason) => {
    expect(findCommitProblems(message).join(" ")).toContain(reason);
  });
});
