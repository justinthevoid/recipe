import { defineConfig } from "astro/config";
import svelte from "@astrojs/svelte";
import tailwindcss from "@tailwindcss/vite";
import sitemap from "@astrojs/sitemap";

export default defineConfig({
	site: "https://recipe.shuttercoach.app",
	output: "static",
	devToolbar: { enabled: false },
	integrations: [svelte(), sitemap()],
	vite: {
		ssr: { noExternal: ["@lucide/svelte"] },
		plugins: [tailwindcss()],
		resolve: {
			alias: {
				$lib: new URL("./src/lib", import.meta.url).pathname,
			},
		},
	},
});
