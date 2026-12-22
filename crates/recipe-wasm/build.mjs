import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

// Build exactly the package exercised by the API parity suite.
export function buildRustWasm(out) {
  const cwd = fileURLToPath(new URL("../", import.meta.url));
  const run = (...args) => execFileSync("cargo", [...args.slice(0, 1), "--locked", ...args.slice(1)], { cwd, stdio: "inherit" });
  const { target_directory } = JSON.parse(execFileSync("cargo",
    ["metadata", "--locked", "--no-deps", "--format-version=1"], { cwd }));
  const target = "wasm32-unknown-unknown";
  mkdirSync(out, { recursive: true });
  run("build", "--target", target, "--profile", "wasm", "-p", "recipe-wasm");
  run("run", "-p", "recipe-wasm", "--example", "bind", "--",
    join(target_directory, target, "wasm/recipe_wasm.wasm"), out);
  for (const file of ["recipe.mjs", "reverse-worker.mjs"]) {
    copyFileSync(join(cwd, "recipe-wasm", file), join(out, file));
  }
  writeFileSync(join(out, "package.json"), '{"type":"module"}\n');
}
