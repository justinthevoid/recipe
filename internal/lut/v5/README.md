# Forward Look model

This package predicts encoded sRGB values for the opt-in v5 NP3 export.
It runs the v6 point model on a 32³ grid. The spatial image predictor
is outside this path. The XMP generator maps Clarity separately.

## Embedded data

- `base.f64` contains the 17³ fitted base in little-endian float64 RGB,
  blue index fastest. Trilinear interpolation precedes clipping.
- `current.json` and `reference.json` hold the two point fits from
  the v6 parameters. The reference keys have their prefix removed.
  The spatial and Clarity coefficients are unused. The current fit uses
  the smooth branch and a 40 → 48 → 48 → 3 residual network.
- `controls.json` holds derived angular responses for Blender at ±100,
  positive saturation coupling, luminance projections, grading hue
  differences by channel, normalized taper, highlight/shadow basis
  pairs and the measured contrast shape. These coefficients depend on
  the Flexible Color model. They require provenance and distribution
  review before publication.

Source pins and the synthetic fixtures live in
[the reference directory](../../converter/testdata/v5/README.md).

## Portability

Preserve the order of the two fits and their historical interpolation
weights in `point.go`. Both affect the trained network. Evaluate in
float64. Round the RGB values and their product with 65535 to float32
before adding 0.5 and truncating. Detail controls use ties-to-even.
Signed integer controls use half-away rounding and truncating division.

The minimax curve solver breaks ties by earliest predecessor and then
prefers fewer points. A fused operation or a different transcendental
implementation can move a quantization boundary. Compare decoded nodes
and the 65³ test grid first. The table ID covers the uncompressed typed
stream, so one code changes the ID and Look UUID. Identical streams may
still produce different zlib bytes or XML escaping. Rust uses the port
of Go's compressor and the same Base85 alphabet.

Camera Raw can hang on a partial Base85 word. All three RGBTable writers
(v5, enhanced preset and profile) append zero to three NUL bytes after
the zlib checksum to complete the last four-byte word. This leaves the
table ID and the compressed data unchanged.

The table attribute must contain literal Base85, including apostrophes
inside its double quotes. Check the bytes before XML parsing, since a
parser would expand character references and hide a transport difference.
Other attributes, including the preset name, keep normal XML escaping.
