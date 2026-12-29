# How settings are mapped

This page covers setting-by-setting conversion: `--engine classic`, before its tone and color adjustment from Nikon to Lightroom. Normally Recipe matches the whole look instead, [to Nikon](reverse-model.md) and [to Lightroom](command-line.md#nikon-to-lightroom).

`--xmp-raw-stat-transfer` writes an XMP with exactly these values. For byte positions, see [the NP3 file format](np3-format-specification.md).

## Shared settings

All values are limited to the range of the format they are written to.

| Nikon | NP3 range | Lightroom (`crs:`) | Conversion |
| --- | --- | --- | --- |
| Sharpening | −3 to 9, in quarters | `Sharpness`, 0 to 150 | (NP3 + 3) × 12.5 |
| Clarity | −5 to 5, in quarters | `Clarity2012`, −100 to 100 | NP3 × 20 |
| Mid-Range Sharpening | −5 to 5, in quarters | None | v5 maps it to `Texture` |
| Contrast | −100 to 100 | `Contrast2012` | Same number |
| Highlights | −100 to 100 | `Highlights2012` | Same number |
| Shadows | −100 to 100 | `Shadows2012` | Same number |
| White Level | −100 to 100 | `Whites2012` | Same number |
| Black Level | −100 to 100 | `Blacks2012` | Same number |
| Saturation | −100 to 100 | `Saturation` | Same number |

The same number doesn't mean the same picture. The two programs apply their sliders differently.

## Color Blender and HSL

Eight colors, each with three values from −100 to 100, copied across unchanged. Nikon's Cyan is Lightroom's Aqua, its Chroma is Saturation and its Brightness is Luminance.

## Color grading

Hue, saturation and luminance of the shadows, midtones and highlights are copied, with Blending and Balance. Lightroom stores the shadow and highlight color, and Balance, in the older `SplitToning` fields. Recipe reads those first, including an explicit zero.

NP3 files store the zones in the order shadows, midtones, highlights. A missing Lightroom blending value counts as 50.

NP3 has no Global wheel. Setting-by-setting conversion leaves it out. Whole-look matching includes it.

## Tone curve

The Lightroom master curve becomes an NP3 curve of 2 to 20 points with Nikon's matching 257 samples. A curve replaces the five tone settings in an NP3. A straight curve isn't written.

## Approximations, Lightroom to Nikon

| Lightroom | Added to |
| --- | --- |
| Vibrance | Saturation, at 0.5 |
| Dehaze | Contrast, at 0.5, and Black Level, at −0.25 |
| Relative temperature | All three grading zones, at 0.5: orange (40°) when warmer, blue (220°) when cooler |
| Relative tint | All three grading zones, at 0.5: magenta (300°) or green (120°) |
| Red calibration | Color Blender red at 0.5 and orange at 0.25 |
| Green calibration | Color Blender green at 0.5 and yellow at 0.25 |
| Blue calibration | Color Blender blue at 0.5 and cyan at 0.25 |

[What doesn't carry over](known-conversion-limitations.md) lists the settings that are left out.

## In the code

The Rust mapping is in `crates/recipe-core/src/np3` and `src/xmp`, and the tone and color adjustment in `src/converter/calibration.rs`. The Go versions, which the tests compare against, are in `internal/formats` and `internal/converter`.
