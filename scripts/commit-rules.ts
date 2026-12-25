/** Commit types that the project accepts. */
const TYPES = ["feat", "fix", "refactor", "ci", "docs", "build", "test", "chore", "style", "perf"];

const SUBJECT = new RegExp(`^(${TYPES.join("|")})(\\([a-z0-9-]+\\))?: \\S.*$`);
const MAX_SUBJECT_LENGTH = 100;

/** Names of assistants and their makers. Commits never credit or mention them. */
const ASSISTANT_NAME =
  /\b(claude|anthropic|chatgpt|openai|codex|copilot|gemini|cursoragent|opus|sonnet)\b/i;

/**
 * Checks one commit message against the rules of the project.
 *
 * @param message - The full message, as Git gives it.
 * @returns One sentence for each broken rule. Empty when the message is correct.
 */
export function findCommitProblems(message: string): string[] {
  const lines = message
    .split("\n")
    .filter((line) => !line.startsWith("#"))
    .join("\n")
    .trim()
    .split("\n");
  const subject = lines[0] ?? "";
  const problems: string[] = [];
  if (!SUBJECT.test(subject)) {
    problems.push(`The subject must look like "feat(reader): add search".`);
  }
  if (subject.length > MAX_SUBJECT_LENGTH) {
    problems.push(`The subject has more than ${MAX_SUBJECT_LENGTH} characters.`);
  }
  if (lines.length > 1) {
    problems.push("The message must have one line, without a body or trailers.");
  }
  if (ASSISTANT_NAME.test(message)) {
    problems.push("The message names an assistant.");
  }
  return problems;
}
