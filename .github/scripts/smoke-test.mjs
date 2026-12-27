// Runs a built command line tool on the system it is for and compares its output with
// the expected results in testdata/golden, which the Go version wrote.
// Usage: node smoke-test.mjs <program>
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { chmodSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../../", import.meta.url));
const program = resolve(process.argv[2]);
if (process.platform !== "win32") chmodSync(program, 0o755);
const temp = mkdtempSync(join(tmpdir(), "recipe smoke é "));
const run = (...args) => {
  const start = performance.now();
  const result = spawnSync(program, args, { encoding: "utf8" });
  if (result.error) throw result.error;
  assert.equal(result.status, 0, `${args.join(" ")}\n${result.stderr}`);
  console.log(`${Math.round(performance.now() - start)} ms  recipe ${args.join(" ")}`);
  return result.stdout;
};
const sha256 = (path) => createHash("sha256").update(readFileSync(path)).digest("hex");

try {
  const source = readFileSync(join(root, "crates/recipe-cli/src/main.rs"), "utf8");
  assert.equal(run("--version").trim(), source.match(/VERSION: &str = "([^"]+)"/)[1]);

  // Every synthetic v5 preset, whose complete output is hashed in the goldens.
  const golden = JSON.parse(readFileSync(join(root, "testdata/golden/v5.json"), "utf8"));
  assert.equal(golden.length, 30);
  for (const [i, item] of golden.entries()) {
    const output = join(temp, `${i}.xmp`);
    run("convert", join(root, item.input.path), "--to", "xmp", "--engine", "v5", "--output", output);
    assert.equal(sha256(output), item.variants.v5.sha256, item.input.path);
  }

  // One whole-look match with the built-in model.
  const look = join(temp, "look.np3");
  const card = JSON.parse(run("convert", join(root, "internal/reverse/testdata/v5-0.xmp"), "--to", "np3", "--output", look, "--json"));
  assert(card.card, "no recipe card");
  assert.equal(sha256(look), "ec67f5da20035d6489f68f7d76b25297ceac50e9d6c47521a8fbe7e3b3d50002");
  console.log("All results match.");
} finally {
  rmSync(temp, { recursive: true, force: true });
}
