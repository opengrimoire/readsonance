import { execFileSync } from "node:child_process";

/** Licenses that are compatible with AGPL 3.0 and ask for no more than a notice. */
const ALLOWED = new Set([
  "0BSD",
  "AGPL-3.0-only",
  "Apache-2.0",
  "BSD-2-Clause",
  "BSD-3-Clause",
  "BlueOak-1.0.0",
  "CC0-1.0",
  "ISC",
  "MIT",
  "MIT-0",
  "MPL-2.0",
  "Python-2.0",
  "Unlicense",
]);

/** Data packages that only development tools use, so they never reach a person. */
const DEVELOPMENT_ONLY = new Map([["caniuse-lite", "CC-BY-4.0"]]);

interface Package {
  name: string;
  license: string;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function readPackages(): Package[] {
  const report: unknown = JSON.parse(
    execFileSync("pnpm", ["licenses", "list", "--json", "--recursive"], {
      encoding: "utf8",
      maxBuffer: 64 * 1024 * 1024,
      shell: process.platform === "win32",
    }),
  );
  if (!isRecord(report)) throw new Error("pnpm returned an unknown license report.");
  return Object.entries(report).flatMap(([license, packages]) => {
    if (!Array.isArray(packages)) throw new Error(`pnpm returned no list for ${license}.`);
    return packages.map((entry: unknown) => {
      if (!isRecord(entry) || typeof entry["name"] !== "string") {
        throw new Error(`pnpm returned a package without a name for ${license}.`);
      }
      return { name: entry["name"], license };
    });
  });
}

/** Reads a simple expression, such as "(MIT OR Apache-2.0)". */
function isAllowed(license: string): boolean {
  const choices = license.replaceAll(/[()]/g, "").split(" OR ");
  return choices.some((choice) => choice.split(" AND ").every((part) => ALLOWED.has(part.trim())));
}

const packages = readPackages();
const rejected = packages.filter(
  ({ name, license }) => !isAllowed(license) && DEVELOPMENT_ONLY.get(name) !== license,
);
for (const { name, license } of rejected) {
  console.error(`${name} has the license ${license}, which is not in the allowed list.`);
}
if (rejected.length > 0) process.exitCode = 1;
else console.log(`${packages.length} npm packages have an allowed license.`);
