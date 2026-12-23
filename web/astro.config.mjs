import sitemap from "@astrojs/sitemap";
import svelte from "@astrojs/svelte";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "astro/config";

export default defineConfig({
	site: "https://recipe.shuttercoach.app",
	output: "static",
	// public/ also holds a golden test fixture and legacy Go build output.
	publicDir: "./static",
	integrations: [svelte(), sitemap()],
	vite: { plugins: [tailwindcss()], worker: { format: "es" } },
});
