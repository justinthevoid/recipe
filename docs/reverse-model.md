# Reverse recipe card model

The experimental Go converter accepts a local parameter file. No model is
selected by default or downloaded. All conversions run locally.

```sh
recipe convert input.xmp --to np3 --engine v3 --model parameters.bin -o look.np3 --json
```

The JSON result adds `card` with `name` (also in the NP3), `white_balance`,
optional `kelvin`, signed integer `ev_thirds` and `active_d_lighting`.
Without `--json` the CLI displays fractions of a stop.
Add the compensation to the exposure you would normally use. "As shot"
leaves that setting alone. A camera exposure change can affect clipping
and noise. Camera acceptance and the G–M scale still need physical checks.
`enableTint` in `internal/reverse/card.go` keeps fine tuning off.

Go callers load a `reverse.Predictor` once with `reverse.Load(reader)` and use
`converter.ConvertWithCard(data, "xmp", "np3", options, predictor)`. In the Go
WASM build, `await convert(xmp, "xmp", "np3", false, false, "v3", model)` takes
two Uint8Arrays and returns `{bytes, card, warnings}`. Existing engines still
return a Uint8Array. Neither the Rust converter nor the site uses this flag.

## Binary contract, version 1

All dimensions are little-endian uint32. All arrays of coefficients are
finite IEEE 754 little-endian float64 in C order, last index fastest. No
names, paths, text records, padding, alignment bytes or image positions.
The total file limit is 64 MiB. A checksum detects damage, it does not
authenticate the origin. Use a known export from a trusted source.

| Order | Representation | Meaning |
| --- | --- | --- |
| 1 | 8 bytes, hex `52 43 50 56 33 00 00 01` | File signature and schema version |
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
The reference point fit uses the same coefficients as the older branch
of the forward model in `internal/lut/v5/reference.json`.

## Feature contract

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
writer computes the saved 257-word bank. The display name uses up to ten
UTF-8 bytes and an eight-character Base32 suffix from the first 40 bits
of the XMP SHA-256 (CRLF normalized to LF). This distinguishes shared
prefixes and same-name edits. A short digest cannot guarantee uniqueness.

## Inverse fit

The Go implementation uses the reference branch of the forward color model.
It optimizes five tone sliders and 36 color controls over 18 rounds, transfers
the neutral ramp to ten knots, then optimizes the 46 stored settings over 15
rounds. Trial curves use authored knots. Final selection uses the projected
257-word bank. The damped Gauss–Newton steps use Cartesian wheel coordinates,
integer finite differences and CIEDE2000 residuals with unit factors.

Menu proposals use up to 360 evenly spaced patches. The fit refines each
distinct eligible winner over eight rounds on the complete chart. The final
cost is mean ΔE00 + 0.18 × p95, plus 0.015 for fixed WB, 0.01 per absolute
third EV and 0.01 for an ADL override. Inherited and absolute WB have separate
eligibility flags. While the tint gate is off, a deliverable fixed-WB fit
uses zero tint. In strata that veto all fixed WB, the solver preserves the
research comparison set before applying the veto.

## Verification

- `go test ./...` runs the public suite. The standard-library script
  `internal/reverse/testdata/generate.py` creates 30 synthetic XMPs, a
  two-row numeric model and independent Python target charts. Tests check
  the charts to 1e−12 per component, exercise the actual inverse, compare
  controls against the saved NP3, check the sampled curve, and verify cards
  and distinct names. The small chart has no calibrated camera responses.
- `RECIPE_V3_MODEL` points at the external version 1 parameter file.
  `go test -timeout 30m -run '^TestExportedSynthetic$' ./internal/reverse`
  compares 30 synthetic cases against the Go export's regression snapshots
  in `exported.json`, including all 46 controls, card and exact NP3 digest.
  The reference model SHA-256 is
  `8a453245f0c82de18df43099bab3c55a3df2d5eeb9adf35ffc45c8824d8da0ba`.
- `node cmd/wasm/reverse_test.mjs` after a Go WASM build checks the legacy
  API, model errors and a complete synthetic conversion. With
  `RECIPE_V3_MODEL` set, it also verifies the full model on sample 03.
  Run full conversions off the UI thread. They can take minutes in WASM.
- For the independent comparison also set `RECIPE_V3_CHECK` to the private
  numeric check bundle from the matching research export. Run
  `go test -v -timeout 30m -run '^(TestFrozen|TestChartPrecision)$' ./internal/reverse`.
  The bundle starts with the model SHA-256, followed by 20 rows of preset
  and chart features, initial controls, clarity step, target chart and
  frozen integer predictions. Keep it outside the repository. No XMPs are
  needed. Setting `RECIPE_V3_CHART_ONLY=1` checks the independent target
  charts at 1e−10 RGB tolerance without running the inverse. The precision
  diagnostic simulates float32 and float16 rounding of all parameters
  except the reference coordinates. The loader only accepts float64.

The full private check requires all controls and settings to match exactly.
It also reports ΔE00 between the two fitted charts using the same CPU
transform and camera fields. The Go solver uses float64 and the reference
uses float32 GPU kernels during fitting. Small numerical changes can alter
the accepted integer steps. The current implementation misses that strict
check on six cases, including one card that differs by one third EV.
Across all 72,000 patches in the 20 reference charts, the mean, p95 and
p99 differences between fitted outputs are 0.07493, 0.40854 and 0.67523
ΔE00. The worst case by mean has a mean of 0.44025 and p95 of 0.89869.
These checks measure numerical agreement only. Camera, native-render and
held-out photographic evaluation remain separate.

## Model size

The uncompressed external model is 18,053,352 bytes. Keeping the chart
coordinates at binary64 and rounding the other parameters to binary32
would take 9,221,112 bytes. Binary16 would take 4,804,992 bytes. Those
are layout estimates, with unchanged metadata and no compression. Over
the 72,000 target patches the simulated binary32 conversion gives mean,
p95 and p99 errors of 0.0000053, 0.0000161 and 0.0000238 ΔE00. Binary16
gives 0.04244, 0.12652 and 0.19229. Even small changes can move the
integer solver. In a local full-fit experiment, the binary32 simulation
matched 19 of 20 reference settings and binary16 matched 16 of 20.
Keep the current model separate from the WASM bundle while evaluating
the size and runtime trade-offs.
