import parameters from "../../../models/reverse-v5.bin?url";
import load from "../generated/recipe.mjs";
import binary from "../generated/recipe_wasm_bg.wasm?url";

type Format = "np3" | "xmp";
export interface Card {
	name: string;
	white_balance: string;
	kelvin?: number;
	ev_thirds: number;
	active_d_lighting: string;
}
export interface Api {
	detectFormat(data: Uint8Array): Promise<Format>;
	extractFullRecipe(data: Uint8Array, format: Format): Promise<string>;
	convert(data: Uint8Array, source: Format, target: Format): Promise<Uint8Array>;
	convert(
		data: Uint8Array,
		source: "np3",
		target: "xmp",
		flatten: false,
		densify: false,
		engine: "v5",
	): Promise<Uint8Array>;
	convert(
		data: Uint8Array,
		source: "xmp",
		target: "np3",
		flatten: false,
		densify: false,
		engine: "v5",
		model: Uint8Array,
	): Promise<{ bytes: Uint8Array; card: Card }>;
}
export interface Engine extends Pick<Api, "detectFormat" | "extractFullRecipe"> {
	convert(data: Uint8Array, source: Format, target: Format): Promise<Uint8Array>;
	/** Turn a Flexible Color Picture Control into a Lightroom look. Rejects other Picture Controls. */
	look(data: Uint8Array): Promise<Uint8Array>;
	/** Download the color model. Call this before match. */
	loadModel(): Promise<Uint8Array>;
	/** Fit a Lightroom look to a Picture Control and camera settings. */
	match(data: Uint8Array, model: Uint8Array): Promise<{ bytes: Uint8Array; card: Card }>;
}
export async function start(): Promise<Engine> {
	const api: Api = await load({ module_or_path: binary });
	let model: Uint8Array | undefined;
	return {
		detectFormat: api.detectFormat,
		extractFullRecipe: api.extractFullRecipe,
		convert: (data, source, target) => api.convert(data, source, target),
		look: (data) => api.convert(data, "np3", "xmp", false, false, "v5"),
		async loadModel() {
			if (!model) {
				const response = await fetch(parameters);
				if (!response.ok) throw Error(`Color model unavailable (${response.status})`);
				model = new Uint8Array(await response.arrayBuffer());
			}
			return model;
		},
		match: (data, model) => api.convert(data, "xmp", "np3", false, false, "v5", model),
	};
}
