export const cards = {
	default: {
		title: "Lightroom\nto Nikon",
		subtitle: "Convert presets both ways.",
		photo: "Sunset in the Dolomites before and after the Alpine Fade sample filter.",
	},
	"camera-support": {
		title: "Camera\nsupport",
		subtitle: "Find Nikon cameras with\nFlexible Color.",
		photo: "Sunlight on the cliffs of the Dolomites.",
	},
	guides: {
		title: "Preset\nguides",
		subtitle: "Install a look on your Nikon\nor in Lightroom.",
		photo: "Houses on a San Francisco hillside.",
	},
	"open-source": {
		title: "Open\nsource",
		subtitle: "Explore the code and CLI.",
		photo: "Snowy peaks in black and white.",
	},
	studio: {
		title: "Recipe\nStudio",
		subtitle: "Try one look across\ndifferent scenes.",
		photo: "A city street and two mountain scenes.",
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
