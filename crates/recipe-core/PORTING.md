# Recipe core port

Go ships. **Every Go converter fix lands with a golden update.** Add a tracked synthetic regression fixture when existing inputs do not exercise the fix. Regenerate with Go, review the resulting diff, and bring Rust into agreement. Never edit expected values by hand.

| Go reference | Rust | Passing cases |
| --- | --- | --- |
| `internal/models/recipe.go` | `src/models.rs` | 65/65 model comparisons below |
| `internal/formats/np3/{parse,offsets}.go` | `src/np3/{parse,offsets}.rs` | 53/53 models |
| `internal/formats/np3/generate.go` | `src/np3/generate.rs` | 53/53 round-trips |
| `internal/formats/xmp/parse.go` | `src/xmp/parse.rs` | 12/12 models |
| `internal/formats/xmp/generate.go` | `src/xmp/generate.rs` | 12/12 round-trips |
| `internal/converter.Convert` | `src/lib.rs` | 53/53 NP3 → XMP and 12/12 XMP → NP3 |

Run from the repository root with Go and stable Rust. Stage new synthetic inputs before generation. Use LF checkouts for text fixtures so their SHA-256 matches CI.

```sh
go run ./cmd/goldengen
git diff --exit-code -- testdata/golden
cargo test --locked --manifest-path crates/Cargo.toml -- --nocapture
```

The generator reads tracked presets under `cmd/**/testdata` and `internal/**/testdata`, plus the web demo. The manifest records 65 paths (45 distinct NP3 and 5 distinct XMP inputs) and hashes every input and output. Root testdata is ignored, so stage new outputs explicitly with `git add -f testdata/golden`. Keep private presets and photos out of the corpus.

Models use sorted JSON keys and 17 significant digits for floats. Tests compare JSON values exactly and serialized files byte for byte. A round-trip means Go's parse and generate result, which may differ from the input. The NP3 writer reuses raw bytes when available. Go accepts these fixtures with checksum warnings.

This covers the default converter only. Optional flattening, densification, LUT/profile generation, warning and error parity, CLI and WASM remain outside this port. Fixture parity does not establish camera compatibility or visual parity.
