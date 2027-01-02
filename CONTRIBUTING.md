# Contributing to Recipe

Thanks for helping. Bug reports with a preset that converts badly are as useful as code.

## Reporting a problem

[Open an issue](https://github.com/justinthevoid/recipe/issues/new/choose) and pick the form that fits. Only attach presets and photos you're allowed to share, because issues are public. For a security problem, see [SECURITY.md](SECURITY.md).

## Setup

You need:

- stable Rust, with the `wasm32-unknown-unknown` target for the website
- Go, for the comparison tests. CI uses 1.27.4 for them, because other versions can compress XMP tables differently
- Bun and Node.js 24, for the website and the comparison scripts

```sh
git clone https://github.com/justinthevoid/recipe.git
cd recipe
rustup target add wasm32-unknown-unknown
bun install --frozen-lockfile
```

[How Recipe fits together](docs/architecture.md) shows where things are.

## Changing the converter

The Rust version in `crates` is what people use. The Go version in `internal` checks it, so a change in behavior goes into both:

1. Change Go, and add a small made-up preset if no existing one covers the change.
2. Run `go run ./cmd/goldengen` and look over what changed in `testdata/golden`. Never edit those files by hand.
3. Change Rust until its tests pass.

[PORTING.md](crates/recipe-core/PORTING.md) has the details. Don't commit other people's presets or photos.

## Tests

Run what your change touches. CI runs everything.

```sh
# Rust
cd crates
cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked
cd ..

# Go
go vet ./...
go test ./...

# Rust against Go, several minutes each
node crates/parity/cli.mjs
node crates/parity/wasm.mjs

# Website
bun run build
cd web
bun run check
bun run test
bunx playwright install chromium
bun run e2e
```

## Pull requests

Branch from `main` and open the pull request against it. Say what changes for someone using Recipe, and add a line under "Unreleased" in [CHANGELOG.md](CHANGELOG.md) if they'd notice it. The checks named `fleet/…` run on Justin's own machines. If one fails and you can't see why, ask in the pull request.

Your contribution is licensed under the [MIT License](LICENSE).

## Releases

For maintainers:

1. Set the version in `crates/recipe-cli/src/main.rs` and `cmd/cli/root.go`. Preview the matching changelog entry with `node .github/scripts/release-notes.mjs`.
2. Replace the entry’s `Unreleased` date with the publication date in `YYYY-MM-DD` format. Check the exact tag locally, for example with `node .github/scripts/release-notes.mjs v3.0.0-beta.2`. Open a pull request and check the notes and all six platform builds.
3. After merging, wait for all Fleet checks on the merged `main` commit to pass. Tag that commit and push only the release tag.

GitHub Actions checks that the tag, both versions and the changelog agree. It then builds and tests the six downloads and publishes them with the changelog section as the release notes. A tag with a hyphen becomes a pre-release, so "Latest" stays on the last stable version.
