// Our own Picture Controls. Each NP3 was rendered in Nikon NX Studio for the sample photos.
// The XMP files were made from the NP3s with the Recipe CLI.
export type Look = {
	slug: string;
	name: string;
	summary: string;
	bestFor: string;
};

export const looks: Look[] = [
	{
		slug: "harvest",
		name: "Harvest",
		summary: "Warm, golden color with deep oranges and soft highlights.",
		bestFor: "Autumn, golden hour, brick and wood",
	},
	{
		slug: "meadow",
		name: "Meadow",
		summary: "The warmth of Harvest with greens that stay green.",
		bestFor: "Summer foliage, gardens and parks",
	},
	{
		slug: "daylight",
		name: "Daylight",
		summary: "Clean color with deep blues and gentle contrast.",
		bestFor: "Water, sky and travel",
	},
	{
		slug: "daylight-rich",
		name: "Daylight Rich",
		summary: "Daylight with more color and denser blues.",
		bestFor: "Bright days, lakes and mountains",
	},
	{
		slug: "bloom",
		name: "Bloom",
		summary: "Saturated and punchy, with highlights that hold.",
		bestFor: "Flowers, summer and colorful scenes",
	},
	{
		slug: "marquee",
		name: "Marquee",
		summary: "A cinema print feel: warm midtones, soft blacks and a hint of teal.",
		bestFor: "Dusk, city streets and interiors",
	},
	{
		slug: "silver",
		name: "Silver",
		summary: "Black and white with held highlights and darker blue skies.",
		bestFor: "Fog, clouds, texture and bold shapes",
	},
	{
		slug: "sorbet",
		name: "Sorbet",
		summary: "Soft pastel color with open shadows.",
		bestFor: "Bright, airy scenes and architecture",
	},
];

export const lookFile = (look: Look, format: "np3" | "xmp") =>
	`/looks/${look.name.replaceAll(" ", "-")}.${format}`;

export const byName = (name: string) => {
	const look = looks.find((item) => item.name === name);
	if (!look) throw Error(`Unknown look ${name}`);
	return look;
};
