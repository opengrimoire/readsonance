import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { parseArgs } from "node:util";
import { findCommitProblems } from "./commit-rules.ts";

const DEFAULT_BASE = "origin/dev";

interface Commit {
  id: string;
  message: string;
}

function readCommits(base: string, head: string): Commit[] {
  const output = execFileSync("git", ["log", "--format=%h%x00%B%x01", `${base}..${head}`], {
    encoding: "utf8",
  });
  return output
    .split("\u0001")
    .map((entry) => entry.trim())
    .filter((entry) => entry !== "")
    .map((entry) => {
      const [id = "", message = ""] = entry.split("\u0000");
      return { id, message };
    });
}

const { values } = parseArgs({
  options: { file: { type: "string" }, base: { type: "string" }, head: { type: "string" } },
});

const commits =
  values.file === undefined
    ? readCommits(values.base ?? DEFAULT_BASE, values.head ?? "HEAD")
    : [{ id: "new commit", message: readFileSync(values.file, "utf8") }];

for (const { id, message } of commits) {
  for (const problem of findCommitProblems(message)) {
    console.error(`${id}: ${problem}`);
    process.exitCode = 1;
  }
}
