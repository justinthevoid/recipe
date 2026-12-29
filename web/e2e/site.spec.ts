import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";

const site = "https://recipe.shuttercoach.app";
const mentor = "https://shuttercoach.app";

async function audit(page: Page) {
	const { violations } = await new AxeBuilder({ page }).analyze();
	const serious = violations.filter((v) => v.impact === "critical" || v.impact === "serious");
	expect.soft(serious.map((v) => [page.url(), v.id, v.nodes.map((n) => n.target)])).toEqual([]);
}

for (const [width, height] of [
	[390, 844],
	[1440, 900],
]) {
	test(`Photo comparison at ${width}`, async ({ page }) => {
		await page.setViewportSize({ width, height });
		const requests: string[] = [];
		page.on("request", (req) => requests.push(req.url()));
		await page.goto("/");
		await page.waitForSelector("astro-island:not([ssr])");
		await page.evaluate(() => document.fonts.ready);
		expect(requests.filter((url) => url.endsWith(".wasm"))).toEqual([]);
		if (process.env.SCREENSHOTS)
			await page.screenshot({ path: `docs/screenshots/convert-${width}.png` });
		await audit(page);
		const lcp = await page.evaluate(
			() =>
				new Promise<number>((resolve) => {
					const observer = new PerformanceObserver((list) => {
						observer.disconnect();
						resolve(list.getEntries().at(-1)?.startTime ?? 0);
					});
					observer.observe({ type: "largest-contentful-paint", buffered: true });
				}),
		);
		console.log("Local LCP at", width, Math.round(lcp), "ms");
		const slider = page.getByRole("slider");
		await slider.press("ArrowRight");
		await expect(slider).toHaveValue("44");
		await page.getByRole("button", { name: "River bend" }).click();
		await expect(page.getByAltText("A rocky river bend under autumn trees")).toBeVisible();
		await expect(page.getByRole("link", { name: "Silver" })).toHaveAttribute(
			"href",
			"/looks/#silver",
		);
		await page.getByRole("button", { name: "Side by side" }).click();
		await expect(slider).toHaveCount(0);
		if (width < 820) {
			await page.getByRole("button", { name: "Menu" }).click();
			await expect(page.getByRole("navigation")).toBeVisible();
		}
		const toggle = page.getByLabel("Browse guides");
		await toggle.press("Enter");
		const nx = page
			.getByRole("navigation")
			.getByRole("link", { name: "Use a recipe in NX Studio" });
		await expect(nx).toBeVisible();
		await expect(nx).toHaveAttribute("href", "/guides/nx-studio/");
		await audit(page);
		await page.keyboard.press("Escape");
		await expect(nx).toBeHidden();
		await expect(toggle).toBeFocused();
		if (width < 820) {
			await page.keyboard.press("Escape");
			await expect(page.getByRole("navigation")).toBeHidden();
		}
	});
}

for (const [source, target, input] of [
	["xmp", "np3", "src/lib/harvest.xmp"],
	["xmp", "np3", "../internal/reverse/testdata/v5-0.xmp"],
	["xmp", "np3", "../cmd/goldengen/testdata/canonical.xmp"],
	["np3", "xmp", "static/looks/Harvest.np3"],
	// Not a Flexible Color control, so it converts setting by setting.
	["np3", "xmp", "../internal/formats/np3/testdata/curve_tests/CLI_synthetic_look.np3"],
]) {
	test(`${source} conversion matches Go CLI for ${input}`, async ({ page }, info) => {
		// Color matching takes seconds here and in the Go CLI, longer on a busy CI machine.
		test.setTimeout(180_000);
		const expected = info.outputPath(`reference.${target}`);
		execFileSync(
			"go",
			["run", "./cmd/cli", "convert", resolve(input), "--to", target, "--output", expected].concat(
				input.includes("Harvest.np3") ? ["--engine", "v5"] : [],
			),
			{ cwd: ".." },
		);
		const unexpected: string[] = [];
		page.on("request", (request) => {
			if (request.method() !== "GET" || !request.url().startsWith("http://127.0.0.1:4378/"))
				unexpected.push(request.url());
		});
		await page.goto("/");
		await page.waitForSelector("astro-island:not([ssr])");
		const credit = page.locator("main").getByRole("link", { name: "ShutterCoach" });
		await expect(credit).toHaveCount(0);
		await page.locator("input[type=file]").setInputFiles(input);
		const field = page.getByRole("textbox");
		await field.fill("wrong/name");
		const submit = page.getByRole("button", { name: `Convert to ${target.toUpperCase()}` });
		await expect(submit).toBeDisabled();
		await field.fill("My look");
		await audit(page);
		await submit.click();
		const link = page.getByRole("link", { name: `Download My look.${target}` });
		await expect(link).toBeVisible({ timeout: 60_000 });
		await expect(credit).toHaveAttribute("href", mentor);
		const top = (await credit.boundingBox())?.y ?? -1;
		for (const prior of [link, page.locator("aside")]) {
			const box = await prior.boundingBox();
			expect(top).toBeGreaterThan(box ? box.y + box.height : Infinity);
		}
		await expect(
			input.includes("Harvest.np3")
				? page.getByText("Recipe matched the whole look")
				: page.getByRole("heading", {
						// Harvest was made from an NP3, so it isn't matched.
						name:
							target === "np3" && !input.includes("harvest")
								? "Set these on your camera"
								: "Carried over",
					}),
		).toBeVisible();
		await audit(page);
		const pending = page.waitForEvent("download");
		await link.click();
		const download = await pending;
		expect(download.suggestedFilename()).toBe(`My look.${target}`);
		expect(readFileSync(await download.path())).toEqual(readFileSync(expected));
		if (target === "xmp") {
			await page.getByRole("tab", { name: "Lightroom" }).press("ArrowRight");
			await expect(page.getByRole("tabpanel")).toContainText("Develop");
		} else await expect(page.locator("aside")).toContainText("NIKON/CUSTOMPC");
		await page.getByRole("button", { name: "Convert another" }).click();
		await expect(page.getByRole("button", { name: "Choose preset" })).toBeVisible();
		await expect(credit).toHaveCount(0);
		expect(unexpected).toEqual([]);
	});
}

test("A preset color matching can’t handle converts setting by setting", async ({ page }) => {
	const buffer = Buffer.from(
		readFileSync("../internal/reverse/testdata/v5-0.xmp", "utf8").replace(
			"crs:ColorGradeBlending=",
			'crs:ConvertToGrayscale="unknown" crs:ColorGradeBlending=',
		),
	);
	const notice = page.getByText("we converted it setting by setting");
	const card = page.getByRole("heading", { name: "Set these on your camera" });
	await page.goto("/");
	await page.waitForSelector("astro-island:not([ssr])");
	await page
		.locator("input[type=file]")
		.setInputFiles({ name: "invalid.xmp", mimeType: "text/xml", buffer });
	await page.getByRole("button", { name: "Convert to NP3" }).click();
	await expect(notice).toBeVisible();
	await expect(card).toHaveCount(0);
	await audit(page);
});

// Include spaced and compact Nikon model names, even when the brand is omitted.
const cameraModel = /\b(?:Z[\s-]*(?:fc?|r|\d{1,2}(?:[\s-]*i{1,3}c?)?)|D\d{1,4}s?)\b/i;

test("Share images contain only 1200 × 630 RGB pixels", async ({ request }) => {
	for (const name of ["default", "camera-support", "examples", "guides", "open-source", "studio"]) {
		const response = await request.get(`/og/${name}.png`);
		expect(response.status()).toBe(200);
		expect(response.headers()["content-type"]).toContain("image/png");
		const png = await response.body();
		expect(png.readUInt32BE(16)).toBe(1200);
		expect(png.readUInt32BE(20)).toBe(630);
		expect(png[25]).toBe(2); // Truecolor without alpha
		const chunks = new Set<string>();
		for (let offset = 8; offset < png.length; offset += 12 + png.readUInt32BE(offset)) {
			chunks.add(png.toString("ascii", offset + 4, offset + 8));
		}
		expect([...chunks]).toEqual(["IHDR", "IDAT", "IEND"]);
	}
});

const pageCards: Record<string, string> = {
	"/camera-support/": "camera-support",
	"/examples/": "examples",
	"/studio/": "studio",
	"/open-source/": "open-source",
};

async function checkShareCopy(page: Page, route: string) {
	const card = route.startsWith("/guides/") ? "guides" : (pageCards[route] ?? "default");
	const url = `${site}/og/${card}.png`;
	const meta = (key: string) =>
		page.locator(`meta[${key.startsWith("og:") ? "property" : "name"}="${key}"]`);
	for (const key of ["og:image", "twitter:image"])
		await expect(meta(key)).toHaveAttribute("content", url);
	await expect(meta("og:image:width")).toHaveAttribute("content", "1200");
	await expect(meta("og:image:height")).toHaveAttribute("content", "630");
	await expect(meta("og:image:type")).toHaveAttribute("content", "image/png");
	const alt = await meta("og:image:alt").getAttribute("content");
	expect(alt).toContain("Recipe");
	await expect(meta("twitter:image:alt")).toHaveAttribute("content", alt ?? "");

	const copy = await page
		.locator(
			'title, meta[content], script[type="application/ld+json"], h1, .lead, img[alt], figcaption, .samples',
		)
		.evaluateAll((elements) =>
			elements.map(
				(el) => el.getAttribute("content") ?? el.getAttribute("alt") ?? el.textContent ?? "",
			),
		);
	for (const text of copy) expect.soft(text, route).not.toMatch(cameraModel);
	if (route === "/") {
		await expect(
			page.getByRole("link", { name: "Nikon cameras with Flexible Color" }),
		).toHaveAttribute("href", "/camera-support/");
		await expect(meta("description")).toHaveAttribute(
			"content",
			/Nikon cameras with Flexible Color/,
		);
	}
}

test("Check the static routes, links and narrow layouts", async ({ page, request }) => {
	expect((await request.get("/demo-preset.np3")).status()).toBe(404);
	const index = await (await request.get("/sitemap-index.xml")).text();
	expect(index).toContain(`<loc>${site}/sitemap-0.xml</loc>`);
	const xml = await (await request.get("/sitemap-0.xml")).text();
	for (const [, url] of xml.matchAll(/<loc>(.*?)<\/loc>/g)) {
		expect(new URL(url).origin).toBe(site);
	}
	const routes = Array.from(xml.matchAll(/<loc>(.*?)<\/loc>/g), (m) => new URL(m[1]).pathname);
	expect(routes.filter((path) => path.startsWith("/guides/"))).toHaveLength(9);
	expect(routes).toContain("/guides/nx-studio/");
	expect(routes).not.toContain("/404/");
	const ids = new Map<string, string[]>();
	const links: string[] = [];
	for (const route of [...routes, "/404.html"]) {
		await page.setViewportSize({ width: 320, height: 740 });
		await page.goto(route);
		await expect(page.locator("h1")).toHaveCount(1);
		const canonical = site + (route === "/404.html" ? "/404/" : route);
		await expect(page.locator('link[rel="canonical"]')).toHaveAttribute("href", canonical);
		await expect(page.locator('meta[property="og:url"]')).toHaveAttribute("content", canonical);
		await checkShareCopy(page, route);
		await expect(page.locator('link[rel="sitemap"]')).toHaveAttribute(
			"href",
			`${site}/sitemap-index.xml`,
		);
		await expect(
			page.locator("footer").getByRole("link", { name: "ShutterCoach" }),
		).toHaveAttribute("href", mentor);
		const donation = process.env.DONATE_URL?.trim() ?? "https://ko-fi.com/joltik";
		const support = page.getByRole("link", { name: "Support on Ko-fi", exact: true });
		await expect(support).toHaveCount(donation ? (route === "/open-source/" ? 2 : 1) : 0);
		if (donation) {
			await expect(
				page.locator("footer").getByRole("link", { name: "Support on Ko-fi" }),
			).toHaveAttribute("href", donation);
			if (route === "/open-source/") {
				await expect(
					page.locator("article").getByRole("link", { name: "Support on Ko-fi" }),
				).toHaveAttribute("href", donation);
			}
		}
		if (route === "/studio/") await expect(page.locator("main")).toContainText("Free at launch");
		if (route === "/looks/") {
			await expect(page.getByRole("link", { name: /^Camera \(NP3\), / })).toHaveCount(8);
			await expect(page.getByRole("link", { name: /^Lightroom \(XMP\), / })).toHaveCount(8);
			await expect(page.getByRole("link", { name: "Camera (NP3), Daylight Rich" })).toHaveAttribute(
				"href",
				"/looks/Daylight-Rich.np3",
			);
		}
		if (route === "/examples/") {
			await expect(
				page.getByText("We chose these examples after seeing the results"),
			).toBeVisible();
			await expect(page.getByRole("slider")).toHaveCount(11);
			const slider = page.getByRole("slider").first();
			await slider.scrollIntoViewIfNeeded();
			await page.waitForSelector("astro-island:not([ssr]) input[type=range]");
			await slider.press("ArrowRight");
			await expect(slider).toHaveValue("51");
			const toggle = page.getByRole("button", { name: /^Show the unedited photo/ }).first();
			await toggle.click();
			await expect(toggle).toHaveAttribute("aria-pressed", "true");
			await expect(slider).toHaveAccessibleName(/compare Unedited with Nikon/);
		}
		if (route === "/guides/") {
			await expect(
				page.getByRole("main").getByRole("link", { name: "Use a recipe in NX Studio" }),
			).toHaveAttribute("href", "/guides/nx-studio/");
		}
		if (route === "/camera-support/") {
			await expect(page.locator("article p").first()).toHaveText(
				"Recipe works with every Nikon that supports Flexible Color.",
			);
			await expect(page.getByRole("table").first().locator("tbody tr td:first-child")).toHaveText([
				"Z5II",
				"Z5IIC",
				"Z6III",
				"Z8",
				"Z9",
				"Z50II",
				"Z70",
				"Z f",
				"ZR",
			]);
		}
		await expect(page.locator("body")).not.toContainText("[IMAGE:");
		await expect(page.locator("article figure:not(:has(img))")).toHaveCount(0);
		ids.set(
			route,
			await page.locator("[id]").evaluateAll((elements) => elements.map((el) => el.id)),
		);
		links.push(
			...(await page
				.locator('a[href^="/"]')
				.evaluateAll((elements) => elements.map((el) => el.getAttribute("href") ?? ""))),
		);
		await audit(page);
		for (const width of [320, 768, 921, 1440]) {
			await page.setViewportSize({ width, height: 840 });
			expect
				.soft(
					await page.evaluate(() => document.documentElement.scrollWidth),
					`${route} at ${width}`,
				)
				.toBe(width);
		}
	}
	for (const href of new Set(links)) {
		const [route, hash] = href.split("#");
		if (/\.(txt|np3|xmp)$/.test(route)) {
			expect.soft((await request.get(route)).status(), route).toBe(200);
			continue;
		}
		expect.soft(routes).toContain(route);
		if (hash) expect.soft(ids.get(route), href).toContain(hash);
	}
});

test("Recover from wrong files and convert a sample at 320px", async ({ page }) => {
	await page.setViewportSize({ width: 320, height: 740 });
	await page.goto("/");
	await page.waitForSelector("astro-island:not([ssr])");
	const picker = page.locator("input[type=file]");
	const sidecar =
		'<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:RawFileName="scene.nef"/></rdf:RDF></x:xmpmeta>';
	const profile = sidecar.replace(
		'crs:RawFileName="scene.nef"',
		'crs:Name="Camera look" crs:CameraProfile="Camera Neutral"',
	);
	for (const [name, data, tip] of [
		["profile.xmp", profile, "profile"],
		["pack.zip", "pack", "Unzip"],
		["broken.np3", "broken", "couldn’t read"],
		["scene.xmp", sidecar, "sidecar"],
		["wrong.np3", sidecar, "extension"],
	]) {
		await picker.setInputFiles({
			name,
			mimeType: "application/octet-stream",
			buffer: Buffer.from(data),
		});
		await expect(page.getByRole("alert")).toContainText(tip);
	}
	await audit(page);
	await page.getByRole("button", { name: /Nikon.*Lightroom/ }).click();
	await page.getByRole("textbox").fill("Sunrise");
	await page.getByRole("button", { name: "Convert to XMP" }).click();
	await expect(page.getByRole("link", { name: "Download Sunrise.xmp" })).toBeVisible();
	expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(320);
	await audit(page);
});
