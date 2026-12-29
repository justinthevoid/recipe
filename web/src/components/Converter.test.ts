import { fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { inspect, report, validate, validName } from "../lib/conversion";
import { start } from "../lib/engine";
import Converter from "./Converter.svelte";

vi.mock("../lib/engine", () => ({ start: vi.fn() }));
const engine = {
	detectFormat: vi.fn(),
	convert: vi.fn(),
	look: vi.fn(),
	extractFullRecipe: vi.fn(),
	loadModel: vi.fn(),
	match: vi.fn(),
};
beforeEach(() => {
	vi.mocked(start).mockResolvedValue(engine);
	engine.detectFormat.mockResolvedValue("xmp");
	engine.convert.mockResolvedValue(new Uint8Array([1, 2]));
	engine.look.mockResolvedValue(new Uint8Array([5]));
	engine.loadModel.mockResolvedValue(new Uint8Array([3]));
	engine.match.mockResolvedValue({
		bytes: new Uint8Array([4]),
		card: {
			name: "Harvest",
			white_balance: "x",
			kelvin: 5300,
			ev_thirds: -4,
			active_d_lighting: "Off",
		},
	});
	engine.extractFullRecipe.mockImplementation(async (_, format) =>
		JSON.stringify(
			format === "xmp" ? { contrast: 12, texture: 15 } : { name: "Harvest", contrast: 12 },
		),
	);
	vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:sample");
	vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => {});
});
afterEach(() => {
	vi.restoreAllMocks();
	vi.clearAllMocks();
});

function mount() {
	render(Converter, {
		scenes: [
			{
				name: "Tracks",
				alt: "Railway tracks",
				look: "Harvest",
				href: "/looks/#harvest",
				thumb: "thumb.webp",
				before: { small: "bs.webp", large: "bl.webp" },
				after: { small: "as.webp", large: "al.webp" },
			},
		],
	});
	return screen.getByRole("button", { name: /Lightroom.*Nikon/ });
}

it("detects the destination, validates the filename, reports losses and releases downloads", async () => {
	engine.match.mockRejectedValueOnce(Error("unsupported"));
	await fireEvent.click(mount());
	const field = await screen.findByRole("textbox");
	const button = screen.getByRole("button", { name: "Convert to NP3" }) as HTMLButtonElement;
	await fireEvent.input(field, { target: { value: "?" } });
	expect(button.disabled).toBe(true);
	await fireEvent.input(field, { target: { value: "My file" } });
	await fireEvent.click(button);
	const link = await screen.findByRole("link", { name: "Download My file.np3" });
	expect(link.getAttribute("download")).toBe("My file.np3");
	expect(screen.getByText("Texture")).toBeTruthy();
	expect(screen.getByText(/Apply this edit/)).toBeTruthy();
	await fireEvent.click(screen.getByRole("button", { name: "Convert another" }));
	expect(URL.revokeObjectURL).toHaveBeenCalledWith("blob:sample");
	expect(screen.queryByRole("textbox")).toBeNull();
});

it("matches colors by default and lists the camera settings", async () => {
	await fireEvent.click(mount());
	await fireEvent.click(await screen.findByRole("button", { name: "Convert to NP3" }));
	await screen.findByRole("heading", { name: "Set these on your camera" });
	for (const value of ["5300 K", "−1 1/3 EV", "Off", "Texture"])
		expect(screen.getByText(value)).toBeTruthy();
	expect(screen.queryByRole("heading", { name: "Carried over" })).toBeNull();
	expect(engine.convert).not.toHaveBeenCalled();
});

it.each([
	["loadModel", "couldn’t load"],
	["match", "doesn’t support every setting"],
] as const)("explains the simpler conversion when %s fails", async (step, text) => {
	engine[step].mockRejectedValueOnce(Error());
	await fireEvent.click(mount());
	await fireEvent.click(await screen.findByRole("button", { name: "Convert to NP3" }));
	expect((await screen.findByRole("alert")).textContent).toContain(text);
	expect(screen.getByRole("heading", { name: "Carried over" })).toBeTruthy();
	expect(engine.convert).toHaveBeenCalledOnce();
});

const picture = () => new File([new Uint8Array([1])], "Harvest.np3");
async function convertPicture() {
	engine.detectFormat.mockResolvedValue("np3");
	engine.extractFullRecipe.mockResolvedValue('{"name":"Harvest","contrast":12}');
	mount();
	await fireEvent.change(document.querySelector("input[type=file]") as HTMLInputElement, {
		target: { files: [picture()] },
	});
	await fireEvent.click(await screen.findByRole("button", { name: "Convert to XMP" }));
}

it("matches the whole look for a Picture Control", async () => {
	await convertPicture();
	expect(await screen.findByText(/matched the whole look/)).toBeTruthy();
	expect(screen.queryByRole("heading", { name: "Carried over" })).toBeNull();
	expect(engine.convert).not.toHaveBeenCalled();
});

it("converts other Picture Controls setting by setting and says so", async () => {
	engine.look.mockRejectedValueOnce(Error("not Flexible Color"));
	await convertPicture();
	expect((await screen.findByRole("alert")).textContent).toContain("setting by setting");
	expect(engine.convert).toHaveBeenCalledOnce();
});

it("won't turn a preset with its colors in a table back into a Picture Control", async () => {
	const xml = `<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:PresetType="Normal" crs:CameraProfile="Camera Flexible Color"><crs:Look/></rdf:Description></rdf:RDF></x:xmpmeta>`;
	await expect(inspect(new File([xml], "Harvest.xmp"), engine)).rejects.toThrow("original .np3");
});

it("disables repeat picks while reading and recovers after an engine error", async () => {
	let fail!: () => void;
	vi.mocked(start).mockImplementationOnce(
		() =>
			new Promise((_, reject) => {
				fail = () => reject(Error());
			}),
	);
	const sample = mount();
	await fireEvent.click(sample);
	await waitFor(() => expect(fail).toBeTypeOf("function"));
	expect(screen.getByText("Reading…")).toBeTruthy();
	fail();
	expect((await screen.findByRole("alert")).textContent).toContain("couldn’t start");
	await fireEvent.click(sample);
	await screen.findByRole("textbox");
	await fireEvent.click(screen.getByRole("button", { name: "Remove file" }));
	expect(screen.queryByRole("alert")).toBeNull();
});

it("returns to the picker if conversion fails", async () => {
	engine.match.mockRejectedValueOnce("unsupported");
	engine.convert.mockRejectedValueOnce("unsupported");
	await fireEvent.click(mount());
	await fireEvent.click(await screen.findByRole("button", { name: "Convert to NP3" }));
	expect((await screen.findByRole("alert")).textContent).toContain("couldn’t be converted");
	expect(URL.createObjectURL).not.toHaveBeenCalled();
});

it.each([
	['crs:Name="Camera look"', ""],
	['crs:Name="Camera look" crs:CameraProfile="Camera Neutral"', ""],
	['crs:PresetType="Look"', "<crs:Name>Profile</crs:Name>"],
	['crs:Name="Profile"', '<crs:Look><rdf:Description crs:PresetType="Normal"/></crs:Look>'],
	['crs:PresetType="Normal" crs:RawFileName="scene.nef"', ""],
])("rejects a profile or sidecar before reading settings: %s", async (attributes, body) => {
	const xml = `<x:xmpmeta xmlns:x="adobe:ns:meta/">
	  <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
	    <rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" ${attributes}>${body}</rdf:Description>
	  </rdf:RDF>
	</x:xmpmeta>`;
	const file = new File([xml], "camera.xmp");
	await expect(inspect(file, engine)).rejects.toThrow("sidecar or profile");
	expect(engine.extractFullRecipe).not.toHaveBeenCalled();
});

it("compares active settings and flags masks separately", () => {
	expect(
		report(
			{ red: { hue: 0 }, contrast: 5, pointCurve: [{ input: 2 }], texture: 12 },
			{ contrast: 5, pointCurve: [{ input: 3 }] },
			true,
		),
	).toEqual({
		same: ["Contrast"],
		adjusted: ["Tone curve"],
		missing: ["Texture", "Local masks"],
	});
});
it.each([
	"file.zip",
	"photo.jpg",
	"old.ncp",
	"old.np2",
])("rejects %s before starting WASM", (file) => {
	expect(() => validate(new File(["x"], file))).toThrow();
});
it.each([
	"",
	" ",
	"test.",
	"NUL",
	"../bad",
	"bad:name",
])("rejects unsafe download stem %s", (name) => {
	expect(validName(name)).toBe(false);
});
