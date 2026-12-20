import { rmSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { buildRustWasm } from "../../crates/recipe-wasm/build.mjs";
import { provisionPagesRust } from "./pages-rust.mjs";

if (process.env.CF_PAGES === "1") {
	// The legacy Pages command leaves a Go binary in the static directory.
	rmSync(new URL("../public/recipe.wasm", import.meta.url), { force: true });
	await provisionPagesRust();
}
buildRustWasm(fileURLToPath(new URL("../src/generated/", import.meta.url)));
