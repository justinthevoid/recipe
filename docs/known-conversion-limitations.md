# What doesn't carry over

Lightroom and Nikon don't offer the same controls, and they draw the same raw file differently. A converted look is close, not identical. Keep the original preset.

For measured color differences, see [How Lightroom looks are matched](reverse-model.md#v5-training-and-accuracy).

## Lightroom to Nikon

A Picture Control can't store these, so they are always left out:

- grain, vignettes and other effects that depend on the position in the frame
- masks, local adjustments, crops and lens corrections
- texture and noise reduction
- white balance and exposure

By default Recipe matches the color of the whole preset. White balance and exposure are then part of the match, and the recipe card tells you what to set on the camera. Separate red, green and blue curves, parametric curves, vibrance, dehaze and camera calibration count toward the match too, even though the NP3 has no such controls. It can't reproduce masks that depend on the picture, or color tables embedded in a preset.

**Black and white stays gray.** A sepia or other tint is left out, because the camera removes color after its color grading.

Presets that can't be matched, and every preset with `--engine classic`, are converted setting by setting:

| In Lightroom | In the NP3 |
| --- | --- |
| Exposure, absolute Temperature and Tint | Left out |
| Parametric curve, and red, green and blue curves | Left out, with a warning |
| Vibrance | Half of it is added to Saturation |
| Dehaze | Approximated with Contrast and Blacks |
| Relative temperature and tint, used for JPEGs | Approximated with color grading |
| Camera calibration | Approximated with the Color Blender |
| Sharpening radius, detail and masking | Left out |

**A tone curve replaces the tone sliders.** An NP3 with a custom curve ignores Contrast, Highlights, Shadows, Whites and Blacks. If a preset uses both, setting-by-setting conversion keeps the curve, drops the sliders and warns you. Saturation still works. A straight curve isn't written, so the sliders are kept.

An NP3 curve has at most 20 points. Longer ones are simplified, with a warning. Names are cut to 19 characters, or fewer with accents.

## Nikon to Lightroom

- **It needs the right profile.** The XMP selects Camera Flexible Color. If Lightroom doesn't have that profile for your camera, the colors will be further off.
- **It can't be converted back.** The colors go into a table inside the preset. Lightroom's sliders can't change what's in it, and Recipe refuses to make an NP3 from it, so keep the original.
- **It turns on** lens corrections and noise reduction.
- **Camera settings** such as Active D-Lighting aren't in an NP3, so they can't be converted.

Picture Controls other than Flexible Color, and every preset with `--engine classic`, are converted setting by setting, which is further off:

- **Curves are drawn differently.** Nikon draws a smooth curve through the points and Lightroom's segments differ. `--densify-curves` brings them closer.
- **Nikon's own curve samples, range and gamma** have no Lightroom equivalent.
- **Mid-Range Sharpening** has no direct match.

## Going there and back

NP3 to XMP and back isn't a way to store a preset, so keep the NP3. Only an XMP made with `--engine classic` can go back. Recipe recognizes the Camera Flexible Color profile it writes and copies those settings back instead of matching colors. Two things still change:

- **Color Blender brightness** can come back weaker. Nikon to Lightroom often lowers it to 80% to look right there, and the XMP doesn't say so. 39 comes back as 31, and 100 as 80. The tone sliders can be lowered the same way.
- **Mid-Range Sharpening** comes back as 0, because the XMP has no setting for it.

Converting with `--xmp-raw-stat-transfer`, then back with `--engine classic`, keeps the most settings unchanged.

## Found something else?

[Open an issue](https://github.com/justinthevoid/recipe/issues/new/choose) with the camera, the preset and a photo of the difference if you can share one.
