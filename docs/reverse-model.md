# Reverse recipe card model

Reverse v5 is the default Lightroom to NP3 conversion in both CLIs and on the
website. Its model is built into the CLIs. The website downloads it (5.6 MB)
with the first Lightroom conversion. All conversions run locally.

Presets v5 rejects are converted setting by setting, with a note. `--engine v5`
returns the error instead, and `--engine classic` skips the model. Pass `--model`
to use another parameter file. V3 always needs one.

```sh
recipe convert input.xmp --to np3 -o look.np3 --json
recipe convert input.xmp --to np3 --engine v3 --model models/reverse-v3.bin -o look.np3 --json
```

The JSON result adds `card` with `name` (also in the NP3), `white_balance`,
optional `kelvin`, signed integer `ev_thirds` and `active_d_lighting`.
Without `--json` the CLI displays fractions of a stop.
Add the compensation to the exposure you would normally use. "As shot"
leaves that setting alone. A camera exposure change can affect clipping
and noise. Camera acceptance and the G–M scale still need physical checks.
`enableTint` in `internal/reverse/card.go` keeps fine tuning off.

Go callers load a `reverse.Predictor` once with `reverse.Load(reader)` and use
`converter.ConvertWithCard(data, "xmp", "np3", options, predictor)`. Rust callers use
`recipe_core::reverse::Model::load(&bytes)?.convert(&xmp)?`. The Go and
Rust WASM adapters accept two Uint8Arrays and return a structured result.

```js
const {bytes, card, warnings} = await convert(xmp, "xmp", "np3", false, false, "v5", model);
```

Use `"v3"` with v3 parameters. Conversion without a card still returns a
Uint8Array, and the library default is still the setting-by-setting converter.
Forward v5 (NP3 to XMP) takes no model.
Deploy the Rust wrapper, generated bindings, WASM and sibling
`reverse-worker.mjs` together. The Rust wrapper uses up to eight module
workers for full charts, without shared memory or cross-origin isolation.
The hosting policy must allow same-origin workers. Each receives a compiled
module and numeric batches. The wrapper closes all workers at the end of
each call. Without a Worker API it uses the slower serial path. Use a
background thread for the Go build and serial hosts.

## Reverse v5

V5 estimates the RGB response of Camera Raw on a fixed chart from the
global XMP controls. Three staged networks, one hybrid and one legacy
network contribute equal weights. With a fixed temperature, only the first
four contribute. The legacy network has no as-shot gain input. The model
cannot reproduce image-dependent masks or arbitrary embedded Look tables.

The networks learned one monochrome flag from the presence of nonzero
`GrayMixer*` adjustments. Reverse v5 maps an explicit `ConvertToGrayscale`
switch to that flag, so a neutral mixer can still select monochrome and
a disabled switch keeps the look in color. When the switch is absent,
a profile named monochrome or a nonzero mixer selects monochrome. The
mixer strengths replace the HSL luminance inputs.

The flag alone leaves color in the predicted chart. For a monochrome
preset, one with Saturation -100, or one with all eight HSL saturations at
-100, the fit keeps only the predicted lightness and holds NP3 Saturation
at -100. The camera applies Saturation after color grading, so a tint is
lost. Against Camera Raw, the lightness of one test preset in NX Studio
was off by 2.7 L* on average over six photos, in blocks of 16 pixels.

The grading inputs are the shadow, midtone and highlight wheels. The Global
wheel is added to all three, as a chroma vector and a luminance. Global hue
alone has no effect at zero saturation.

After averaging, subtract the neutral Clarity response for the preset
and clip each channel to [0,1]. Fit the NP3 on this chart with the
[inverse search](#inverse-fit) shared with v3. The starting controls come
from the ordinary slider transfer. A fixed WB recommendation is eligible
only when the XMP sets an absolute temperature. The camera tint gate
remains off.

### V5 binary layout

The decoder accepts at most 64 MiB. All numbers are little-endian.
Arrays are contiguous and row-major. All floats must be finite. The
schema fixes layer sizes and solver settings. Both readers reject a
mismatched engine, unsupported schema, invalid shape or checksum, or
trailing data. The full chart has 3,600 rows and the file is 5,570,392 bytes.

| Order | Representation | Meaning |
| --- | --- | --- |
| 1 | 8 bytes, hex `52 43 50 56 35 00 00 01` | Reverse v5, schema 1 |
| 2 | 6 uint32 | Row count M (1–8192), WB policy 1, 18 slider rounds, 15 knot rounds, 8 refinement rounds, 360 menu samples |
| 3 | 82,182 binary32 values | Five networks in ensemble order |
| 4 | binary64 [M,3] | Neutral Nikon RGB |
| 5 | binary32 [M,22] | Neutral Adobe context, aligned with the Nikon chart |
| 6 | binary64 [41,M,3] | Clarity response for quarter-steps −20 to +20 |
| 7 | binary64 [M,15,3] | Camera log ratios in the same order as v3 |
| 8 | 32 bytes | SHA-256 of the preceding bytes, then EOF |

Each staged network starts with 16 hue adjustments (angle offsets, then
log-width offsets). The hybrid and legacy networks each start with a
parametric transform. Its arrays in order are WB [3,3], primaries [6,3,3],
tone [18,19], chroma [12,4], parametric [4,3], scalars [32], hue [2,8],
grading basis [3,3], grading scale [3,4], reserved shadow [3] and
vignette [2,5]. The reserved vector has no effect on the final output.

Each network then stores the following dense stacks in order. Each tuple
is (inputs, hidden width, second hidden width, outputs). Each stack stores
W1, b1, W2, b2, W3. Matrix rows are output units. The first two layers
use SiLU. The final layer is linear and has no bias.

| Network | Stacks |
| --- | --- |
| Staged, repeated three times | WB (13,20,20,3), calibration (27,32,32,3), tone (37,48,48,5), detail (34,32,32,3), point curves (31,40,40,4), HSL (24,32,32,3), grading (23,32,32,3), finish (46,48,48,3) |
| Hybrid | Adaptation (13,20,20,3), luma (56,40,40,5), color (53,36,36,3), finish (43,40,40,3) |
| Legacy | Luma (31,32,24,4), color (36,32,24,3), finish (25,32,24,3) |

The context columns are encoded RGB, five signed detail bands, RMS
contrast, squared normalized radius, three pairs of local RMS and
normalized contrast, dark and light channel contrasts, two chroma
contrasts and two log WB gains. There are no image grids, preset records,
paths, strings or per-look weights.

### V5 input vector

The following zero-based offsets are shared by the Go and Rust emulators
and the private numerical test. Convert percentages to fractions and
round each input to binary32 before evaluation. Missing sliders start at
zero. An omitted process version uses the modern process flag.

| Columns | Values |
| --- | --- |
| 0–2 | Absolute WB flag, (1,000,000/K − 182)/35, tint/25. All zero for inherited WB |
| 3–8 | Red, green and blue calibration hue, then saturation |
| 9–17 | EV, contrast, highlights, shadows, whites, blacks, clarity, texture, dehaze |
| 18–24 | Parametric shadows, darks, lights, highlights, then splits (default .25, .5, .75) |
| 25–33 | Shadows, midtones, highlights, each (chroma cos θ, chroma sin θ, luminance) plus the same three values of the Global wheel |
| 34–57 | Eight hue bands per axis in v3 order |
| 58–66 | Saturation, vibrance, balance, blending, post-crop vignette, lens vignette, shadow tint, monochrome flag, grain |
| 67–73 | Four profile flags in v3 order, process below 8, process at least 14, lens profile enable |
| 74–1101 | Master, red, green, blue PCHIP displacements from identity, 257 samples each including both endpoints |

### V5 training and accuracy

The networks learned from Camera Raw renders of 251 presets on 10 Nikon Zf
photos, plus 1,000 made-up looks, one photo each. A made-up look takes each
group of sliders from a different preset and varies the strength at random.
184 of them use the Global wheel. The file holds only the learned numbers,
no presets and no photos.

Scores below are CIEDE2000 on 16-pixel blocks between the NX Studio image
and the measured Camera Raw image. Lower is better. Both columns come from
the shipped converter, which picks the NP3 settings. The first row is a
trial training that left out 51 presets. The other two are a single check of
the final file on 20 other presets and 4 other photos, first with predicted
NX Studio images and then with real NX Studio renders, card settings included.

| Check | Images | Mean before | Mean now | p95 before | p95 now | Presets improved |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Presets left out of training | 499 | 3.25 | 3.05 | 6.47 | 6.32 | 43 of 50 |
| Separate presets and photos, predicted | 80 | 2.73 | 2.60 | 5.65 | 5.39 | 17 of 20 |
| Separate presets and photos, rendered | 80 | 2.65 | 2.54 | 5.43 | 5.16 | 14 of 20 |

The before column in the first row is a retrained copy of the previous
recipe, because the previous file had seen those presets. The 51st preset
uses the Global wheel, which the previous version rejected. Fitting an NP3
straight to the Camera Raw image scores a predicted 1.96 on the separate images, so
that is about the limit of the format. On 14 made-up looks with the Global
wheel, left out of a trial training, the mean is 3.9. The setting-by-setting
conversion they got before scores 10.0.

These scores come from the version before the forward model got its new
numbers. The new numbers were checked on the 51 presets of the first row, with
the trial training that left them out. In 102 real NX Studio renders, two
photos for each preset, the mean fell from 3.00 to 2.95 and p95 from 6.17 to
6.05. 26 of the 51 presets got closer, and the largest rise in one image was
0.46.

## V3 binary contract

All dimensions are little-endian uint32. All floating arrays are finite
IEEE 754 little-endian values in C order, last index fastest. Version 1
uses binary64 throughout. In version 2 the reference array remains binary64
and B, U, alpha, correction and stops use binary32. Both loaders widen the
parameters to binary64 for evaluation. The file contains no names, paths,
text records, padding, alignment bytes or image positions.
The total file limit is 64 MiB. A checksum detects damage, it does not
authenticate the origin. Use a known export from a trusted source.

| Order | Representation | Meaning |
| --- | --- | --- |
| 1 | 8 bytes, hex `52 43 50 56 33 00 00 02` (or final `01`) | File signature and schema version |
| 2 | 4 uint32 | Kind (must be 1), group count H, total chart row count M, fixed-WB eligibility flags (bit 0 absolute, bit 1 inherited) |
| 3 | B[241,3] | Shared global response from chart features to encoded RGB deltas |
| 4 | H consecutive groups | Group layout below |
| 5 | correction[41,M,3] | Additive neutral Clarity deltas, indexed by Nikon quarter-step −20 through +20, then global row |
| 6 | stops[M,15,3] | Camera response field in global chart order |
| 7 | 32 bytes | Raw SHA-256 of all preceding bytes, followed by EOF |

Each group covers the rows which share an observed training panel. Its
fields appear consecutively in this order.

| Field | Shape | Meaning |
| --- | --- | --- |
| n, m | 2 uint32 | Number of support presets and local chart rows |
| positions | m uint32 | Zero-based global row for each local row, collectively a permutation of 0 through M−1 |
| reference | [m,13] | Neutral Nikon RGB, neutral Adobe RGB (both encoded sRGB 0–1), squared normalized radius, five signed luma high-pass bands at sigma 1/2/4/8/16 and RMS at sigma 4 |
| U | [n,107] | Kernel support vectors in preset feature order |
| alpha | [n,m,3] | Fitted per-support residual coefficients in local row and RGB order |

The final research layout has M = 3600, ten sets of 360 positions.
Two groups have (n,m) = (40,1800) and (251,1800). H must be 1–64, M
1–8192, n 1–4096 and m positive. The column order and scaling are fixed
by `internal/reverse/features.go`. Changing them requires a new version.
The last three features use the forward model in `internal/lut/v5`. After
a change there, fit B and alpha again.

## V3 feature contract

Z represents a preset. Missing numeric fields start at zero. Percentages
are divided by 100 before the scale factors in this table. A positive
Temperature selects the absolute stratum. Incremental WB has no direct
columns in Z, though its normal slider transfer can influence G.

| Z columns, zero-based | Values |
| --- | --- |
| 0–4 | 2, absolute flag × 2.4, (Kelvin − 5500)/1300 and Tint/30 (both zero if inherited), EV × 3 |
| 5–8 | Indicators for Embedded, Default Color, Adobe Standard and empty profile |
| 9–13 | Contrast, highlights, shadows, whites, blacks × 2 |
| 14–17 | Parametric shadows, darks, lights, highlights |
| 18–22 | Clarity, dehaze and texture × 1.4, post-crop and lens vignette |
| 23–62 | Master, red, green and blue PCHIP curves, each sampled at 10 evenly spaced positions from .025 to .975, identity subtracted, × 5 |
| 63–70 | Saturation and vibrance × 2, primary R/G/B hue then R/G/B saturation |
| 71–94 | HSL × .48, axis first, then red, orange, yellow, green, aqua, blue, purple, magenta |
| 95–106 | Shadow, midtone, highlight and global grading, each (sat cos θ, sat sin θ, .6 × luminance) × 2 |

G has one 241-element row per reference color. Use `reverse.Parse(xmp)`
then `features.Row(reference)` to build it. The column ranges are 0–5
base, 6–17 profile, 18–29 WB, 30–33 exposure, 34–63 tone, 64–75
parametric, 76–96 detail, 97–102 vignettes, 103–124 curves before and
after tone, 125–138 saturation and vibrance, 139–156 calibration,
157–177 HSL, 178–237 grading and 238–240 slider transfer.

For each support vector u, let d² be the squared Euclidean distance from
Z. Its weight is `4 × (2 + .22 dot(Z,u) + exp(−.6 d²) + 1.25 exp(−.12 d²))`.
The target is the neutral Adobe color plus G × B plus the weighted sum of
alpha, scattered by positions. Subtract the correction at
`20 + round(Clarity2012/5)` (ties away from zero) and clip to [0,1].

The 15 camera fields hold log ratios of (adjusted RGB + .05) to (neutral
RGB + .05). Their order is baseline, 4200/5000/5600/6200/7000 K, green 3,
magenta 3, −2/3 and +2/3 EV, then ADL 1/2/3/4/6. Interpolate fixed WB in
reciprocal Kelvin. ADL 0 keeps the capture setting. Codes 1/2/3/4/6 mean
Off, Low, Normal, High and Extra high. Code 5 is rejected.

## Output and verification

The 46 integers are saturation, 8 hues, 8 saturations, 8 luminances,
shadow hue/chroma, highlight hue/chroma, balance, midtone hue/chroma,
shadow/midtone/highlight brightness, blending, then ten nondecreasing
byte ordinates at 0,18,38,63,92,125,161,196,228,255. The normal NP3
writer computes the saved 257-word bank. The display name is the preset name,
cut to 19 UTF-8 bytes, or "Recipe" when the preset has none. Presets that
share their first 19 bytes get the same name.

## Inverse fit

Both engines search with the forward color model in `internal/lut/v5`.
The solver optimizes five tone sliders and 36 color controls over 18 rounds, transfers
the neutral ramp to ten knots, then optimizes the 46 stored settings over 15
rounds. Every trial uses the 257-word bank that the NP3 would store. The damped Gauss–Newton steps use Cartesian wheel coordinates,
integer finite differences and CIEDE2000 residuals with unit factors.

Menu proposals use up to 360 evenly spaced patches. The fit refines each
distinct eligible winner over eight rounds on the complete chart. The final
cost is mean ΔE00 + 0.18 × p95, plus 0.015 for fixed WB, 0.01 per absolute
third EV and 0.01 for an ADL override. Inherited and absolute WB have separate
eligibility flags. While the tint gate is off, a deliverable fixed-WB fit
uses zero tint. In strata that veto all fixed WB, the solver preserves the
research comparison set before applying the veto.

Both engines cache unchanged grading inputs and reuse chart values while
testing nearby integer steps. Rust also uses bounded polynomial
approximations for repeated powers and splits the normal equations by chart
rows. Independent trial scores split by candidate. Both solvers rank lines
before axes and keep the first minimum. An axis trial that repeats the selected controls keeps the earlier
score, so rounding differences cannot change the next damping factor.
The limiting axis uses its exact scale when a step hits its bound. This
avoids shifting a half-integer by one unit of floating-point precision.

## V3 verification

The committed test inputs are synthetic. The Python script
`internal/reverse/testdata/generate.py` creates 30 XMPs, a two-row model
and independent target charts. The small chart has no calibrated camera
responses. The Go snapshots in `mini.json` and `exported.json` contain
integer controls, camera settings and NP3 SHA-256 digests. The full model
uses `exported.json`. They show when a fit changes, not whether it is right.

Run the following from the repository root with the optional private
variables unset. The two Node checks also run in the ordinary parity jobs.

```sh
go test ./internal/reverse
RECIPE_V3_ALL=1 go test -timeout 30m -run '^TestCompactSynthetic$' ./internal/reverse
cargo test --locked --release --manifest-path crates/Cargo.toml -p recipe-core --test reverse -- --include-ignored
node crates/parity/cli.mjs --reverse-only
node crates/parity/wasm.mjs --reverse-only
```

To reproduce the shipped file from the binary64 export, pass the export and
a new destination to `python internal/reverse/testdata/compact.py`. It
verifies both SHA-256 digests and refuses to replace an existing file. Keep
the export outside the repository. No source presets or photos are needed.

| Numeric input | SHA-256 |
| --- | --- |
| Export | `3cdea804a07036c9cbd90a09d7c71e1019c44d02b27d7f18b8082468ea74c452` |
| Shipped | `2044add190e376727d44c83bfbaabb22b9d6d356abd5f7a99289faae8030c385` |

## Effect of the new forward model

The December 2026 forward model replaced the one both searches used before.
The v5 parameters did not depend on it and stayed the same. B and alpha of
v3 were fitted again with the same method and data. On looks left out of
the fit, v3's predicted colors were as close as before (mean ΔE00 3.29).

These are NX Studio renders of the finished NP3s. The first two rows
compare the synthetic looks on a chart with the model's own target, after
its estimate of the camera settings. The chart is also the one the forward
model was fitted to, with other settings. The last row compares 20 looks on
four photos, rendered with the camera settings, with Camera Raw's renders in
blocks of 16 pixels. None of those looks or photos was used in a fit.

| Test | Before, mean / p95 | Now, mean / p95 |
| --- | ---: | ---: |
| v5, 33 synthetic looks on a chart | 1.69 / 3.81 | 1.56 / 3.62 |
| v3, 30 synthetic looks on a chart | 2.10 / 4.79 | 2.01 / 4.71 |
| v5, 80 photos with a look | 2.65 / 5.43 | 2.66 / 5.39 |

## V3 local performance

These times were measured with the previous forward model.

Timings varied with other work on the Windows host. Early development
measurements on synthetic sample 03 were 7.57 s native Go before the
changes, 5.28 s with caching and 2.89 s for the threaded Rust CLI.
The original Go WASM call took 102.00 s in Node and the cached Go call
took 52.59 s. The eight-worker Rust wrapper in Chrome reached a median
of 4.06 s over five warm calls during development.

For the final build, Chrome 159 reported 24 hardware threads. The module
and compact model bytes were already loaded. Timing each awaited call
includes decoding, worker startup, fitting and NP3 packing. Both sweeps
verified all 30 card objects and NP3 digests. The p95 is the 29th sorted
observation. There were no model fetches or server calls during conversion.

| Chrome run | Median | p95 | Under 5 s |
| --- | ---: | ---: | ---: |
| Other tests running | 5.18 s | 8.87 s | 14/30 |
| Other test suites stopped, host still busy | 7.89 s | 11.96 s | 4/30 |

In a final back-to-back sample 03 check under load, the old Go test took
62.59 s, the Rust CLI 11.02 s and the Go CLI 13.90 s. The last five warm
Chrome calls had a median of 10.16 s. The host was shared and the Go
test and CLI timers have different boundaries. These measurements do
not establish a five-second browser budget across the corpus.
