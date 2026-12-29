import type { Card, Engine } from "./engine";
import sample from "./harvest.xmp?raw";
import { byName, lookFile } from "./looks";

type Format = "xmp" | "np3";
type Settings = Record<string, unknown>;
export type Input = File | Format;
export type Preset = Awaited<ReturnType<typeof inspect>>;
export type Result = Awaited<ReturnType<typeof convert>>;
export type State =
	| { step: "pick"; error?: string }
	| { step: "reading" }
	| { step: "ready" | "converting"; preset: Preset }
	| { step: "done"; result: Result };

export function validName(name: string) {
	return (
		!!name.trim() &&
		!/[\\/:*?"<>|]|[. ]$/.test(name) &&
		!/^(con|prn|aux|nul|com[1-9]|lpt[1-9])(\.|$)/i.test(name) &&
		new TextEncoder().encode(name).length <= 240
	);
}

export function validate(input: Input) {
	if (typeof input === "string") return;
	if (/\.zip$/i.test(input.name)) throw Error("Unzip the pack, then choose one XMP or NP3 preset.");
	if (!/\.(xmp|np3)$/i.test(input.name))
		throw Error(
			"Choose a Lightroom .xmp or Nikon .np3 preset. Photos and older .ncp or .np2 files won’t work.",
		);
	if (!input.size || input.size > 4 * 1024 * 1024)
		throw Error("Choose one non-empty preset up to 4 MB.");
}

function isAdjustment(key: string) {
	return (
		/^(Exposure|Contrast|Highlights|Shadows|Whites|Blacks|Clarity)2012$/.test(key) ||
		/^(Vibrance|Saturation|Sharpness|Tint|Temperature|Texture|Dehaze)$/.test(key) ||
		/^(ToneCurvePV2012|ColorGrade|SplitToning|Parametric)/.test(key) ||
		/^(Hue|Saturation|Luminance)Adjustment/.test(key)
	);
}

// An XMP container may also hold photo edits or a camera profile.
function checkXmp(data: Uint8Array) {
	const doc = new DOMParser().parseFromString(new TextDecoder().decode(data), "application/xml");
	const ns = "http://ns.adobe.com/camera-raw-settings/1.0/";
	const description = doc.getElementsByTagNameNS(
		"http://www.w3.org/1999/02/22-rdf-syntax-ns#",
		"Description",
	)[0];
	if (doc.querySelector("parsererror") || !description)
		throw Error("This XMP is damaged or incomplete. Export the preset again.");

	// Profiles can have a Name too. Only the outer description identifies the
	// file, even when it contains nested Camera Raw settings.
	const fields = Array.from(description.children).filter((child) => child.namespaceURI === ns);
	const field = (key: string) =>
		description.getAttributeNS(ns, key) ??
		fields.find((child) => child.localName === key)?.textContent?.trim();
	// The untyped golden preset has a name and tone adjustments. A name
	// alone, or a name with only profile metadata, is ambiguous.
	const type = field("PresetType");
	const legacyPreset =
		type == null &&
		field("Name")?.trim() &&
		[...description.attributes, ...fields].some(
			(node) => node.namespaceURI === ns && isAdjustment(node.localName),
		);
	if (field("RawFileName") || (type !== "Normal" && !legacyPreset)) {
		throw Error(
			"This looks like a photo sidecar or profile. Export a single preset from Lightroom’s Presets panel.",
		);
	}
	// Recipe's own Nikon to Lightroom presets keep their colors in a Look, which
	// the converter can't read. Without this, the NP3 would come out plain.
	if (
		field("CameraProfile") === "Camera Flexible Color" &&
		fields.some((f) => f.localName === "Look")
	)
		throw Error(
			"This preset was made from a Nikon Picture Control, and its colors can’t be converted back. Use the original .np3 file.",
		);
	return [
		"MaskGroupBasedCorrections",
		"PaintBasedCorrections",
		"GradientBasedCorrections",
		"CircularGradientBasedCorrections",
	].some((key) => field(key) != null);
}

// The real Harvest Picture Control, so the sample keeps its tone curve and name.
async function sampleNp3() {
	const response = await fetch(lookFile(byName("Harvest"), "np3"));
	if (!response.ok) throw Error(`Sample unavailable (${response.status})`);
	return new Uint8Array(await response.arrayBuffer());
}

export async function inspect(input: Input, engine: Engine) {
	const bytes =
		input === "np3"
			? await sampleNp3()
			: input === "xmp"
				? new TextEncoder().encode(sample)
				: new Uint8Array(await input.arrayBuffer());
	const source = await engine.detectFormat(bytes);
	const file = typeof input === "string" ? `Harvest.${source}` : input.name;
	if (!file.toLowerCase().endsWith(`.${source}`))
		throw Error(
			"The file extension doesn’t match its contents. Export a fresh copy of the preset.",
		);
	const masks = source === "xmp" && checkXmp(bytes);
	const settings: Settings = JSON.parse(await engine.extractFullRecipe(bytes, source));
	const target: Format = source === "xmp" ? "np3" : "xmp";
	const stem = file.slice(0, -4);
	return { file, source, target, bytes, settings, masks, stem: validName(stem) ? stem : "Recipe" };
}

const labels: Record<string, string> = {
	exposure: "Exposure",
	contrast: "Contrast",
	highlights: "Highlights",
	shadows: "Shadows",
	whites: "Whites",
	blacks: "Blacks",
	clarity: "Clarity",
	texture: "Texture",
	dehaze: "Dehaze",
	vibrance: "Vibrance",
	saturation: "Saturation",
	sharpness: "Sharpening",
	midRangeSharpening: "Mid-range sharpening",
	temperature: "Temperature",
	tint: "Tint",
	incrementalTemperature: "Warmth offset",
	incrementalTint: "Tint offset",
	red: "Reds",
	orange: "Oranges",
	yellow: "Yellows",
	green: "Greens",
	aqua: "Aquas",
	blue: "Blues",
	purple: "Purples",
	magenta: "Magentas",
	colorGrading: "Color grading",
	pointCurve: "Tone curve",
	pointCurveRed: "Red curve",
	pointCurveBlue: "Blue curve",
	pointCurveGreen: "Green curve",
	grainAmount: "Grain",
	vignetteAmount: "Vignette",
	cameraProfileName: "Camera profile",
	cameraProfile: "Calibration",
};

function active(value: unknown): boolean {
	return value && typeof value === "object" ? Object.values(value).some(active) : Boolean(value);
}

export function report(before: Settings, after: Settings, masks: boolean) {
	const same: string[] = [],
		adjusted: string[] = [],
		missing: string[] = [];
	for (const [key, label] of Object.entries(labels)) {
		if (!active(before[key])) continue;
		if (!active(after[key])) missing.push(label);
		else if (JSON.stringify(before[key]) === JSON.stringify(after[key])) same.push(label);
		else adjusted.push(label);
	}
	if (masks) missing.push("Local masks");
	return { same, adjusted, missing };
}

// Effects that depend on nearby pixels, so a color match can't include them.
const local = ["Texture", "Grain", "Vignette", "Local masks"];

async function matchColors(bytes: Uint8Array, engine: Engine, settings: Settings) {
	// Recipe writes this profile when it turns an NP3 into an XMP. The sliders
	// are then the camera's own, so copying them gives the look back.
	if (settings.cameraProfileName === "Camera Flexible Color") return {};
	let model: Uint8Array;
	try {
		model = await engine.loadModel();
	} catch {
		return {
			notice:
				"Color matching couldn’t load, so we converted this preset setting by setting. Check your connection and try again for a closer match.",
		};
	}
	try {
		return await engine.match(bytes, model);
	} catch {
		return {
			notice:
				"Color matching doesn’t support every setting in this preset, so we converted it setting by setting.",
		};
	}
}

// The whole look goes into a color table, which is much closer than copying the
// settings. Only Flexible Color Picture Controls can be converted this way.
async function buildLook(bytes: Uint8Array, engine: Engine) {
	try {
		return { bytes: await engine.look(bytes), table: true };
	} catch {
		return {
			notice:
				"Recipe can’t match the whole look for this Picture Control, so we converted it setting by setting.",
		};
	}
}

export async function convert(preset: Preset, name: string, engine: Engine) {
	const { bytes, source, target, settings, masks, file } = preset;
	const match: { bytes?: Uint8Array; card?: Card; table?: boolean; notice?: string } =
		target === "np3" ? await matchColors(bytes, engine, settings) : await buildLook(bytes, engine);
	const data = match.bytes ?? (await engine.convert(bytes, source, target));
	const output: Settings = JSON.parse(await engine.extractFullRecipe(data, target));
	const changes = report(settings, output, masks);
	// A match refits every control, so comparing sliders would mislead.
	if (match.card) changes.missing = changes.missing.filter((label) => local.includes(label));
	return {
		...changes,
		card: match.card,
		table: match.table,
		notice: match.notice,
		file,
		target,
		name: String(output.name || settings.name || "").trim() || name,
		download: `${name}.${target}`,
		blob: new Blob([new Uint8Array(data)], { type: "application/octet-stream" }),
	};
}
