/// <reference types="astro/client" />
declare module "*/generated/recipe.mjs" {
	export default function load(options: {
		module_or_path: string;
	}): Promise<import("./lib/engine").Engine>;
}
