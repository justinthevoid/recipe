import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync, mkdtempSync, rmSync, copyFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

export const root = fileURLToPath(new URL("../../", import.meta.url));
export const { fixtures, descriptions } = JSON.parse(readFileSync(join(root, "testdata/golden/manifest.json")));
export function input({ input: { path, sha256 } }) {
  const data = readFileSync(join(root, path));
  if (createHash("sha256").update(data).digest("hex") !== sha256) throw Error("stale " + path);
  return data;
}

export const temp = mkdtempSync(join(tmpdir(), "recipe-parity-"));
process.on("exit", () => rmSync(temp, { recursive: true, force: true }));
const crates = join(root, "crates");
function cargo(...args) {
  execFileSync("cargo", [...args, "--locked"], { cwd: crates, stdio: "inherit" });
}
const target = JSON.parse(execFileSync("cargo", ["metadata", "--locked", "--no-deps", "--format-version=1"], { cwd: crates })).target_directory;
export function buildCli() {
  const exe = process.platform === "win32" ? ".exe" : "";
  const go = join(temp, "go-recipe" + exe);
  execFileSync("go", ["build", "-o", go, "./cmd/cli"], { cwd: root, stdio: "inherit" });
  cargo("build", "--release", "-p", "recipe-cli");
  return [go, join(target, "release", "recipe" + exe)];
}

export function buildWasm(out) {
  const go = join(temp, "recipe.wasm");
  execFileSync("go", ["build", "-ldflags=-s -w", "-o", go, "./cmd/wasm"], {
    cwd: root, env: { ...process.env, GOOS: "js", GOARCH: "wasm" }, stdio: "inherit",
  });
  const runtime = join(execFileSync("go", ["env", "GOROOT"], {cwd:root}).toString().trim(), "lib/wasm/wasm_exec.js");
  cargo("build", "--target", "wasm32-unknown-unknown", "--profile", "wasm", "-p", "recipe-wasm");
  execFileSync("cargo", ["run", "--locked", "-p", "recipe-wasm", "--example", "bind", "--",
    join(target, "wasm32-unknown-unknown/wasm/recipe_wasm.wasm"), out], { cwd: crates, stdio: "inherit" });
  copyFileSync(join(crates, "recipe-wasm/recipe.mjs"), join(out, "recipe.mjs"));
  writeFileSync(join(out, "package.json"), '{"type":"module"}\n');
  return { go, runtime };
}
