// Real renders of our own raw files, chosen after we saw the results. Each score is the mean CIEDE2000
// difference on 16-pixel blocks between the full Camera Raw and NX Studio renders, before cropping.
export type Example = {
	look: string;
	photo: string;
	alt: string;
	score: number;
	/** The converter learned from this photo. */
	trained: boolean;
	note?: string;
};
type Group = {
	id: string;
	title: string;
	about: string;
	labels: [string, string];
	from: "lr" | "nx";
	to: "lr" | "nx";
	examples: Example[];
};

export const groups: Group[] = [
	{
		id: "to-nikon",
		title: "Lightroom preset to Nikon",
		about:
			"Five Lightroom edits, each made for the photo it’s shown on, and one black-and-white preset. All were converted to NP3 the way the website does it.",
		labels: ["Lightroom", "Nikon"],
		from: "lr",
		to: "nx",
		examples: [
			{
				look: "Copper Leaves",
				photo: "tracks",
				alt: "Railroad tracks through autumn trees",
				score: 2.49,
				trained: true,
			},
			{
				look: "Soft Dusk",
				photo: "road",
				alt: "A road running toward pink hills at dusk",
				score: 2.1,
				trained: true,
				note: "Road signs removed on both sides",
			},
			{
				look: "Autumn River",
				photo: "river",
				alt: "Clouds reflected in a still river between autumn trees",
				score: 2.3,
				trained: false,
			},
			{
				look: "Snow Sunset",
				photo: "snow",
				alt: "A bare tree in a snowy field at sunset",
				score: 2.21,
				trained: false,
			},
			{
				look: "Old Brick",
				photo: "statehouse",
				alt: "A red brick building with a white tower between office blocks",
				score: 2.37,
				trained: true,
			},
			{
				look: "Plain Mono",
				photo: "stone",
				alt: "Carved stone arches under a round skylight",
				score: 1.31,
				trained: false,
			},
		],
	},
	{
		id: "to-lightroom",
		title: "Nikon look to Lightroom",
		about: "Five of our free looks, converted to Lightroom presets the way the website does it.",
		labels: ["Nikon", "Lightroom"],
		from: "nx",
		to: "lr",
		examples: [
			{
				look: "Bloom",
				photo: "bee",
				alt: "A bumblebee on a red flower",
				score: 0.66,
				trained: false,
			},
			{
				look: "Meadow",
				photo: "coneflowers",
				alt: "Pink coneflowers against green leaves",
				score: 0.61,
				trained: false,
			},
			{
				look: "Daylight",
				photo: "mirror",
				alt: "A mountain and pine trees reflected in a still lake",
				score: 0.75,
				trained: false,
			},
			{
				look: "Harvest",
				photo: "ceiling",
				alt: "Rows of glowing lamps in a carved ceiling",
				score: 0.79,
				trained: true,
			},
			{
				look: "Silver",
				photo: "fog",
				alt: "A wooded island in fog on a calm lake",
				score: 0.32,
				trained: false,
			},
		],
	},
];
