// Run at the repository root after regenerating. A removed input or changed
// content hash can leave an old tracked output with no diff of its own.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

const root = "testdata/golden/";
const manifest = root + "manifest.json";
const expected = new Set([manifest, root + ".gitattributes", root + "v5.json", root + "sweep.json"]);
JSON.parse(readFileSync(manifest, "utf8"), (key, value) => {
  if (key === "path" && value.startsWith(root)) expected.add(value);
  return value;
});

const paths = execFileSync("git", ["ls-files", "-z", "--", root], {encoding: "utf8"});
for (const file of paths.split("\0").filter(Boolean)) {
  if (!expected.delete(file)) {
    console.error("Unreferenced tracked golden:", file);
    process.exitCode = 1;
  }
}
for (const file of expected) {
  console.error("Missing tracked golden:", file);
  process.exitCode = 1;
}
