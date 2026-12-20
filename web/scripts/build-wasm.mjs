import { fileURLToPath } from "node:url";
import { buildRustWasm } from "../../crates/recipe-wasm/build.mjs";
import { provisionPagesRust } from "./pages-rust.mjs";

if (process.env.CF_PAGES === "1") {
	await provisionPagesRust();
}
buildRustWasm(fileURLToPath(new URL("../src/generated/", import.meta.url)));
