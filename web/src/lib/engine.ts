import load from "../generated/recipe.mjs";
import binary from "../generated/recipe_wasm_bg.wasm?url";

type Format = "np3" | "xmp";
export interface Engine {
	detectFormat(data: Uint8Array): Promise<Format>;
	extractFullRecipe(data: Uint8Array, format: Format): Promise<string>;
	convert(data: Uint8Array, source: Format, target: Format): Promise<Uint8Array>;
}
export async function start(): Promise<Engine> {
	return load({ module_or_path: binary });
}
