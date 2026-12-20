# Contributing to Recipe

Recipe converts Nikon NP3 and Lightroom XMP presets locally. The CLI and browser share the Go converter.

## Layout

- `cmd/cli` and `cmd/wasm` expose the converter to the terminal and browser.
- `internal/formats` parses and writes presets. `internal/models` defines the shared recipe.
- `internal/converter` handles conversion options and warnings. `internal/lut` handles color tables.
- `web` contains the Astro and Svelte site. `packages/ui` provides its shared components and types.

## Build and test

Use the Go version in `go.mod` or newer. For the website, install Bun and Node.js 22 or newer.
Run these commands from the repository root.

```sh
go build ./...
go vet ./...
go test -count=1 ./...
bun install --frozen-lockfile
bun run build
```

The root build compiles WebAssembly and builds the site. For local development, run `bun run build:wasm-web` after changing Go code, then `bun run dev`.

## Conventions

- Format Go changes with `gofmt`. Use the root Bun lockfile for the website and UI package.
- Keep format-specific logic in the format packages. Use the shared converter for both entry points.
- Keep JSON output on stdout and diagnostics on stderr.
- Add regression tests alongside the affected package. Use synthetic fixtures and temporary directories for generated files.
