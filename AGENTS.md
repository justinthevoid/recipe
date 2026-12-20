# Contributing to Recipe

Recipe converts Nikon NP3 and Lightroom XMP presets locally. The Go CLI is the reference for the Rust browser converter.

## Layout

- `cmd/cli` ships the Go CLI. CI compares `cmd/wasm` with `crates/recipe-wasm`.
- `internal/formats` parses and writes presets. `internal/models` defines the shared recipe.
- `internal/converter` handles conversion options and warnings. `internal/lut` handles color tables.
- `web` contains the Astro and Svelte site.

## Build and test

Use the Go version in `go.mod` or newer. For the website, install Bun, Node.js 24 and stable Rust with the wasm32-unknown-unknown target.
Run these commands from the repository root.

```sh
go build ./...
go vet ./...
go test -count=1 ./...
bun install --frozen-lockfile
bun run build
```

The root build compiles WebAssembly and builds the site. For local development, run `bun run dev`. See web/README.md for browser tests.

## Conventions

- Format Go changes with `gofmt`. Use the root Bun lockfile for the website.
- Keep format-specific logic in the format packages. Use the shared converter for both entry points.
- Keep JSON output on stdout and diagnostics on stderr.
- Add regression tests alongside the affected package. Use synthetic fixtures and temporary directories for generated files.
