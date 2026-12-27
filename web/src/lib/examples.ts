// Real renders of our own raw files. Scores are mean CIEDE2000 differences on 16-pixel blocks
// between Camera Raw and NX Studio, in the order of `photos`. Each look's photo was chosen before scoring,
// and the Lightroom edits were finished before any was converted.
export type Direction = { from: "lr" | "nx"; to: "lr" | "nx"; unedited: boolean };
type Group = Direction & {
	id: string;
	title: string;
	about: string;
	labels: [string, string];
	looks: { name: string; photo: string; scores: number[] }[];
};

// `trained` marks photos the converter learned from.
export const photos = [
	{ key: "bee", name: "Bee", alt: "A bumblebee on a red flower", trained: false },
	{
		key: "pond",
		name: "Pond",
		alt: "Clouds reflected in a pond between autumn trees",
		trained: false,
	},
	{
		key: "river",
		name: "River",
		alt: "A shallow river with autumn trees on both banks",
		trained: false,
	},
	{
		key: "statehouse",
		name: "State House",
		alt: "A red brick building with a white tower between office blocks",
		trained: true,
	},
	{ key: "tracks", name: "Tracks", alt: "Railroad tracks through autumn trees", trained: true },
	{ key: "dusk", name: "Dusk road", alt: "A road running toward hills at dusk", trained: true },
];

export const groups: Group[] = [
	{
		id: "to-nikon",
		title: "Lightroom preset to Nikon",
		about:
			"Six Lightroom edits, each made for the photo it’s shown on, plus a black-and-white preset. All were converted to NP3 the way the website does it by default.",
		labels: ["Lightroom", "Nikon"],
		from: "lr",
		to: "nx",
		unedited: true,
		looks: [
			{ name: "Copper Leaves", photo: "tracks", scores: [4.95, 3.11, 2.48, 1.83, 2.49, 1.86] },
			{ name: "Pollen", photo: "bee", scores: [3.43, 3.1, 2.57, 1.39, 2.4, 1.11] },
			{ name: "Deep Autumn", photo: "pond", scores: [4.24, 6.23, 5.61, 2.6, 4.11, 2.99] },
			{ name: "Soft Dusk", photo: "dusk", scores: [5.13, 3.55, 3.53, 2.23, 2.31, 2.1] },
			{ name: "River Rust", photo: "river", scores: [5.03, 4.65, 4.06, 2.48, 2.98, 2.47] },
			{ name: "Old Brick", photo: "statehouse", scores: [4.34, 5.07, 5.01, 2.37, 2.88, 2.13] },
			{ name: "Plain Mono", photo: "tracks", scores: [1.98, 3.46, 2.79, 0.84, 1.3, 1.03] },
		],
	},
	{
		id: "to-lightroom",
		title: "Nikon look to Lightroom",
		about: "Our eight free looks, converted to Lightroom presets the way the website does it.",
		labels: ["Nikon", "Lightroom"],
		from: "nx",
		to: "lr",
		unedited: false,
		looks: [
			{ name: "Harvest", photo: "tracks", scores: [3.69, 2.7, 2.54, 2.06, 4.26, 2.88] },
			{ name: "Meadow", photo: "river", scores: [3.61, 2.31, 2.29, 2.15, 3.06, 2.65] },
			{ name: "Daylight", photo: "pond", scores: [2.52, 2.33, 2.37, 2.06, 2.66, 1.89] },
			{ name: "Daylight Rich", photo: "dusk", scores: [1.73, 2.61, 2.56, 2.05, 2.66, 2.02] },
			{ name: "Bloom", photo: "bee", scores: [2.0, 3.17, 3.22, 2.36, 2.8, 2.33] },
			{ name: "Marquee", photo: "statehouse", scores: [2.92, 2.26, 2.17, 1.95, 2.28, 2.19] },
			{ name: "Silver", photo: "river", scores: [1.15, 0.92, 0.74, 1.32, 1.65, 1.19] },
			{ name: "Sorbet", photo: "statehouse", scores: [2.78, 3.21, 3.15, 2.16, 2.67, 2.19] },
		],
	},
];
