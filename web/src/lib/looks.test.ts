import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
import load from "../generated/recipe.mjs";
import type { Api } from "./engine";
import { lookFile, looks } from "./looks";

const engine: Api = await load({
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

it("matches colors with the shipped model and keeps the look's name", async () => {
	const model = new Uint8Array(readFileSync("../models/reverse-v5.bin"));
	const xmp = file(lookFile(looks[0], "xmp"));
	const { bytes, card } = await engine.convert(xmp, "xmp", "np3", false, false, "v5", model);
	expect(await name(bytes, "np3")).toBe(looks[0].name);
	expect(card.name).toBe(looks[0].name);
}, 180_000);

it("uses the downloadable Harvest preset as the converter sample", () => {
	const sample = readFileSync("src/lib/harvest.xmp");
	expect(sample.equals(readFileSync("static/looks/Harvest.xmp"))).toBe(true);
});
