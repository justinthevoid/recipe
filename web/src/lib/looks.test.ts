import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
import load from "../generated/recipe.mjs";
import type { Engine } from "./engine";
import { lookFile, looks } from "./looks";

const engine: Engine = await load({
	module_or_path: readFileSync("src/generated/recipe_wasm_bg.wasm"),
});
const file = (path: string) => new Uint8Array(readFileSync(`static${path}`));
const name = async (bytes: Uint8Array, format: "np3" | "xmp") =>
	JSON.parse(await engine.extractFullRecipe(bytes, format)).name;

it.each(looks)("$name downloads keep the look's name", async (look) => {
	const np3 = file(lookFile(look, "np3"));
	const xmp = file(lookFile(look, "xmp"));
	expect(await name(np3, "np3")).toBe(look.name);
	expect(await name(xmp, "xmp")).toBe(look.name);
	expect(await name(await engine.convert(xmp, "xmp", "np3"), "np3")).toBe(look.name);
	expect(await name(await engine.convert(np3, "np3", "xmp"), "xmp")).toBe(look.name);
});

it("uses the downloadable Harvest preset as the converter sample", () => {
	const sample = readFileSync("src/lib/harvest.xmp");
	expect(sample.equals(readFileSync("static/looks/Harvest.xmp"))).toBe(true);
});
