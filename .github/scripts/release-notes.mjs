// Prints the release notes for the version in the source. Stops if the tag, both
// command line tools and the changelog don't agree on the version.
// Usage: node release-notes.mjs [tag]
import { readFileSync } from "node:fs";

const root = new URL("../../", import.meta.url);
const read = (path) => readFileSync(new URL(path, root), "utf8");
const version = (path) => {
  const found = read(path).match(/v\d+\.\d+\.\d+(?:-[0-9A-Za-z.]+)?/);
  if (!found) throw Error(`No version in ${path}`);
  return found[0];
};

const rust = version("crates/recipe-cli/src/main.rs");
const go = version("cmd/cli/root.go");
const tag = process.argv[2] || rust;
if (rust !== go || tag !== rust) throw Error(`Versions differ: tag ${tag}, Rust ${rust}, Go ${go}`);

const sections = read("CHANGELOG.md").split(/^## /m);
const section = sections.find((text) => text.startsWith(`[${tag.slice(1)}]`));
if (!section) throw Error(`CHANGELOG.md has no section for ${tag}`);
const url = `https://github.com/justinthevoid/recipe/blob/${tag}`;
// Links in the changelog are relative to the repository, which release pages don't resolve.
const changes = section.slice(section.indexOf("\n") + 1).trim().replace(/\]\((?!https?:|#)([^)]+)\)/g, `](${url}/$1)`);

console.log(`Convert presets in your browser at [recipe.shuttercoach.app](https://recipe.shuttercoach.app), or download the command line tool below.

${changes}

## Downloads

| Computer | File |
| --- | --- |
| Windows | \`recipe-windows-amd64.exe\` |
| Windows on ARM | \`recipe-windows-arm64.exe\` |
| Mac with Apple silicon | \`recipe-darwin-arm64\` |
| Mac with an Intel chip | \`recipe-darwin-amd64\` |
| Linux | \`recipe-linux-amd64\` |
| Linux on ARM | \`recipe-linux-arm64\` |

[Setup, checking a download and all options](${url}/docs/command-line.md)`);
