# Reverse recipe card model

The experimental Go converter accepts a local parameter file. No model is
selected by default or downloaded. All conversions run locally.

```sh
recipe convert input.xmp --to np3 --engine v3 --model parameters.bin -o look.np3 --json
```

The JSON result adds `card` with `name` (also in the NP3), `white_balance`,
optional `kelvin`, signed integer `ev_thirds`, `active_d_lighting` and
`placeholder`. Without `--json` the CLI displays fractions of a stop.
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
| 2 | 4 uint32 | Kind (1 fitted, 0 synthetic placeholder), group count H, total chart row count M, fixed-WB eligibility flags (bit 0 absolute, bit 1 inherited) |
| 3 | B[241,3] | Shared global response from chart features to encoded RGB deltas |
| 4 | H consecutive groups | Group layout below |
| 5 | correction[41,M,3] | Additive neutral Clarity deltas, indexed by Nikon quarter-step −20 through +20, then global row |
| 6 | stops[M,15,3] | Camera response field in global chart order |
| 7 | Kind 0 only, W[50,107+3M] | Synthetic test decoder. Never present in a fitted file |
| 8 | 32 bytes | Raw SHA-256 of all preceding bytes, followed by EOF |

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

`internal/reverse/testdata/generate.py` uses only Python's standard library.
It creates 30 synthetic XMPs and fits a placeholder ridge readout on the
first 24. W multiplies Z followed by the flattened target chart. Its rows
are 46 controls and EV thirds rounded to nearest even, then three ADL
scores in as-shot, Off, Low order. A positive temperature is rounded to
100 K and clipped to 4200–7000 K for this fixture. The frozen expectations
come from Python. Go tests decode the control bytes and verify all card
fields, distinct names and graph/bank agreement. Run `go test ./...` and
`node cmd/wasm/reverse_test.mjs` after building the Go WASM.

The fixture exercises transport only. A fitted model has no test readout.
The chart prediction and camera fields feed a separate inverse fit. This
stage refuses a fitted file at that boundary until the solver is integrated.
No camera or photographic accuracy follows from the synthetic checks.
