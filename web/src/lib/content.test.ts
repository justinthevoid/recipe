import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, it } from "vitest";

// Derived from the reviewed originals. Git checkouts may change line endings.
const reviewed = {
	"camera-support.md": "b6209211f2023516b0738a3d1f5553c2ce3c886c9c35164a505e4a804c42ebdd",
	"guides/camera-raw.md": "131f1d31042cee9325f2da4b0b84582b1f1948e1fa9c4576e31e89a37de1c845",
	"guides/lightroom-classic.md": "a20f981cbddfc6ec7830eb10a1ce658321e381cd8ed6aaa39dad3815da729e75",
	"guides/lightroom.md": "e23ba110e65aa340d9ef232d5731f8b548715354750e0875bc58dc07afc4c234",
	"guides/nikon-imaging-cloud.md":
		"d51f677dbe52651177f183ef184253e8c3cbe764b6679be2606fdd39a7da8022",
	"guides/nikon-memory-card.md": "03e65645e09f6e89730b7968943241455895beb5fb259946a8a57c9e4c77b31e",
	"guides/nx-studio.md": "a4facd86b75f5950c77d725b36a2ceb265ceb97c0665987ddc8084f0f73c491e",
	"guides/troubleshooting.md": "39f27d4728c7c41ee738a1d0778d54ab24b8ed207c319bc6cebfcca17cb19fb0",
	"guides/why-it-might-look-different.md":
		"9cd4e992d0d891528af917ac133106f05c450337a45a835c9dc5712c08b2c4e8",
	"sources.md": "4f981a8dc2b0fb6d356f01f1a26863703648f48e9de8bd4b445898c6ace5c968",
};
const content = "src/content";
const source = process.env.GUIDES_SOURCE_DIR;

it("publishes only the reviewed Markdown", () => {
	const files = readdirSync(content, { recursive: true, encoding: "utf8" })
		.filter((file) => file.endsWith(".md"))
		.map((file) => file.replaceAll("\\", "/"))
		.sort();
	expect(files).toEqual(Object.keys(reviewed).sort());
});

it.each(Object.entries(reviewed))("preserves the reviewed wording of %s", (file, hash) => {
	const bytes = readFileSync(join(content, file));
	// Astro rewrites links during rendering, so no source edits are needed.
	if (source) expect(bytes.equals(readFileSync(join(source, file)))).toBe(true);
	const text = bytes.toString("utf8").replaceAll("\r\n", "\n");
	expect(createHash("sha256").update(text).digest("hex")).toBe(hash);
});
