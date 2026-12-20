import type { MarkdownInstance } from "astro";

const documents = import.meta.glob<MarkdownInstance<Record<string, never>>>("../content/**/*.md", {
	eager: true,
});

export const articles = Object.entries(documents).map(([path, document]) => {
	const slug = path.slice("../content/".length, -3);
	const title = document.getHeadings().find((heading) => heading.depth === 1)?.text;
	if (!title) throw Error(`Missing title in ${path}`);
	return { slug, title, document };
});

const categories = [
	["Nikon", ["nikon-memory-card", "nikon-imaging-cloud", "nx-studio"]],
	["Adobe", ["lightroom", "lightroom-classic", "camera-raw"]],
	["Get help", ["troubleshooting", "why-it-might-look-different"]],
] as const;

export const guideGroups = categories.map(([category, slugs]) => ({
	category,
	guides: slugs.map((slug) => {
		const article = articles.find((item) => item.slug === "guides/" + slug);
		if (!article) throw Error("Missing guide: " + slug);
		return { href: "/" + article.slug + "/", title: article.title };
	}),
}));

// Resolve links from the Markdown source location, independent of route depth.
export async function articleHtml(article: (typeof articles)[number]) {
	const html = await article.document.compiledContent();
	return html
		.replace(/href="([.\w/-]+)\.md(#[^"]*)?"/g, (_, path, hash) => {
			const url = new URL(`${path}/`, `https://recipe.shuttercoach.app/${article.slug}.md`);
			return `href="${url.pathname}${hash ?? ""}"`;
		})
		.replace(
			/<p>\[IMAGE: (.*?)\]<\/p>/g,
			import.meta.env.DEV ? "<figure><figcaption>$1</figcaption></figure>" : "",
		)
		.replaceAll("<table>", '<table tabindex="0">');
}
