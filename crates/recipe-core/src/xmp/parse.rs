use super::{CRS, META, RDF, validate};
use crate::models::{
    COLORS, CameraProfile, ColorAdjustment, ColorGrading, ColorGradingZone, ToneCurvePoint,
    UniversalRecipe,
};
use roxmltree::{Document, Node};

fn child<'a, 'b>(node: Node<'a, 'b>, name: &str) -> Option<Node<'a, 'b>> {
    node.children().find(|n| n.has_tag_name(name))
}
fn curve(desc: Node<'_, '_>, name: &str) -> Result<Vec<ToneCurvePoint>, String> {
    let Some(seq) = child(desc, name).and_then(|c| child(c, "Seq")) else {
        return Ok(vec![]);
    };
    seq.children()
        .filter(|n| n.has_tag_name("li"))
        .enumerate()
        .map(|(i,li)| {
            let text=li.text().unwrap_or_default();
            let prefix=format!("parse xmp ({name}): ");
            let (x,y)=text.split_once(',').filter(|(_,y)|!y.contains(',')).ok_or_else(||format!("{prefix}invalid tone curve point format at index {i}: expected 'input, output', got '{text}'"))?;
            let parse=|s:&str,kind:&str|{
                let s=s.trim();
                let n=s.parse::<i32>().map_err(|_|format!("{prefix}invalid tone curve {kind} value at index {i}: strconv.Atoi: parsing {s:?}: invalid syntax"))?;
                if !(0..=255).contains(&n){return Err(format!("{prefix}tone curve {kind} out of range at index {i}: {n} (must be 0-255)"))}
                Ok(n)
            };
            Ok(ToneCurvePoint {
                input: parse(x,"input")?,
                output: parse(y,"output")?,
            })
        })
        .collect()
}

/// Parse Lightroom CRS attributes and PV2012 sequences from an XMP packet.
pub fn parse(input: &[u8]) -> Result<UniversalRecipe, String> {
    parse_with_options(input, false)
}
pub fn parse_with_options(input: &[u8], canonical: bool) -> Result<UniversalRecipe, String> {
    packet(input, canonical, None)
}

// Additional global attributes needed before ordinary WB and blend defaults.
pub(crate) fn predictor(input: &[u8]) -> Result<(UniversalRecipe, [i32; 7]), String> {
    let mut extra = [0; 7];
    Ok((packet(input, false, Some(&mut extra))?, extra))
}
fn packet(
    input: &[u8],
    canonical: bool,
    extra: Option<&mut [i32; 7]>,
) -> Result<UniversalRecipe, String> {
    let xml = std::str::from_utf8(input).map_err(|e| e.to_string())?;
    if !xml.contains('<') || !xml.contains('>') {
        return Err("parse xmp: invalid XML: no XML tags found".into());
    }
    for (ns, label) in [
        (META, META),
        (
            CRS,
            "camera-raw-settings (Adobe Lightroom CC namespace required)",
        ),
        (RDF, "rdf:RDF"),
    ] {
        if !xml.contains(ns) {
            return Err(format!("parse xmp: missing required namespace: {label}"));
        }
    }
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if !root.has_tag_name("xmpmeta") {
        return Err("missing xmpmeta".into());
    }
    let desc = child(root, "RDF")
        .and_then(|rdf| child(rdf, "Description"))
        .ok_or("missing rdf:Description")?;
    // encoding/xml matches attributes by local name, including legacy unprefixed fields.
    let attr = |key: &str| {
        desc.attributes()
            .find(|a| a.name() == key)
            .map_or("", |a| a.value())
    };
    let integer = |key: &str, value: &str| {
        match value {
        "" => Ok(0),
        s => s.parse::<i32>().map_err(|_| format!("parse xmp ({key}): invalid value {s:?}: strconv.Atoi: parsing {s:?}: invalid syntax")),
    }
    };
    let int = |key: &str| integer(key, attr(key));
    let predictor = extra.is_some();
    if predictor
        && (!root.has_tag_name((META, "xmpmeta"))
            || !desc.has_tag_name((RDF, "Description"))
            || !desc.parent().is_some_and(|n| {
                n.has_tag_name((RDF, "RDF"))
                    && n.children()
                        .filter(|c| c.has_tag_name((RDF, "Description")))
                        .count()
                        == 1
            })
            || root
                .children()
                .filter(|c| c.has_tag_name((RDF, "RDF")))
                .count()
                != 1)
    {
        return Err("reverse model requires one global RDF Description".into());
    }
    let float = |key: &str| {
        match attr(key) {
        "" => Ok(0.),
        s => s.parse::<f64>().map_err(|_| format!("parse xmp ({key}): invalid value {s:?}: strconv.ParseFloat: parsing {s:?}: invalid syntax")),
    }
    };
    let name = child(desc, "Name")
        .and_then(|n| child(n, "Alt"))
        .and_then(|alt| alt.children().rfind(|li| li.has_tag_name("li")))
        .and_then(|n| n.text())
        .map(str::trim)
        .filter(|n| !n.is_empty())
        // Lightroom nests the name in rdf:Alt; Recipe's generator writes an attribute.
        .map(str::to_owned)
        // Tabs and line breaks fold to spaces, matching Go for literal and escaped forms.
        .unwrap_or_else(|| {
            desc.attribute((CRS, "Name"))
                .unwrap_or("")
                .replace(['\t', '\n', '\r'], " ")
                .trim()
                .to_owned()
        });
    let mut r = UniversalRecipe {
        source_format: "xmp".into(),
        name,
        description: desc
            .children()
            .find(|n| n.has_tag_name((CRS, "Description")))
            .and_then(|n| child(n, "Alt"))
            .and_then(|alt| alt.children().rfind(|li| li.has_tag_name("li")))
            .and_then(|n| n.text())
            .unwrap_or_default()
            .to_owned(),
        exposure: float("Exposure2012")?,
        sharpness_radius: float("SharpenRadius")?,
        contrast: int("Contrast2012")?,
        highlights: int("Highlights2012")?,
        shadows: int("Shadows2012")?,
        whites: int("Whites2012")?,
        blacks: int("Blacks2012")?,
        saturation: int("Saturation")?,
        vibrance: int("Vibrance")?,
        clarity: int("Clarity2012")?,
        sharpness: int("Sharpness")?,
        tint: int("Tint")?,
        tone_curve_shadows: int("ParametricShadows")?,
        tone_curve_darks: int("ParametricDarks")?,
        tone_curve_lights: int("ParametricLights")?,
        tone_curve_highlights: int("ParametricHighlights")?,
        tone_curve_shadow_split: int("ParametricShadowSplit")?,
        tone_curve_midtone_split: int("ParametricMidtoneSplit")?,
        tone_curve_highlight_split: int("ParametricHighlightSplit")?,
        grain_amount: int("GrainAmount")?,
        grain_size: int("GrainSize")?,
        grain_roughness: int("GrainFrequency")?,
        split_shadow_hue: int("SplitToningShadowHue")?,
        split_shadow_saturation: int("SplitToningShadowSaturation")?,
        split_highlight_hue: int("SplitToningHighlightHue")?,
        split_highlight_saturation: int("SplitToningHighlightSaturation")?,
        split_balance: int("SplitToningBalance")?,
        texture: int("Texture")?,
        dehaze: int("Dehaze")?,
        incremental_tint: int("IncrementalTint")?,
        incremental_temperature: int("IncrementalTemperature")?,
        sharpness_detail: int("SharpenDetail")?,
        sharpness_masking: int("SharpenEdgeMasking")?,
        vignette_amount: int("PostCropVignetteAmount")?,
        vignette_midpoint: int("PostCropVignetteMidpoint")?,
        vignette_feather: int("PostCropVignetteFeather")?,
        vignette_roundness: int("PostCropVignetteRoundness")?,
        camera_profile_name: attr("CameraProfile").into(),
        camera_profile: CameraProfile {
            red_hue: int("RedHue")?,
            red_saturation: int("RedSaturation")?,
            green_hue: int("GreenHue")?,
            green_saturation: int("GreenSaturation")?,
            blue_hue: int("BlueHue")?,
            blue_saturation: int("BlueSaturation")?,
        },
        point_curve: curve(desc, "ToneCurvePV2012")?,
        point_curve_red: curve(desc, "ToneCurvePV2012Red")?,
        point_curve_green: curve(desc, "ToneCurvePV2012Green")?,
        point_curve_blue: curve(desc, "ToneCurvePV2012Blue")?,
        ..Default::default()
    };
    int("ShadowTint")?;
    let temp = int("Temperature")?;
    if !attr("IncrementalTemperature").is_empty() || !attr("IncrementalTint").is_empty() {
        r.tint = r.incremental_tint;
    } else if temp != 0 {
        r.temperature = Some(temp)
    }
    for (name, c) in COLORS.into_iter().zip(r.colors_mut()) {
        let value = |kind: &str| {
            let key = format!("{kind}Adjustment{name}");
            let source = if attr(&key).is_empty() {
                format!("{kind}{name}")
            } else {
                key
            };
            integer(&format!("{name}{kind}"), attr(&source))
        };
        *c = ColorAdjustment {
            hue: value("Hue")?,
            saturation: value("Saturation")?,
            luminance: value("Luminance")?,
        };
    }
    if [
        "ColorGradeBlending",
        "ColorGradeHighlightHue",
        "ColorGradeHighlightSat",
        "ColorGradeHighlightLum",
        "ColorGradeShadowHue",
        "ColorGradeShadowSat",
        "ColorGradeShadowLum",
        "ColorGradeMidtoneHue",
        "ColorGradeMidtoneSat",
        "ColorGradeMidtoneLum",
        "ColorGradeGlobalHue",
        "ColorGradeGlobalSat",
        "ColorGradeGlobalLum",
    ]
    .into_iter()
    .any(|key| !attr(key).is_empty())
    {
        let zone = |name: &str| -> Result<ColorGradingZone, String> {
            Ok(ColorGradingZone {
                hue: int(&format!("ColorGrade{name}Hue"))?,
                chroma: int(&format!("ColorGrade{name}Sat"))?,
                brightness: int(&format!("ColorGrade{name}Lum"))?,
            })
        };
        r.color_grading = Some(ColorGrading {
            highlights: zone("Highlight")?,
            midtone: zone("Midtone")?,
            shadows: zone("Shadow")?,
            blending: int("ColorGradeBlending")?,
            balance: 0,
        });
    }
    if !attr("CurveRefineSaturation").is_empty() {
        let value = int("CurveRefineSaturation")?;
        if !(0..=100).contains(&value) {
            return Err(format!(
                "validate xmp (CurveRefineSaturation): value {value} out of range [0, 100]"
            ));
        }
        r.xmp_point_curve_refine_saturation = Some(value)
    }
    if canonical {
        if !root.has_tag_name((META, "xmpmeta"))
            || !desc.has_tag_name((RDF, "Description"))
            || !desc.parent().is_some_and(|n| n.has_tag_name((RDF, "RDF")))
            || doc
                .descendants()
                .filter(|n| n.has_tag_name("Description"))
                .count()
                != 1
        {
            return Err("parse xmp (rdf:Description): explicit canonical grading requires one RDF Description inside the XMP metadata/RDF container".into());
        }
        // Match Go's first conflict when both wheels disagree.
        for (field, alias) in [
            ("SplitToningHighlightHue", "ColorGradeHighlightHue"),
            ("SplitToningHighlightSaturation", "ColorGradeHighlightSat"),
            ("SplitToningShadowHue", "ColorGradeShadowHue"),
            ("SplitToningShadowSaturation", "ColorGradeShadowSat"),
        ] {
            for a in desc
                .attributes()
                .filter(|a| a.name() == field || a.name() == alias)
            {
                if a.namespace() != Some(CRS) || a.value().is_empty() {
                    return Err("invalid grading attribute".into());
                }
            }
            if attr(field).is_empty() {
                return Err(format!(
                    "parse xmp ({field}): explicit canonical grading import requires all four highlight/shadow hue and saturation attributes"
                ));
            }
            if !attr(alias).is_empty() {
                let (value, other) = (int(field)?, int(alias)?);
                if value != other {
                    return Err(format!(
                        "parse xmp ({field}): canonical value {value} conflicts with {alias} value {other}"
                    ));
                }
            }
        }
        if desc.attributes().any(|a| {
            a.name() == "SplitToningBalance" && (a.namespace() != Some(CRS) || a.value().is_empty())
        }) {
            return Err("invalid grading attribute".into());
        }
    }
    validate(&r)?;
    if predictor || canonical {
        let bounded = |key: &str, lo, hi| {
            let n = if key == "VignetteAmount" {
                integer(key, desc.attribute((CRS, key)).unwrap_or_default())?
            } else {
                int(key)?
            };
            if !(lo..=hi).contains(&n) {
                return Err(format!("invalid {key}"));
            }
            Ok(n)
        };
        let global = [
            bounded("ColorGradeGlobalHue", 0, 360)?,
            bounded("ColorGradeGlobalSat", 0, 100)?,
            bounded("ColorGradeGlobalLum", -100, 100)?,
        ];
        if let Some(extra) = extra {
            // Check raw wheels before SplitToning can override an alias.
            let g = r.color_grading.unwrap_or_default();
            g.validate_for_lut()
                .map_err(|e| format!("build recipe: validation errors: [{e}]"))?;
            *extra = [
                bounded("Temperature", 0, 50000)?,
                bounded("Tint", -150, 150)?,
                bounded("VignetteAmount", -100, 100)?,
                g.blending,
                global[0],
                global[1],
                global[2],
            ];
        }
    }
    if r.color_grading.is_some()
        || [
            "SplitToningHighlightHue",
            "SplitToningHighlightSaturation",
            "SplitToningShadowHue",
            "SplitToningShadowSaturation",
            "SplitToningBalance",
        ]
        .iter()
        .any(|key| !attr(key).is_empty())
    {
        let cg = r.color_grading.get_or_insert_default();
        let fields = [
            (
                attr("SplitToningHighlightHue"),
                std::mem::take(&mut r.split_highlight_hue),
                &mut cg.highlights.hue,
            ),
            (
                attr("SplitToningHighlightSaturation"),
                std::mem::take(&mut r.split_highlight_saturation),
                &mut cg.highlights.chroma,
            ),
            (
                attr("SplitToningShadowHue"),
                std::mem::take(&mut r.split_shadow_hue),
                &mut cg.shadows.hue,
            ),
            (
                attr("SplitToningShadowSaturation"),
                std::mem::take(&mut r.split_shadow_saturation),
                &mut cg.shadows.chroma,
            ),
        ];
        // Old Recipe exports used four explicit zeros as placeholders for the
        // ColorGrade aliases. A partial set still owns each explicit zero.
        let placeholders = !canonical
            && fields
                .iter()
                .all(|(raw, value, _)| !raw.is_empty() && *value == 0);
        for (raw, value, target) in fields {
            if !placeholders && !raw.is_empty() {
                *target = value;
            }
        }
        if attr("ColorGradeBlending").is_empty() {
            cg.blending = 50;
        }
        cg.balance = std::mem::take(&mut r.split_balance);
        if canonical {
            super::check_grading(*cg, "parse")?;
        }
        r.xmp_canonical_color_grading = true;
    }
    Ok(r)
}
