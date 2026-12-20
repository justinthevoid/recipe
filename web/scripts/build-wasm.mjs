import { fileURLToPath } from "node:url";
import { buildRustWasm } from "../../crates/recipe-wasm/build.mjs";

buildRustWasm(fileURLToPath(new URL("../src/generated/", import.meta.url)));
