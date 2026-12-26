# Recipe

[![Go](https://img.shields.io/badge/Go-1.25+-00ADD8?logo=go&logoColor=white)](https://go.dev)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Cloudflare Pages](https://img.shields.io/badge/Deployed-Cloudflare%20Pages-F38020?logo=cloudflare&logoColor=white)](https://recipe.shuttercoach.app)
[![WebAssembly](https://img.shields.io/badge/WebAssembly-654FF0?logo=webassembly&logoColor=white)](https://webassembly.org)
[![Svelte](https://img.shields.io/badge/Svelte-5-FF3E00?logo=svelte&logoColor=white)](https://svelte.dev)

Convert photo presets between Nikon NP3 and Adobe Lightroom XMP formats.

All processing happens locally on your device. Files are never uploaded to any server.

**Web app:** [recipe.shuttercoach.app](https://recipe.shuttercoach.app) -- no install needed, runs entirely in your browser via WebAssembly.

## Features

- **Privacy-first** -- all conversions run client-side (WebAssembly in browser, or local CLI)
- **Fast** -- NP3 to XMP takes under a millisecond. Lightroom to NP3 color matching takes a few seconds per preset.
- **Measured** -- Lightroom to NP3 is a close match, not the same picture. On 20 presets and 4 photos kept out of training, NX Studio's colors differed from Camera Raw's by 2.5 on average (CIEDE2000, where a difference below 1 is hard to see). [How it was measured](docs/reverse-model.md#v5-training-and-accuracy)
- **Web + CLI** -- browser-based converter and command-line tool for scripting/batch workflows

## Quick Start

### Web

Visit [recipe.shuttercoach.app](https://recipe.shuttercoach.app), drag and drop your preset files, and download the converted output.

### CLI

Download a pre-built binary from [GitHub Releases](https://github.com/justinthevoid/recipe/releases), or build from source. Version 3 is in beta, so GitHub still marks an older version as "Latest".

```bash
make cli
./recipe convert portrait.xmp --to np3
./recipe convert preset.np3 --to xmp
./recipe batch *.xmp --to np3
```

### Lightroom to Nikon recipe cards

Converting a Lightroom preset to NP3 fits every Picture Control setting to the
whole look. It also prints a recipe card with white balance, exposure
compensation and Active D-Lighting. Set those on the camera too, because an NP3
can't store them. The match is close, not exact. It was tuned and tested with
Nikon Zf photos.

Presets the [model](docs/reverse-model.md) can't handle, such as those with a
setting it can't read, are converted setting by setting and the CLI says so.
`--engine classic` always converts that way. It has no card and is much
faster for large batches.

```sh
./recipe convert input.xmp --to np3 -o look.np3 --json
./recipe batch *.xmp --to np3 --engine classic
```

### Experimental forward color engine

```bash
./recipe convert preset.np3 --to xmp --engine v5
```

Use v5 with a Flexible Color NCP0310 preset. It combines the tone curve,
Color Blender, saturation and grading in a fixed-strength 32³ sRGB Look.
The corresponding Lightroom sliders are reset. Converting this XMP back
to NP3 will lose the Look. Keep the original NP3 for editing.

The preset selects Camera Flexible Color, As Shot white balance, lens
profile correction, lateral chromatic aberration correction and noise
reduction (30 luminance, 25 color). It maps Clarity, sharpening and
texture separately. With our eight free looks on raw files from five Nikon
cameras, Camera Raw's colors differed from NX Studio's by 1.06 on average
(CIEDE2000, 95th percentile 1.97). Use this option alone. Without it, NP3 to XMP converts setting
by setting, as the website does. Both CLIs support `--engine v5`.

#### Export from an editable recipe

These opt-in calls write a Flexible Color NP3 in memory, then convert
those exact bytes to a v5 Look. Both WASM calls return a
`Promise<Uint8Array>` containing the finished XMP.

| Input | Go | Rust | WASM |
| --- | --- | --- | --- |
| UniversalRecipe | `converter.GenerateV5(r)` | `recipe_core::generate_v5(&r)` | `generateV5(JSON.stringify(recipe))` |
| Canonical XMP bytes | `converter.GenerateV5FromCanonicalXMP(data)` | `recipe_core::generate_v5_from_canonical_xmp(data)` | `generateV5FromCanonicalXMP(bytes)` |
| NP3 bytes | `converter.ConvertWithOptions` with `EngineV5` | `convert_with_options` with `engine: "v5"` | `convert(bytes, "np3", "xmp", false, false, "v5")` |

Canonical XMP must include all four `SplitToning` shadow and highlight
hue and saturation attributes, even when zero. Conflicting legacy aliases
are rejected. For recipe JSON with three grading wheels, set
`xmpCanonicalColorGrading: true` and supply `colorGrading` to preserve
luminance and hue when chroma is zero. Use recipe JSON to supply
`midRangeSharpening` directly. Canonical XMP has no equivalent field and
its `Texture` value does not set Nikon Mid-Range Sharpening.

Keep the editable source. The calls return bytes or an error and do
not report individual field losses. The NP3 step has these limits.

- **Omitted** — Exposure, absolute Temperature and Tint, Texture, grain,
  vignette, sharpening radius/detail/masking, the Adobe profile name,
  parametric curve controls and splits, individual RGB curves and curve
  saturation refinement. Output white balance is As Shot. Output Texture
  comes from Mid-Range Sharpening. Extra metadata and the NP3 description
  do not appear in the Look.
- **Approximated** — Vibrance changes saturation, Dehaze changes contrast
  and blacks, incremental temperature/tint change grading, and camera
  calibration primaries change the Color Blender. Independent split toning
  shares the shadow and highlight wheels.
- **Quantized** — The writer limits the name to 19 UTF-8 bytes and stores
  sharpening, Clarity and Mid-Range Sharpening in quarter steps. A custom
  master curve has at most 20 graph points and replaces Contrast,
  Highlights, Shadows, Whites, Blacks and the Dehaze approximation.
  The model projects its 257 stored samples to at most eight points.
  A full linear diagonal keeps the tone sliders.

### Tone curve options (NP3 ↔ XMP)

**XMP → NP3** writes the Lightroom master point curve and a matching 257-sample bank. A linear (default) curve is not written, so the tone sliders carry over unchanged. Curves with more than 20 points are simplified with a warning. In Nikon curve mode the master curve replaces Contrast, Highlights, Shadows, Whites and Blacks. Recipe warns when it drops those adjustments or the Dehaze approximation. Saturation remains independent. Parametric sliders and separate red, green and blue curves also produce warnings and are omitted.

**NP3 → XMP** offers two optional ways to handle the differences between Nikon and Lightroom rendering.

```bash
# Flatten an NP3 tone curve into approximate basic parameters
# (Contrast / Highlights / Shadows / Whites / Blacks) in the output XMP.
./recipe convert preset.np3 --to xmp --flatten-curves

# Pre-bake a monotonic-cubic spline into the XMP tone curve so Lightroom's
# linear-segment renderer approximates NX Studio's smooth-spline shape.
./recipe convert preset.np3 --to xmp --densify-curves
```

Both flags are off by default, apply only to NP3→XMP, and are mutually exclusive (flatten wins when both are set). The website uses the default options.

NP3→XMP uses Camera Flexible Color and adjusts tone and color automatically. For the previous direct parameter mapping, use `--xmp-raw-stat-transfer` with `convert` or `batch`. With `convert`, add `--preserve-native-curve-points` to keep all 2–16 authored points from a tagged NCP0310 curve. The separate gamma samples and range controls have no XMP mapping.

Preset conversion does not guarantee matching rendered photos.

## Building from Source

The CLI requires Go 1.25.1+. The website uses Bun, Node.js 24 and stable Rust. See [web/README.md](web/README.md) for browser tests.

```bash
# CLI
make cli

# Build the website, including Rust WASM
rustup target add wasm32-unknown-unknown
bun install --frozen-lockfile
bun run build

# Web dev server (hot reload)
bun run dev
```

## How It Works

Recipe uses a hub-and-spoke conversion pattern with a `UniversalRecipe` intermediate representation:

```
NP3 --Parse--> UniversalRecipe --Generate--> XMP
XMP --Parse--> UniversalRecipe --Generate--> NP3
```

The CLI uses Go in `internal/converter`. The browser runs `crates/recipe-core` through Rust WebAssembly bindings. CI compares both implementations against shared golden files.

## Supported Formats

| Format | Extension | Used In            | Direction   |
| ------ | --------- | ------------------ | ----------- |
| NP3    | .np3      | Nikon Z cameras    | NP3 <-> XMP |
| XMP    | .xmp      | Adobe Lightroom CC | XMP <-> NP3 |

### Known Limitations

NP3 is a compact binary format with fewer parameters than XMP. Some XMP features cannot be represented in NP3:

- Vibrance, Temperature/Tint, Grain, Vignette, Parametric Tone Curves

See [docs/known-conversion-limitations.md](docs/known-conversion-limitations.md) for the full list.

## Archived VS Code extension

The final extension source is available at [vscode-extension-final](https://github.com/justinthevoid/recipe/tree/vscode-extension-final/extension).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for development setup and guidelines.

## Legal

The NP3 format was analyzed through clean-room methods for interoperability purposes, protected under DMCA Section 1201(f).

## Support

If you find Recipe useful, consider supporting development:

[![GitHub Sponsors](https://img.shields.io/badge/Sponsor-GitHub-ea4aaa?logo=github)](https://github.com/sponsors/justinthevoid)
[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-FFDD00?logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/justinthevoid)

## License

[MIT](LICENSE)
