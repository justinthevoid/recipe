use crate::{Format, UniversalRecipe, np3, xmp};
mod calibration;
mod curves;

#[derive(Default, PartialEq)]
pub struct ConvertOptions<'a> {
    /// Empty or "default" keeps standard conversion. "v5" is NP3 → XMP only.
    pub engine: &'a str,
    pub flatten_curves: bool,
    pub densify_curves: bool,
    pub preserve_native_curve_points: bool,
    pub apply_xmp_visual_calibration: bool,
    pub disable_xmp_visual_calibration: bool,
    pub xmp_visual_calibration_mode: &'a str,
    pub xmp_canonical_grading_import: bool,
    pub xmp_canonical_grading_export: bool,
    pub xmp_auto_lateral_ca: Option<bool>,
    pub xmp_lens_profile_enable: Option<bool>,
}

/// Export a recipe through the existing Flexible Color writer. The Look
/// reflects NP3 precision, field omissions and master-curve priority.
pub fn generate_v5(recipe: &UniversalRecipe) -> Result<Vec<u8>, String> {
    // Check before the writer can clamp or discard a wheel.
    recipe
        .validate_grading_for_lut()
        .map_err(|e| format!("generate np3: {e}"))?;
    let data = np3::generate(recipe).map_err(|e| format!("generate np3: {e}"))?;
    convert_with_options(
        &data,
        Format::Np3,
        Format::Xmp,
        ConvertOptions {
            engine: "v5",
            ..Default::default()
        },
    )
}

/// Use strict canonical grading, including explicit zero-valued wheels.
pub fn generate_v5_from_canonical_xmp(input: &[u8]) -> Result<Vec<u8>, String> {
    let recipe = xmp::parse_with_options(input, true).map_err(|e| format!("parse xmp: {e}"))?;
    generate_v5(&recipe)
}

pub fn convert_with_options(
    input: &[u8],
    from: Format,
    to: Format,
    o: ConvertOptions<'_>,
) -> Result<Vec<u8>, String> {
    convert_with_options_report(input, from, to, o).map(|(bytes, _)| bytes)
}
/// Go's ConvertWithOptionsReport returns one newline-separated diagnostic.
pub fn convert_with_options_report(
    input: &[u8],
    from: Format,
    to: Format,
    o: ConvertOptions<'_>,
) -> Result<(Vec<u8>, String), String> {
    let mut notices = Vec::<String>::new();
    let export = from == Format::Np3 && to == Format::Xmp;
    match o.engine {
        "" | "default" => {}
        "v5" if export
            && o == (ConvertOptions {
                engine: "v5",
                ..Default::default()
            }) => {}
        "v5" => {
            return Err(format!(
                "validate {}: engine v5 requires NP3→XMP without other conversion options",
                to.name()
            ));
        }
        "v3" => {
            return Err(format!(
                "validate {}: engine v3 requires ConvertWithCard and a reverse model",
                to.name()
            ));
        }
        other => return Err(format!("validate {}: unknown engine {other:?}", to.name())),
    }
    if !export && (o.xmp_auto_lateral_ca.is_some() || o.xmp_lens_profile_enable.is_some()) {
        return Err(format!(
            "validate {}: explicit Adobe optical corrections require NP3→XMP output",
            to.name()
        ));
    }
    if o.xmp_canonical_grading_import && !(from == Format::Xmp && to == Format::Np3) {
        return Err(format!(
            "validate {}: canonical Adobe color-grading import requires XMP→NP3",
            to.name()
        ));
    }
    if o.xmp_canonical_grading_export && !export {
        return Err(format!(
            "validate {}: canonical Adobe color-grading export requires NP3→XMP",
            to.name()
        ));
    }
    if o.disable_xmp_visual_calibration
        && (o.apply_xmp_visual_calibration || !o.xmp_visual_calibration_mode.is_empty())
    {
        return Err(format!(
            "validate {}: raw parameter transfer cannot be combined with explicit visual calibration",
            to.name()
        ));
    }
    if o.preserve_native_curve_points
        && (!export || !o.disable_xmp_visual_calibration || o.flatten_curves || o.densify_curves)
    {
        return Err("validate np3: source-curve reference export requires native NP3→XMP, raw-stat-transfer, and no other calibration or curve transform".into());
    }
    let mut r = match from {
        Format::Np3 => np3::parse(input),
        Format::Xmp => xmp::parse_with_options(input, o.xmp_canonical_grading_import),
    }
    .map_err(|e| format!("parse {}: {e}", from.name()))?;
    if o.engine == "v5" {
        let src = np3::inspect_flexible_color(input).map_err(|e| format!("validate np3: {e}"))?;
        let bytes = crate::lut::v5::table(&r, src.samples.as_ref())
            .and_then(|nodes| xmp::generate_v5(&r, src.sharpening, &nodes))
            .map_err(|e| format!("generate xmp: {e}"))?;
        return Ok((bytes, String::new()));
    }
    if o.preserve_native_curve_points {
        let native = np3::inspect_native_curve(input).map_err(|e| format!("parse np3: {e}"))?;
        if !native.as_ref().is_some_and(|c| {
            (2..=16).contains(&c.point_count) && usize::from(c.point_count) == r.point_curve.len()
        }) || r.parametric() != [0; 4]
        {
            return Err("validate np3: source-curve reference export requires a tagged native graphical curve with 2..16 points and no competing parametric curve".into());
        }
        let extended = native
            .is_some_and(|c| c.input != [0, 255] || c.output != [0, 255] || c.scalar != [1, 0]);
        let unmapped = if extended {
            "Nikon's native curve range/scalar controls and separate 257-sample gamma remain unmapped"
        } else {
            "Nikon's separate 257-sample gamma remains unmapped"
        };
        notices.push(format!("Source-curve reference only: original points preserved; {unmapped}; rendered parity is unverified."));
        r.skip_curve_simplification = true;
    }
    if o.flatten_curves && from != to {
        curves::flatten(&mut r)
    } else if export && o.densify_curves && r.point_curve.len() >= 2 {
        curves::densify(&mut r);
        r.skip_curve_simplification = true
    }
    if !export && (o.apply_xmp_visual_calibration || !o.xmp_visual_calibration_mode.is_empty()) {
        notices.push("XMP visual calibration skipped: requires NP3→XMP".into());
    }
    if to == Format::Np3 {
        let out = np3::generate(&r).map_err(|e| format!("generate np3: {e}"))?;
        if !r.format_specific_binary.contains_key(np3::GAMMA_KEY) {
            warnings(&r, &mut notices)
        }
        if o.xmp_canonical_grading_import {
            notices.push("Experimental canonical Adobe color-grading import; rendered Nikon/Adobe parity is not established.".into());
        }
        return Ok((out, notices.join("\n")));
    }
    let refine = export
        && !o.disable_xmp_visual_calibration
        && calibration::apply(&mut r, o.xmp_visual_calibration_mode, &mut notices);
    let result = xmp::generate_with_options(
        &r,
        xmp::GenerateOptions {
            auto_lateral_ca: o.xmp_auto_lateral_ca,
            lens_profile_enable: o.xmp_lens_profile_enable,
            canonical_color_grading: o.xmp_canonical_grading_export,
            curve_refine_saturation: refine.then_some(0),
            ..Default::default()
        },
    )
    .map_err(|e| format!("generate xmp: {e}"))?;
    if o.preserve_native_curve_points
        && !xmp::parse(&result).is_ok_and(|actual| actual.point_curve == r.point_curve)
    {
        return Err("verify xmp: source-curve reference output did not preserve every authored graphical point".into());
    }
    if o.xmp_canonical_grading_export {
        let mut note="Experimental canonical Adobe color-grading export; rendered Nikon/Adobe parity is not established.".to_string();
        if o.disable_xmp_visual_calibration {
            note.push_str(" XMP visual calibration is disabled for this export.")
        } else {
            let mode = if o.xmp_visual_calibration_mode.is_empty() {
                "auto"
            } else {
                o.xmp_visual_calibration_mode
            };
            note.push_str(&format!(
                " Existing XMP visual calibration selection {mode:?} is unchanged."
            ))
        }
        notices.push(note);
    }
    Ok((result, notices.join("\n")))
}

fn warnings(r: &UniversalRecipe, out: &mut Vec<String>) {
    for (name, n, msg) in [
        (
            "Clarity",
            r.clarity,
            "Clarity affects mid-tone contrast via frequency separation",
        ),
        (
            "Texture",
            r.texture,
            "Texture affects fine detail enhancement",
        ),
        ("Dehaze", r.dehaze, "Dehaze removes atmospheric haze"),
    ] {
        if n != 0 {
            out.push(format!(
                "NP3 conversion warning [Advisory] {name} ({n}): {msg}"
            ))
        }
    }
    let rgb = "NP3 only supports master tone curve, not per-channel curves";
    for (name, p, msg) in [
        ("PointCurveRed", &r.point_curve_red, rgb),
        ("PointCurveGreen", &r.point_curve_green, rgb),
        ("PointCurveBlue", &r.point_curve_blue, rgb),
    ] {
        if !p.is_empty() {
            out.push(format!(
                "NP3 conversion warning [Critical] {name} ({} points): {msg}",
                p.len()
            ))
        }
    }
    let n = r.point_curve.len();
    let linear = np3::curve::is_linear(&r.point_curve);
    if n > 0 && !linear && !r.format_specific_binary.contains_key("np3_raw") {
        if np3::curve::master_points(&r.point_curve).is_empty() {
            out.push(format!("NP3 conversion warning [Critical] PointCurve ({n} points): NP3 requires two distinct inputs. Master curve omitted."));
        } else {
            if n > 20 {
                out.push(format!("NP3 conversion warning [Advisory] PointCurve ({n} points): Master curve reduced to the NP3 limit of 20 points or fewer."));
            }
            let levels = [
                r.contrast,
                r.highlights,
                r.shadows,
                r.whites,
                r.blacks,
                r.dehaze,
            ];
            if levels != [0; 6] {
                let [c, h, s, w, b, d] = levels;
                out.push(format!("NP3 conversion warning [Critical] Basic tone adjustments (Contrast:{c} Highlights:{h} Shadows:{s} Whites:{w} Blacks:{b} Dehaze:{d}): NP3 master curve replaces the five tone sliders. These adjustments and the Dehaze approximation were omitted."));
            }
        }
    }
    let [s, d, l, h] = r.parametric();
    if [s, d, l, h] != [0; 4] {
        out.push(format!("NP3 conversion warning [Advisory] Parametric Curve Sliders (Shadows:{s} Darks:{d} Lights:{l} Highlights:{h}): XMP parametric curve zone sliders are not supported in NP3"))
    }
}
