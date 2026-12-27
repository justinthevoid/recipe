use super::{CRS, Direction, META, RDF, check_range, validate};
use crate::models::{COLORS, ColorGradingZone, ToneCurvePoint as Point, UniversalRecipe};

pub(super) fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&#34;")
        .replace('\'', "&#39;")
        .replace('\n', "&#xA;")
        .replace('\r', "&#xD;")
        .replace('\t', "&#x9;")
        // XML has no way to write these. Go puts U+FFFD there too.
        .replace(
            |c: char| c < ' ' || matches!(c, '\u{fffe}' | '\u{ffff}'),
            "\u{fffd}",
        )
}

/// Serialize in the same attribute order, precision and indentation as Go.
pub fn generate(r: &UniversalRecipe) -> Result<Vec<u8>, String> {
    generate_with_options(r, Default::default())
}

#[derive(Default)]
pub struct GenerateOptions<'a> {
    pub camera_profile_override: &'a str,
    pub curve_refine_saturation: Option<i64>,
    pub auto_lateral_ca: Option<bool>,
    pub lens_profile_enable: Option<bool>,
    pub canonical_color_grading: bool,
}

pub fn generate_with_options(
    r: &UniversalRecipe,
    opts: GenerateOptions<'_>,
) -> Result<Vec<u8>, String> {
    render(r, opts, None)
}
pub(super) fn render(
    r: &UniversalRecipe,
    opts: GenerateOptions<'_>,
    table: Option<&super::enhanced_lut::Table>,
) -> Result<Vec<u8>, String> {
    validate(r)?;
    let master = r.parametric() == [0; 4] && valid(&r.point_curve);
    let mut canonical;
    let refinement = opts
        .curve_refine_saturation
        .or(r.xmp_point_curve_refine_saturation);
    if let Some(v) = refinement {
        check_range(Direction::Export, "CurveRefineSaturation", v, 0, 100)?;
    }
    if opts.canonical_color_grading {
        check_canonical_export(r)?;
    }
    if refinement.is_some() && !master {
        return Err("generate xmp: curve refinement requires a master point curve".into());
    }
    let r = if let Some(cg) = r.color_grading.filter(|_| table.is_none()) {
        canonical = r.clone();
        canonical.split_balance = cg.balance;
        canonical.split_shadow_hue = cg.shadows.hue;
        canonical.split_shadow_saturation = cg.shadows.chroma;
        canonical.split_highlight_hue = cg.highlights.hue;
        canonical.split_highlight_saturation = cg.highlights.chroma;
        &canonical
    } else {
        r
    };
    let mut out = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="{META}" x:xmptk="Adobe XMP Core 5.6-c140">
  <rdf:RDF xmlns:rdf="{RDF}">
    <rdf:Description"#
    );
    let sep = if table.is_some() { " " } else { "\n     " };
    out.push_str(&format!(r#"{sep}rdf:about=""{sep}xmlns:crs="{CRS}""#));
    let mut attr = |key: &str, value: &str| {
        out.push_str(&format!("{sep}crs:{key}=\"{value}\""));
    };
    attr("PresetType", "Normal");
    let look = table.and_then(|t| t.look.as_deref());
    if let Some(t) = table.filter(|_| look.is_none()) {
        attr("UUID", &t.uuid);
        attr("SupportsHighDynamicRange", "False");
        attr("SupportsNormalDynamicRange", "True");
    }
    if !r.name.is_empty() {
        attr("Name", &escape(&r.name))
    }
    attr("Version", "15.0");
    attr(
        "ProcessVersion",
        if look.is_some() { "15.4" } else { "11.0" },
    );
    attr("HasSettings", "True");
    for (name, flag) in [
        ("AutoLateralCA", opts.auto_lateral_ca),
        ("LensProfileEnable", opts.lens_profile_enable),
    ] {
        if let Some(flag) = flag {
            attr(name, if flag { "1" } else { "0" })
        }
    }
    let profile = if !opts.camera_profile_override.is_empty() {
        opts.camera_profile_override
    } else if r.camera_profile_name.is_empty() {
        "Camera Flexible Color"
    } else {
        &r.camera_profile_name
    };
    attr("CameraProfile", &escape(profile));
    if look.is_some() {
        attr("CurveRefineSaturation", "0");
    } else if let Some(v) = refinement {
        attr("CurveRefineSaturation", &v.to_string())
    }
    attr("Exposure2012", &format!("{:.2}", r.exposure));
    attr("Contrast2012", &r.contrast.to_string());
    attr("Highlights2012", &r.highlights.to_string());
    attr("Shadows2012", &r.shadows.to_string());
    attr("Whites2012", &r.whites.to_string());
    attr("Blacks2012", &r.blacks.to_string());
    attr("Saturation", &r.saturation.to_string());
    attr("Vibrance", &r.vibrance.to_string());
    attr("Clarity2012", &r.clarity.to_string());
    attr("Sharpness", &r.sharpness.to_string());
    if let Some(t) = r.temperature {
        attr("Temperature", &t.to_string())
    }
    attr("Tint", &r.tint.to_string());
    attr("ParametricShadows", &r.tone_curve_shadows.to_string());
    attr("ParametricDarks", &r.tone_curve_darks.to_string());
    attr("ParametricLights", &r.tone_curve_lights.to_string());
    attr("ParametricHighlights", &r.tone_curve_highlights.to_string());
    attr(
        "ParametricShadowSplit",
        &r.tone_curve_shadow_split.to_string(),
    );
    attr(
        "ParametricMidtoneSplit",
        &r.tone_curve_midtone_split.to_string(),
    );
    attr(
        "ParametricHighlightSplit",
        &r.tone_curve_highlight_split.to_string(),
    );
    attr("GrainAmount", &r.grain_amount.to_string());
    attr("GrainSize", &r.grain_size.to_string());
    attr("GrainFrequency", &r.grain_roughness.to_string());
    for (name, c) in COLORS.into_iter().zip(r.colors()) {
        for (kind, n) in [
            ("Hue", c.hue),
            ("Saturation", c.saturation),
            ("Luminance", c.luminance),
        ] {
            attr(&format!("{kind}Adjustment{name}"), &n.to_string())
        }
    }
    attr("SplitToningShadowHue", &r.split_shadow_hue.to_string());
    attr(
        "SplitToningShadowSaturation",
        &r.split_shadow_saturation.to_string(),
    );
    attr(
        "SplitToningHighlightHue",
        &r.split_highlight_hue.to_string(),
    );
    attr(
        "SplitToningHighlightSaturation",
        &r.split_highlight_saturation.to_string(),
    );
    attr("SplitToningBalance", &r.split_balance.to_string());
    if let Some(cg) = r
        .color_grading
        .or_else(|| table.map(|_| Default::default()))
    {
        for (name, z) in [
            ("Highlight", cg.highlights),
            (
                "Midtone",
                ColorGradingZone {
                    // The parser takes any midtone hue. Lightroom does not.
                    hue: cg.midtone.hue.clamp(0, 360),
                    ..cg.midtone
                },
            ),
            ("Shadow", cg.shadows),
        ] {
            for (kind, n) in [("Hue", z.hue), ("Sat", z.chroma), ("Lum", z.brightness)] {
                if table.is_none() && name != "Midtone" && kind != "Lum" {
                    continue;
                }
                attr(&format!("ColorGrade{name}{kind}"), &n.to_string())
            }
        }
        if r.color_grading.is_some() {
            attr("ColorGradeBlending", &cg.blending.to_string());
        }
    }

    if look.is_some() {
        attr("ToneCurveName2012", "Linear")
    } else if master {
        attr("ToneCurveName2012", "Custom")
    }
    if let Some(t) = table {
        out.push_str(&t.attributes)
    }
    out.push('>');
    let mut children = false;
    for (suffix, points) in [
        ("", &r.point_curve),
        ("Red", &r.point_curve_red),
        ("Green", &r.point_curve_green),
        ("Blue", &r.point_curve_blue),
    ] {
        if !valid(points) || (suffix.is_empty() && !master) {
            continue;
        }
        children = true;
        let name = format!("crs:ToneCurvePV2012{suffix}");
        out.push_str(&format!("\n      <{name}>\n        <rdf:Seq>"));
        let simplified;
        let seq = if suffix.is_empty() && r.skip_curve_simplification {
            points
        } else {
            simplified = simplify(points);
            &simplified
        };
        for p in seq {
            out.push_str(&format!(
                "\n          <rdf:li>{}, {}</rdf:li>",
                p.input, p.output
            ));
        }
        out.push_str(&format!("\n        </rdf:Seq>\n      </{name}>"));
    }
    if let Some(look) = look {
        out.push_str(look);
        children = true;
    }
    if children {
        out.push_str("\n    ")
    }
    out.push_str("</rdf:Description>\n  </rdf:RDF>\n</x:xmpmeta>");
    if table.is_some() && look.is_none() {
        out.push('\n')
    }
    Ok(out.into_bytes())
}

/// The three-way grade must fit Adobe's ranges and agree with any Split Toning.
fn check_canonical_export(r: &UniversalRecipe) -> Result<(), String> {
    let cg = r
        .color_grading
        .ok_or("generate xmp (ColorGrading): explicit canonical grading requires ColorGrading")?;
    super::check_grading(cg, "generate")?;
    let fields = [
        ("HighlightHue", r.split_highlight_hue, cg.highlights.hue),
        (
            "HighlightSaturation",
            r.split_highlight_saturation,
            cg.highlights.chroma,
        ),
        ("ShadowHue", r.split_shadow_hue, cg.shadows.hue),
        (
            "ShadowSaturation",
            r.split_shadow_saturation,
            cg.shadows.chroma,
        ),
    ];
    // Four zeros mean that Split Toning is not used.
    if fields.iter().any(|(_, split, _)| *split != 0)
        && let Some((name, split, grade)) = fields.into_iter().find(|(_, a, b)| a != b)
    {
        return Err(format!(
            "generate xmp (SplitToning{name}): independent SplitToning value {split} conflicts with canonical ColorGrading value {grade}"
        ));
    }
    if r.split_balance != 0 && r.split_balance != cg.balance {
        return Err(
            "generate xmp (SplitToningBalance): independent balance conflicts with ColorGrading"
                .into(),
        );
    }
    Ok(())
}

fn valid(points: &[Point]) -> bool {
    points.len() >= 2
        && points
            .iter()
            .all(|p| (0..=255).contains(&p.input) && (0..=255).contains(&p.output))
        && points.windows(2).all(|p| p[0].input < p[1].input)
}
pub fn simplify(points: &[Point]) -> Vec<Point> {
    if !valid(points) {
        return vec![];
    }
    // Lightroom Classic's editable point curve supports 16 points.
    const LIMIT: usize = 16;
    if points.len() <= LIMIT {
        return points.to_vec();
    }

    // Budgeted RDP, with the same first-maximum tie break as Go.
    let mut kept = vec![0, points.len() - 1];
    while kept.len() < LIMIT {
        let mut best = 0.;
        let mut split = None;
        for (slot, pair) in kept.windows(2).enumerate() {
            let (lo, hi) = (pair[0], pair[1]);
            let (a, b) = (points[lo], points[hi]);
            let (dx, dy) = (b.input - a.input, b.output - a.output);
            let length = ((dx * dx + dy * dy) as f64).sqrt();
            for (i, p) in points.iter().enumerate().take(hi).skip(lo + 1) {
                let d = (((dy * (p.input - a.input) - dx * (p.output - a.output)).abs()) as f64)
                    / length;
                if d > best {
                    best = d;
                    split = Some((slot + 1, i));
                }
            }
        }
        let Some((slot, i)) = split else { break };
        kept.insert(slot, i);
    }
    kept.into_iter().map(|i| points[i]).collect()
}
