# Recipe website

The public site at [recipe.shuttercoach.app](https://recipe.shuttercoach.app) uses Astro 7, Svelte 5 and Tailwind 4. Cloudflare Workers serves static files from `web/dist`. The browser fetches the Rust converter only after a preset or sample is selected, and the 5.6 MB color model with the first Lightroom to NP3 conversion. No preset data goes to a server.

## Build

Use Bun, Node 24, Rust and the WebAssembly target. The website workflow and Cloudflare Pages both use Rust 1.100.1. Start at the repository root.

```sh
rustup target add wasm32-unknown-unknown
bun install --frozen-lockfile
bun run dev
# Or build the static site
bun run build
```

Both commands compile `crates/recipe-wasm` with the locked Cargo workspace and its matching bindgen helper. Vite fingerprints the generated module and binary. Restart the dev server after changing Rust. For a bindings-only build run `bun run build:wasm-web`. The legacy Go WASM entry point remains available for CI parity tests. Neither the Go binary nor its runtime is used by the site.

## Verify

After building, use the Go CLI toolchain (CI uses Go 1.27.4) and Playwright Chromium.

```sh
cd web
bun run check
bun run test
bunx playwright install chromium
bun run e2e
```

Playwright serves the production build on loopback, compares both synthetic downloads with the Go CLI, runs axe and checks internal links and responsive layouts. To refresh the two homepage captures in `docs/screenshots`, set `SCREENSHOTS=1` for the e2e run.

## Support link

The footer and Open source page link to [Support on Ko-fi](https://ko-fi.com/joltik). Set `DONATE_URL` in the build environment to override the destination or set it to an empty string to hide both links.

## Content and assets

Camera support, sources and the eight guides live in `src/content`. Use a single level-one heading and relative Markdown links. The template resolves those links. Standalone `[IMAGE: description]` markers appear as illustration placeholders in development only. Production builds omit them. The index and navigation share the categories in `src/lib/articles.ts`.

When importing reviewed Markdown, set `GUIDES_SOURCE_DIR` to the source directory containing `camera-support.md`, `sources.md` and `guides/`, then run `bun run test` in `web`. The test compares the imported files byte for byte before Astro resolves links. CI checks the same content against the reviewed file hashes with Git line endings normalized to LF.

The comparison uses a sample filter and three CC0 images. Credits and source links are on [Open source](src/pages/open-source.astro). The Latin variable fonts Bricolage Grotesque and Hanken Grotesk ship with their SIL Open Font Licenses in `static/fonts`. The Go license for code adapted in Rust is included in `static/GO-LICENSE.txt`.

## Link previews

The five 1200 × 630 PNGs in `static/og/` are committed assets. Individual guides share the Guides image. To regenerate the set after changing the copy in `src/lib/social.ts` or the layout in `scripts/social-images.mjs`, run `bun run og` from `web` with Node 24, Playwright Chromium and ExifTool available. The generator uses local photos and fonts, then strips metadata. The production build needs neither Chromium nor ExifTool.

## Deployment

The website workflow builds and tests pull requests. Only a push to main can run its deployment step.

## Cloudflare Pages

The Git-connected Pages project uses the same build with output directory `web/dist`. In a Pages Linux build, `scripts/pages-rust.mjs` provisions Rust 1.100.1 and the wasm32 target in the disposable builder using a checksum-pinned rustup installer. This step runs only under `CF_PAGES=1`. Astro publishes files from `static/`, keeping the golden fixture and legacy Go build output in `public/` out of the site. The preferred dashboard command is `bun install --frozen-lockfile && bun run build` from the repository root.
