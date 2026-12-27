# Forward Look model

This package predicts encoded sRGB values for the opt-in v5 NP3 export.
It answers one question: what does NX Studio make of a color when these
Flexible Color settings are chosen? It works on single colors. The XMP
generator maps Clarity separately.

## Where the numbers come from

Most of `numbers.json` was fitted to pictures that NX Studio rendered from
a synthetic chart. The chart has 23,814 even patches and no photo. It was
rendered with no settings, with single sliders at several strengths and with
mixtures of settings. The fit began at "changes nothing", except for the
zones of Color Grading and the weights of Contrast, which need a start and
got round numbers set by hand.

These numbers were set by hand and not fitted:

- where the tables end: `lightest` (1.05) and `strongest` (0.8 in `inner`,
  0.6 in `saturation`)
- the rows of `saturation.strengths` for −100, which removes all color, and
  for 0, which changes nothing
- the ends of the `contrast` curve and of some `tone` curves, which are zero

The grid in `squares` came from a search over a range set by hand.

`base.f64` holds the 17³ fitted base, which turns Camera Raw's neutral
colors into NX Studio's. It is little-endian float64 RGB with blue fastest,
interpolated to 32³ and then clipped. It was fitted to renders of photos and
does not depend on `numbers.json`.

| Field | Meaning |
| --- | --- |
| `inner` | From the inner brightness and color strength to the display |
| `base` | Turn, strength and light that the neutral rendering adds, round the inner hues |
| `lean` | How the inner brightness leans on the two color differences |
| `squares` | The grid of the look's table across the two color differences |
| `blender` | Eight colors × hue, saturation, luminance × lowered, raised. Turn, strength and light at 96 hues, in thousandths at a setting of 100 |
| `grades` | Zone edges, width, balance, brightness curves and the wheel for each channel |
| `saturation` | Added strength at 11 settings, and the change of a color's own light |
| `contrast`, `tone` | What the sliders add to brightness |

## Results

CIEDE2000 between the prediction and NX Studio's own renders, in blocks of
16 pixels, for ten presets on ten photos that were not used in a fit. Both
start from NX Studio's neutral render, so the base and Camera Raw are not
part of this.

| | Mean | p95 | p99 | Cases with mean ≤ 1 and p95 ≤ 2 |
| --- | ---: | ---: | ---: | ---: |
| Before | 0.674 | 1.444 | 2.091 | 81 of 100 |
| Now | 0.545 | 1.258 | 1.915 | 83 of 100 |

The finished XMP files were also rendered in Camera Raw and compared with NX
Studio, base included, for eight looks on raw files from five cameras (Zf,
Z50II, Z5II, Z6III and Z8). The mean went from 1.09 to 1.06 and p95 from 2.02
to 1.97. The mean fell in 21 of 40 pictures and rose in 17, by 0.14 at most.

Known limit: with many settings at their ends together, some dark reds come
out far too saturated. NX Studio turns them gray.

## Code

`Place` finds the inner color behind a display color, which no setting
changes, so a search does it once per color. `Prepare` reads the settings.
`At` combines them. `steps.go` keeps partial results for the reverse
search, whose trials mostly change one slider.

`testdata/looks.json` holds colors worked out by a separate program in
another language from the same numbers. The Go and Rust tests both read it.

## Portability

Rust compiles `numbers.json` into its binary and follows the same order of
arithmetic, with Go's exponential, sine, cosine and arctangent. Evaluate in
float64. Round the RGB values and their product with 65535 to float32
before adding 0.5 and truncating. A fused operation or a different
transcendental function can move a value by one code. The table ID covers
the uncompressed typed stream, so one code changes the ID and Look UUID.

Camera Raw can hang on a partial Base85 word. All three RGBTable writers
(v5, enhanced preset and profile) append zero to three NUL bytes after
the zlib checksum to complete the last four-byte word. This leaves the
table ID and the compressed data unchanged.

The table attribute must contain literal Base85, including apostrophes
inside its double quotes. Check the bytes before XML parsing, since a
parser would expand character references and hide a transport difference.
Other attributes, including the preset name, keep normal XML escaping.

## Export from an editable recipe

These opt-in calls write a Flexible Color NP3 in memory, then convert
those exact bytes to a v5 Look. Both WASM calls return a
`Promise<Uint8Array>` containing the finished XMP.

| Input | Rust | Browser | Go |
| --- | --- | --- | --- |
| UniversalRecipe | `recipe_core::generate_v5(&r)` | `generateV5(JSON.stringify(recipe))` | `converter.GenerateV5(r)` |
| Canonical XMP bytes | `recipe_core::generate_v5_from_canonical_xmp(data)` | `generateV5FromCanonicalXMP(bytes)` | `converter.GenerateV5FromCanonicalXMP(data)` |
| NP3 bytes | `convert_with_options` with `engine: "v5"` | `convert(bytes, "np3", "xmp", false, false, "v5")` | `converter.ConvertWithOptions` with `EngineV5` |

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
