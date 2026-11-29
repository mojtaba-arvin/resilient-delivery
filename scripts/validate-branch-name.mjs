#!/usr/bin/env node
/**
 * Validate the canonical human-authored Git branch naming contract.
 *
 * The exact policy regex is intentionally kept in this one executable source.
 */
export const BRANCH_NAME_PATTERN =
  /^(main|(feat|fix|test|docs|refactor|perf|ci|build|chore|audit|quality)\/issue-[0-9]+-[a-z0-9]+(-[a-z0-9]+)*)$/;

export function isValidBranchName(branchName) {
  if (typeof branchName !== "string") return false;
  const match = BRANCH_NAME_PATTERN.exec(branchName);
  // JavaScript's $ can match immediately before a final line terminator.
  // Comparing the complete match prevents accepting a name with a newline.
  return match !== null && match[0] === branchName;
}

function main(argv) {
  if (argv.length !== 1 || argv[0] === "--help") {
    console.error("Usage: node scripts/validate-branch-name.mjs <branch-name>");
    return argv[0] === "--help" ? 0 : 2;
  }

  const [branchName] = argv;
  if (!isValidBranchName(branchName)) {
    console.error(
      `ERROR: invalid branch name ${JSON.stringify(branchName)}; expected 'main' or '<feat|fix|test|docs|refactor|perf|ci|build|chore|audit|quality>/issue-<number>-<lowercase-kebab-case-slug>'`,
    );
    return 1;
  }

  console.log(`PASS: ${branchName}`);
  return 0;
}

if (import.meta.url === new URL(`file://${process.argv[1]}`).href) {
  process.exitCode = main(process.argv.slice(2));
}
