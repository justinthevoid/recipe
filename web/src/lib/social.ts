export const cards = {
	default: {
		title: "Lightroom\nto Nikon",
		subtitle: "Convert presets both ways.",
		photo: "Autumn railway tracks before and after the Harvest look.",
	},
	"camera-support": {
		title: "Camera\nsupport",
		subtitle: "Find Nikon cameras with\nFlexible Color.",
		photo: "Pink coneflowers in the Bloom look.",
	},
	examples: {
		title: "Before\nand after",
		subtitle: "Real renders from Camera Raw\nand NX Studio.",
		photo: "Autumn railway tracks, unedited and with the Copper Leaves look.",
	},
	guides: {
		title: "Preset\nguides",
		subtitle: "Install a look on your Nikon\nor in Lightroom.",
		photo: "A brick colonial building among office towers in the Marquee look.",
	},
	"open-source": {
		title: "Open\nsource",
		subtitle: "Explore the code and CLI.",
		photo: "A bumblebee on a flower in the black and white Silver look.",
	},
	studio: {
		title: "Recipe\nStudio",
		subtitle: "Try one look across\ndifferent scenes.",
		photo: "The Harvest look on autumn trees, a city building and a ceiling.",
	},
};

export function socialImage(path: string) {
	const section = path.split("/")[1];
	const key = Object.hasOwn(cards, section) ? (section as keyof typeof cards) : "default";
	const { title, subtitle, photo } = cards[key];
	return {
		path: `/og/${key}.png`,
		alt: `${key === "studio" ? "" : "Recipe · "}${title}. ${subtitle} ${photo}`.replaceAll(
			"\n",
			" ",
		),
	};
}
