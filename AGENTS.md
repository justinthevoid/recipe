# Working on Recipe

Recipe converts Nikon NP3 and Lightroom XMP presets locally. The Rust converter is what ships, in the command line tool and on the website. The Go version is the reference it is tested against.

## Layout

- `crates/recipe-core` holds the converter, `crates/recipe-cli` the command line tool and `crates/recipe-wasm` the browser build.
- `web` contains the Astro and Svelte site.
- `internal` and `cmd` hold the Go version. `cmd/goldengen` writes the expected results in `testdata/golden`.
- `crates/parity` compares the two command line tools and browser builds.

See docs/architecture.md for how they connect.

## Build and test

CONTRIBUTING.md lists the commands. Run them from the repository root unless it says otherwise. CI runs on Fleet, from `.fleet/pipeline.toml`. GitHub Actions only builds releases.

## Conventions

- A change in conversion goes into Go and Rust together. Regenerate goldens with Go and never edit them by hand. See crates/recipe-core/PORTING.md.
- Keep format-specific logic in the format modules. Use the shared converter for every entry point.
- Keep JSON output on stdout and diagnostics on stderr.
- Add regression tests alongside the affected code. Use synthetic fixtures and temporary directories for generated files. Never commit someone's preset or photo.
- Format with `cargo fmt` and `gofmt`. Use the root Bun lockfile for the website.
- Update CHANGELOG.md when users would notice the change, and the docs when they no longer match.
