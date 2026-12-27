// Prints the licenses of everything compiled into the command line tool.
// Usage: node licenses.mjs > LICENSES.txt
import { execFileSync } from "node:child_process";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const crates = fileURLToPath(new URL("../../crates/", import.meta.url));
const read = (path) => readFileSync(path, "utf8").trim();
const cargo = (...args) => execFileSync("cargo", args, { cwd: crates, encoding: "utf8", maxBuffer: 1 << 28 });

// Every crate linked on any supported system. Build tools and macros aren't in the binary.
const used = new Set(
  cargo("tree", "--locked", "-p", "recipe-cli", "-e", "normal,no-proc-macro", "--target", "all", "--prefix", "none", "-f", "{p}")
    .split("\n").map((line) => line.split(" ").slice(0, 2).join(" ")),
);
const { packages } = JSON.parse(cargo("metadata", "--locked", "--format-version", "1"));

const parts = [
  ["Recipe", read(join(crates, "../LICENSE"))],
  ["Code adapted from Go", read(join(crates, "recipe-core/GO-LICENSE"))],
];
for (const pkg of packages.filter((pkg) => pkg.source && used.has(`${pkg.name} v${pkg.version}`))) {
  const dir = dirname(pkg.manifest_path);
  const files = readdirSync(dir).filter((name) => /^(licen[cs]e|copying|notice)/i.test(name));
  // Where a crate offers a choice, Recipe uses it under MIT.
  const mit = files.filter((name) => /mit|notice/i.test(name));
  const chosen = mit.length ? mit : files;
  if (!chosen.length) throw Error(`No license file in ${pkg.name} ${pkg.version}`);
  parts.push([`${pkg.name} ${pkg.version} (${pkg.license})`, chosen.map((name) => read(join(dir, name))).join("\n\n")]);
}
console.log(parts.map(([name, text]) => `${name}\n${"=".repeat(name.length)}\n\n${text}`).join("\n\n\n"));
