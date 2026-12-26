# Recipe core port

Go ships. **Every Go converter fix lands with a golden update.** Add a tracked synthetic regression fixture when existing inputs do not exercise the fix. Regenerate with Go, review the diff, and bring Rust into agreement. Never edit expected values by hand.

## Go and Rust coverage

| Go reference under `internal/` | Rust under `src/` | Passing cases |
| --- | --- | --- |
| `models/recipe.go`, `formats/np3/{parse,offsets,generate}.go` | `models.rs`, `np3/` | 39/39 NP3 models, 39/39 round-trips, 13/13 parse errors, 8/8 new NP3 descriptions |
| `formats/np3/native_*.go` | `np3/native_tagged.rs` | 29/29 gamma tables, 29/29 edited files |
| `formats/xmp/{parse,generate,canonical_grading}.go` | `xmp/{parse,generate}.rs` | 13/13 XMP models and round-trips, 13/13 canonical imports, 39/39 canonical exports |
| `converter/converter.go` | `converter/mod.rs` | 39/39 NP3 → XMP, 13/13 XMP → NP3, 39/39 raw transfers, 39/39 native point requests |
| `converter/{converter,color_stage}.go` | `converter/calibration.rs` | 39/39 for each of 11 visual modes, including Flexible Color |
| `converter/{converter,densify}.go` | `converter/curves.rs` | 52/52 flatten, 39/39 densify |
| `formats/xmp/{generate,preset_identity}.go` | `xmp/{generate,preset_identity}.rs` | 78/78 optics combinations, 39/39 camera profile overrides, 39/39 identities |
| `lut/{generator,adobe_rgb_table}.go`, `formats/xmp/enhanced_lut.go` | `lut/`, `xmp/enhanced_lut.rs` | 52/52 each for preview, full cube, enhanced preset and profile |
| `utils/` | `utils.rs` | 11/11 filename cases |

The 65 input paths yield 169 default checks, 1,072 option and generation checks, and 11 filename checks. Eight additional cases generate new NP3s from JSON to exercise UTF-8 truncation, even-byte padding and the NUL terminator without a preserved buffer. Expected errors must match exactly. These include 13 rejected NP3s, 10 unsupported native point requests and 12 rejected canonical imports. The synthetic packet in `cmd/goldengen/testdata` covers a successful canonical import.

The public Go revision exposes a camera profile override and a base profile for LUTs. It has no separate `target-camera` option. Synthetic file parity does not establish camera compatibility or visual parity.

## Reproduce

Run from the repository root with Go 1.27.4 on amd64 and stable Rust. Install `cargo-audit` with `cargo install cargo-audit --locked --version 0.22.2`. Use Node 22 or newer and install the stable Rust `wasm32-unknown-unknown` target for the API tests. Use LF checkouts and stage new inputs before generation.

```sh
go run ./cmd/goldengen
git diff --exit-code -- testdata/golden
node crates/parity/check-goldens.mjs
(cd crates && cargo audit --deny warnings)
cargo fmt --manifest-path crates/Cargo.toml --check
cargo clippy --manifest-path crates/Cargo.toml --locked --all-targets -- -D warnings
cargo test --locked --manifest-path crates/Cargo.toml -- --nocapture
node crates/parity/wasm.mjs
node crates/parity/cli.mjs
```

The generator reads tracked synthetic presets under `cmd/**/testdata` and `internal/**/testdata`, plus the web demo. Keep private presets and photos out. Root testdata is ignored, so stage new outputs with `git add -f testdata/golden`. Remove obsolete generated files when retiring fixtures. CI checks the tracked output paths against the manifest, including content-addressed variants.

The manifest hashes every input and output. Models use sorted keys and 17 significant digits for floats. Tests compare JSON values exactly and serialized files byte for byte against Go output. Identical variants share files. Six representative inputs retain full LUT and profile files. The other large outputs are checked by SHA-256 over all bytes.

`testdata/golden/sweep.json` covers ordinary slider values. It lists every numeric XMP setting with its normal range, and hashes of Go's output for each value alone, for pairs of incremental temperature and tint, for 2,000 random combinations and for 20 v5 conversions. Go checks that attributes and elements give the same bytes. The Rust tests and the WASM check build the same presets and compare. After changing a converter, also run the wide version by hand. It covers every whole-number white balance pair, 50,000 combinations and 1,000 v5 conversions, and takes a few minutes.

```sh
go run ./cmd/goldengen -wide-sweep wide.json
RECIPE_SWEEP="$PWD/wide.json" cargo test --release --locked --manifest-path crates/Cargo.toml -p recipe-core --test sweep
node crates/parity/wasm.mjs --sweep wide.json
```

CI pins Go because changes to its DEFLATE encoder can change compressed XML. The bounded encoder in `lut/deflate` follows Go for Recipe's 32³ tables. `lut/go_math.rs` follows Go's amd64 evaluation order at hue boundaries, and has Go's sine, cosine and arctangent. Platform versions differ in the last bit, which changed white balance bytes. See `GO-LICENSE` and the source notices for the Go-derived code.

### Opt-in v5 parity

Go and Rust use the same numbers in `internal/lut/v5`. The Rust build
compiles the JSON into typed arrays. The 17³ base is resampled on first use.
The existing CI generator also writes `testdata/golden/v5.json` with hashes
of all 30 synthetic inputs and both complete XMP outputs per input.
The CLI and WASM suites compare actual Go and Rust output bytes. The
XMPs beside the NP3s are snapshots of Go's output and are excluded from
ordinary preset imports. Both languages also check the color model against
`internal/lut/v5/testdata/looks.json`, which a separate program wrote.

To run just this synthetic suite from the root, use the following commands.

```sh
go run ./cmd/goldengen -v5-only
git diff --exit-code -- testdata/golden/v5.json
node crates/parity/check-goldens.mjs
cargo test --locked --release --manifest-path crates/Cargo.toml -p recipe-core --test golden forward_v5
node crates/parity/cli.mjs --v5-only
node crates/parity/wasm.mjs --v5-only
```

## Entry points

- `cmd/wasm` maps to `recipe-wasm` plus `recipe.mjs`. The Node test builds and loads both WASM modules, snapshots their globals, and checks readiness, sync vs Promise behavior, JS types, bytes, JSON strings, rejection strings and conversion warnings. It passed 738/738 calls including all 65 inputs, both preview sizes (9³ and 32³), every missing argument count, non-boolean curve options and new NP3 descriptions. Go uses a portable exponential on WASM, so the Rust WASM target matches that version separately.
- `cmd/cli` and `internal/inspect` map to `recipe-cli`. Build with `cargo build --release --locked --manifest-path crates/Cargo.toml -p recipe-cli`. The binary is named `recipe`. The two CLIs passed 500/500 comparisons covering convert, round-trip, batch, inspect, binary dumps, diff, flags, help and errors. Each binary must return the expected exit code and produce the exact list of nonempty files. Batch runs use separate output directories so a previous run cannot supply missing files.
- Go still owns the golden generator, shipping CLI, website loader and release pipeline.

### CLI comparison rules

- The suite compares stdout and output files byte for byte after masking inspect JSON `parsed_at` (UTC seconds), convert and batch JSON `duration_ms`, and the final elapsed time in human-readable summaries. The clock varies between invocations. Binary dumps and converted files are compared unchanged.
- Single-worker batch JSON keeps the order of results stable. Parallel batch runs compare the summary and all produced files. JSON error strings and warnings are part of the stdout comparison.
- On stderr only `convert` lines beginning with `NP3 conversion warning`, `Source-curve reference only` or `XMP visual calibration skipped` are compared, in order. Other stderr, including error text, is excluded because Cobra and clap render different usage and errors, checksum and debug logs include timestamps, and batch progress and diagnostics depend on worker scheduling.
- Completion scripts are specific to Cobra and clap. For each of the four shells the suite checks success and the command name in each script.

## Browser integration

From `crates/`, build the web bindings in a fresh output directory. The commands below assume Cargo's default target directory.

```sh
cargo build --locked --profile wasm --target wasm32-unknown-unknown -p recipe-wasm
cargo run --locked -p recipe-wasm --example bind -- target/wasm32-unknown-unknown/wasm/recipe_wasm.wasm target/web-bindings
cp recipe-wasm/recipe.mjs target/web-bindings/
```

Serve `recipe.mjs`, `recipe_wasm.js` and `recipe_wasm_bg.wasm` together as versioned assets with the WASM MIME type. Replace the Go runtime bootstrap with an ES module import of the default loader from `recipe.mjs` and await it once. It registers the globals, dispatches `wasmReady` and returns the API. Register any event listener before loading. Keep the existing status and failure handling. Avoid initializing both runtimes in the same page because they write the same globals.

Only `getVersion()` is synchronous. `detectFormat` returns a `Promise<string>`. Await it before using the format. Keep the existing argument order for `convert`, JSON strings for `extractParameters`, `extractFullRecipe` and `generate`, and the Float32Array view over the bytes from `generateLUT`. Test import, editing, preview and export in a browser.

The WASM test reports gzip level 9 sizes for the binaries and complete runtime assets. It times default cross-format calls over the 52 accepted paths after three warm-up passes, alternating engine order and reporting the median of nine passes. Module loading and file I/O are excluded. Node timing is a local measurement, not a browser performance guarantee.
