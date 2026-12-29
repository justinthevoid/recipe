# How Recipe fits together

One converter, written in Rust, runs in two places: the command line tool and the website. A Go version of the same converter is kept as a test check.

```
              crates/recipe-core
              /                \
crates/recipe-cli        crates/recipe-wasm
command line tool        website (web/)
```

## Converting a preset

Every format is read into one shared set of settings, `UniversalRecipe`, and written from it. A new format needs a reader and a writer, not a converter for each pair.

```
NP3 or XMP  →  UniversalRecipe  →  XMP or NP3
```

Two parts go beyond copying settings:

- **Lightroom to Nikon** matches the whole look by default. A model predicts how Camera Raw would change a chart of colors, then a search finds the NP3 settings and camera settings that come closest. The website runs it in background workers. See [How Lightroom looks are matched](reverse-model.md).
- **Nikon to Lightroom** writes the whole look as a color table with the v5 engine. See [the forward model](../internal/lut/v5/README.md). Presets it can't read are converted setting by setting, with tone and color adjusted for the differences between the programs.

## Where things are

| Path | What it holds |
| --- | --- |
| `crates/recipe-core` | The converter: `np3` and `xmp` read and write files, `converter` holds the options, `lut` the color tables, `reverse` the look matching, `inspect` the [preset inspection](preset-inspection.md) |
| `crates/recipe-cli` | The command line tool |
| `crates/recipe-wasm` | The browser build and its JavaScript wrapper |
| `crates/parity` | Scripts that compare the Rust and Go versions |
| `web` | The website, in Astro and Svelte. See [its README](../web/README.md) |
| `models` | The learned numbers for look matching. No presets or photos |
| `internal`, `cmd` | The Go version, and the generator for the test files |
| `testdata/golden` | Expected results, written by the Go version |

## How it's checked

The Go version writes the expected results in `testdata/golden`. The Rust version must produce the same bytes, and scripts compare both command line tools and both browser builds. [PORTING.md](../crates/recipe-core/PORTING.md) lists what is covered and how to run it.

The checks run on Fleet, Justin's own test machines, for every pull request and every push to `main`. The steps are in [`.fleet/pipeline.toml`](../.fleet/pipeline.toml), and all of them can be run by hand.

Matching bytes show that the two versions agree, not that a photo looks right. Color is measured separately, against real renders from NX Studio and Camera Raw.

## Privacy

Presets are read and converted on the user's device. The website is static files. It downloads the converter when a preset is chosen, and the color model with the first Lightroom to Nikon conversion. It never sends a preset anywhere.

## Releases

The website is published from `main` by Cloudflare. A version tag builds the command line tools on GitHub Actions, tests each one on the system it's for, and publishes them with checksums and a signed record of where they were built. See [CONTRIBUTING.md](../CONTRIBUTING.md#releases).
