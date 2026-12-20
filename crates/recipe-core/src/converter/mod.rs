use crate::{Format, UniversalRecipe, np3, xmp};
mod calibration;
mod curves;

#[derive(Default)]
pub struct ConvertOptions<'a> {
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

pub fn convert_with_options(
    input: &[u8],
    from: Format,
    to: Format,
    o: ConvertOptions<'_>,
) -> Result<Vec<u8>, String> {
    let export = from == Format::Np3 && to == Format::Xmp;
    if !export
        && (o.xmp_auto_lateral_ca.is_some()
            || o.xmp_lens_profile_enable.is_some()
            || o.xmp_canonical_grading_export)
    {
        return Err("optics and canonical export require NP3 to XMP".into());
    }
    if o.xmp_canonical_grading_import && !(from == Format::Xmp && to == Format::Np3) {
        return Err("canonical import requires XMP to NP3".into());
    }
    if o.disable_xmp_visual_calibration
        && (o.apply_xmp_visual_calibration || !o.xmp_visual_calibration_mode.is_empty())
    {
        return Err("raw transfer conflicts with calibration".into());
    }
    if o.preserve_native_curve_points
        && (!export || !o.disable_xmp_visual_calibration || o.flatten_curves || o.densify_curves)
    {
        return Err("reference export requires raw NP3 to XMP without curve transforms".into());
    }
    let mut r = match from {
        Format::Np3 => np3::parse(input)?,
        Format::Xmp => xmp::parse_with_options(input, o.xmp_canonical_grading_import)?,
    };
    if o.preserve_native_curve_points {
        if !np3::inspect_native_curve(input)?.is_some_and(|c| {
            (2..=16).contains(&c.point_count) && usize::from(c.point_count) == r.point_curve.len()
        }) || r.parametric() != [0; 4]
        {
            return Err("validate np3: source-curve reference export requires a tagged native graphical curve with 2..16 points and no competing parametric curve".into());
        }
        r.skip_curve_simplification = true;
    }
    if o.flatten_curves && from != to {
        curves::flatten(&mut r)
    } else if export && o.densify_curves && r.point_curve.len() >= 2 {
        curves::densify(&mut r);
        r.skip_curve_simplification = true
    }
    if to == Format::Np3 {
        return np3::generate(&r);
    }
    let refine = export
        && !o.disable_xmp_visual_calibration
        && calibration::apply(&mut r, o.xmp_visual_calibration_mode);
    let result = xmp::generate_with_options(
        &r,
        xmp::GenerateOptions {
            auto_lateral_ca: o.xmp_auto_lateral_ca,
            lens_profile_enable: o.xmp_lens_profile_enable,
            canonical_color_grading: o.xmp_canonical_grading_export,
            curve_refine_saturation: refine.then_some(0),
            ..Default::default()
        },
    )?;
    if o.preserve_native_curve_points && xmp::parse(&result)?.point_curve != r.point_curve {
        return Err("reference point verification failed".into());
    }
    Ok(result)
}
