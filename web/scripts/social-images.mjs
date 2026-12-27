// Generate the static link previews offline. The site build doesn't require Chromium.
import { execFileSync } from "node:child_process";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { chromium } from "@playwright/test";
import sharp from "sharp";
import { cards } from "../src/lib/social.ts";

const viewport = { width: 1200, height: 630 };
const asset = async (path, type) => `data:${type};base64,${await readFile(path, "base64")}`;
const display = await asset("static/fonts/bricolage-grotesque.woff2", "font/woff2");
const body = await asset("static/fonts/hanken-grotesk.woff2", "font/woff2");
const photo = async (name) => asset(`src/photos/${name}.webp`, "image/webp");
// Real renders. The default and examples cards are before/after pairs.
const names = [
	"tracks-before",
	"tracks-harvest",
	"coneflowers-bloom",
	"statehouse-marquee",
	"statehouse-harvest",
	"ceiling-harvest",
	"bee-silver",
	"examples/tracks-before",
	"examples/tracks-copper-leaves-nx",
];
const p = Object.fromEntries(
	await Promise.all(names.map(async (name) => [name, await photo(name)])),
);
const scenes = {
	default: [p["tracks-before"], p["tracks-harvest"]],
	"camera-support": [p["coneflowers-bloom"]],
	examples: [p["examples/tracks-before"], p["examples/tracks-copper-leaves-nx"]],
	guides: [p["statehouse-marquee"]],
	"open-source": [p["bee-silver"]],
	studio: [p["tracks-harvest"], p["statehouse-harvest"], p["ceiling-harvest"]],
};

await mkdir("static/og", { recursive: true });
const browser = await chromium.launch({
	executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
});
try {
	const page = await browser.newPage({ viewport, deviceScaleFactor: 2 });
	await page.setContent(`<!doctype html>
	<style>
		@font-face { font-family:Bricolage; src:url(${display}); font-weight:200 800 }
		@font-face { font-family:Hanken; src:url(${body}); font-weight:100 900 }
		* { box-sizing:border-box; margin:0 }
		body { display:grid; grid-template-columns:578px 1fr; background:#faf9f6; color:#1c1c19; font-family:Bricolage }
		figure { position:relative; overflow:hidden; display:flex; gap:6px; height:630px }
		img { height:100%; width:100%; min-width:0; object-fit:cover }
		/* One continuous crop: the after image shows to the right of the divider. */
		.default, .examples { --split:47% }
		.default img { object-position:55% center }
		.examples img { object-position:62% center }
		:is(.default, .examples) img + img { position:absolute; inset:0; clip-path:inset(0 0 0 var(--split)) }
		:is(.default, .examples)::after { content:""; position:absolute; inset:0 0 0 var(--split); border-left:4px solid #faf9f6 }
		figure:not(.default, .examples) svg { display:none }
		figure svg { position:absolute; z-index:1; width:72px; left:calc(var(--split) - 34px); top:365px }
		.camera-support img { object-position:45% center }
		.open-source img { object-position:40% center }
		main { padding:54px 48px 54px 60px; display:flex; flex-direction:column; align-items:flex-start }
		header { display:flex; gap:14px; align-items:center; font-size:50px; font-weight:740; letter-spacing:-.026em }
		h1,p { white-space:pre }
		h1 { margin:auto 0 28px; font-size:100px; font-weight:700; line-height:.96; letter-spacing:-.04em }
		p { font:520 38px/1.13 Hanken; letter-spacing:-.015em; min-height:86px }
	</style>
	<figure>
		<svg viewBox="0 0 72 72">
			<circle cx="36" cy="36" r="36" fill="#faf9f6"/>
			<path d="M21 29H51l-9-9M51 43H21l9 9" fill="none" stroke="#1c1c19" stroke-width="4" stroke-linecap="round" stroke-linejoin="round"/>
		</svg>
	</figure>
	<main>
		<header><svg width="60" viewBox="0 0 36 32" fill="currentColor"><path d="M1 5h10v22H1zM13 5h7l4 22h-7zM22 5h7l6 22h-7z"/></svg>Recipe</header>
		<h1></h1>
		<p></p>
	</main>`);
	for (const [key, { title, subtitle }] of Object.entries(cards)) {
		await page.evaluate(
			async ({ key, title, subtitle, photos }) => {
				const figure = document.querySelector("figure");
				figure.className = key;
				for (const image of figure.querySelectorAll("img")) image.remove();
				document.querySelector("h1").textContent = title;
				document.querySelector("p").textContent = subtitle;
				for (const src of photos) {
					const image = new Image();
					image.src = src;
					figure.append(image);
					await image.decode();
				}
				await document.fonts.ready;
				for (const font of document.fonts) if (font.status !== "loaded") throw Error(font.family);
				for (const el of document.querySelectorAll("h1,p")) {
					if (
						el.getBoundingClientRect().right > innerWidth - 35 ||
						el.getBoundingClientRect().bottom > innerHeight - 35
					)
						throw Error(`Text overflow in ${key}`);
				}
			},
			{ key, title, subtitle, photos: scenes[key] },
		);
		// Downsample for crisp small type. ExifTool also removes the PNG density chunk.
		const png = await sharp(await page.screenshot())
			.resize(viewport)
			.png({ compressionLevel: 9 })
			.toBuffer();
		await writeFile(`static/og/${key}.png`, png);
	}
} finally {
	await browser.close();
}
execFileSync("exiftool", [
	"-overwrite_original",
	"-all=",
	...Object.keys(cards).map((key) => `static/og/${key}.png`),
]);
