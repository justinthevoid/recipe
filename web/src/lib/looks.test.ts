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
	const converted = await engine.convert(np3, "np3", "xmp", false, false, "v5");
	expect(Buffer.from(converted).equals(xmp)).toBe(true);
});

it("matches colors with the shipped model and keeps the look's name", async () => {
	const model = new Uint8Array(readFileSync("../models/reverse-v5.bin"));
	const xmp = new Uint8Array(readFileSync("src/lib/harvest.xmp"));
	const { bytes, card } = await engine.convert(xmp, "xmp", "np3", false, false, "v5", model);
	expect(await name(bytes, "np3")).toBe(looks[0].name);
	expect(card.name).toBe(looks[0].name);
}, 180_000);

it("uses Harvest's settings as the converter sample, because its download can't go back to NP3", async () => {
	const sample = new Uint8Array(readFileSync("src/lib/harvest.xmp"));
	const fresh = await engine.convert(file(lookFile(looks[0], "np3")), "np3", "xmp");
	const settings = async (xmp: Uint8Array) =>
		JSON.parse(await engine.extractFullRecipe(xmp, "xmp"));
	expect(await settings(sample)).toEqual(await settings(fresh));
	expect(await name(await engine.convert(sample, "xmp", "np3"), "np3")).toBe("Harvest");
});
