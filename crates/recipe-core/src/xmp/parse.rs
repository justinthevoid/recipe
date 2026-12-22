use super::{CRS, META, RDF, check_range, validate};
use crate::models::{
    COLORS, CameraProfile, ColorAdjustment, ColorGrading, ColorGradingZone, ToneCurvePoint,
    UniversalRecipe,
};
use roxmltree::{Document, Node};
use std::{borrow::Cow, collections::BTreeMap};

/// RDF containers directly inside an element.
fn children<'a, 'b>(node: Node<'a, 'b>, name: &str) -> impl Iterator<Item = Node<'a, 'b>> {
    node.children().filter(move |n| n.has_tag_name((RDF, name)))
}

/// All text directly inside an element. A comment splits it into several nodes.
fn text(node: Node<'_, '_>) -> String {
    node.children()
        .filter(Node::is_text)
        .filter_map(|n| n.text())
        .collect()
}

/// The x-default text of a language list. Without one, keep the last entry.
fn preferred_text(alt: Node<'_, '_>) -> String {
    let default = children(alt, "li")
        .filter(|li| {
            li.attribute(("http://www.w3.org/XML/1998/namespace", "lang"))
                .is_some_and(|lang| lang.eq_ignore_ascii_case("x-default"))
        })
        .map(text)
        .find(|text| !text.trim().is_empty());
    default.unwrap_or_else(|| children(alt, "li").last().map(text).unwrap_or_default())
}

/// Camera Raw settings merged from every rdf:Description. RDF lets a setting be
/// an attribute or an element, under any prefix bound to the Camera Raw
/// namespace. The last value of a setting wins.
#[derive(Default)]
struct Settings<'a, 'b> {
    values: BTreeMap<&'a str, Cow<'a, str>>,
    curves: BTreeMap<&'a str, Node<'a, 'b>>,
    name: String,
    description: String,
}
impl<'a, 'b: 'a> Settings<'a, 'b> {
    fn add(&mut self, desc: Node<'a, 'b>) {
        for a in desc.attributes().filter(|a| a.namespace() == Some(CRS)) {
            match a.name() {
                "Name" | "Description" => self.set_text(a.name(), fold(a.value())),
                name => {
                    self.values.insert(name, a.value().into());
                }
            }
        }
        for n in desc.children() {
            let tag = n.tag_name();
            if tag.namespace() != Some(CRS) {
                continue;
            }
            let name = tag.name();
            if name.starts_with("ToneCurvePV2012") {
                if let Some(seq) = children(n, "Seq").last() {
                    self.curves.insert(name, seq);
                }
            } else if matches!(name, "Name" | "Description") {
                let value = match children(n, "Alt").last() {
                    Some(alt) => preferred_text(alt),
                    None if name == "Name" => fold(&text(n)),
                    None => text(n).trim().to_owned(),
                };
                self.set_text(name, value);
            } else {
                self.values.insert(name, text(n).trim().to_owned().into());
            }
        }
    }
    fn get(&self, key: &str) -> &str {
        self.values.get(key).map_or("", |v| v)
    }
    /// An empty name or description does not replace an earlier one.
    fn set_text(&mut self, field: &str, value: String) {
        if value.trim().is_empty() {
            return;
        }
        if field == "Name" {
            self.name = value.trim().to_owned();
        } else {
            self.description = value;
        }
    }
}

/// Fold tabs and line breaks to spaces, matching Go for literal and escaped forms.
fn fold(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ").trim().to_owned()
}

fn curve(settings: &Settings<'_, '_>, name: &str) -> Result<Vec<ToneCurvePoint>, String> {
    let Some(seq) = settings.curves.get(name) else {
        return Ok(vec![]);
    };
    children(*seq, "li")
        .enumerate()
        .map(|(i,li)| {
            let text=text(li);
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

/// Explicit canonical grading accepts one nonempty value per setting, as an
/// attribute or an element in the Camera Raw namespace.
fn check_owner(desc: Node<'_, '_>, name: &str) -> Result<(), String> {
    let attributes = desc.attributes().filter(|a| a.name() == name);
    let mut valid = attributes
        .map(|a| a.namespace() == Some(CRS) && !a.value().is_empty())
        .chain(
            desc.children()
                .filter(|n| n.has_tag_name((CRS, name)))
                .map(|n| !text(n).trim().is_empty()),
        );
    if valid.next().unwrap_or(true) && valid.next().is_none() {
        return Ok(());
    }
    Err("invalid grading attribute".into())
}

/// Parse Lightroom CRS settings and PV2012 sequences from an XMP packet.
pub fn parse(input: &[u8]) -> Result<UniversalRecipe, String> {
    parse_with_options(input, false)
}
pub fn parse_with_options(input: &[u8], canonical: bool) -> Result<UniversalRecipe, String> {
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
    let mut desc = None;
    let mut settings = Settings::default();
    for block in children(root, "RDF").flat_map(|rdf| children(rdf, "Description")) {
        settings.add(block);
        desc = Some(block);
    }
    let desc = desc.ok_or("parse xmp: missing rdf:Description")?;
    let attr = |key: &str| settings.get(key);
    let integer = |key: &str, value: &str| {
        match value {
        "" => Ok(0),
        s => s.parse::<i32>().map_err(|_| format!("parse xmp ({key}): invalid value {s:?}: strconv.Atoi: parsing {s:?}: invalid syntax")),
    }
    };
    let int = |key: &str| integer(key, attr(key));
    let float = |key: &str| match attr(key) {
        "" => Ok(0.),
        s => match s.parse::<f64>() {
            Ok(n) if n.is_finite() => Ok(n),
            Ok(_) => Err(format!(
                "parse xmp ({key}): invalid value {s:?}: not a finite number"
            )),
            Err(_) => Err(format!(
                "parse xmp ({key}): invalid value {s:?}: strconv.ParseFloat: parsing {s:?}: invalid syntax"
            )),
        },
    };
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
        for field in [
            "SplitToningHighlightHue",
            "ColorGradeHighlightHue",
            "SplitToningHighlightSaturation",
            "ColorGradeHighlightSat",
            "SplitToningShadowHue",
            "ColorGradeShadowHue",
            "SplitToningShadowSaturation",
            "ColorGradeShadowSat",
            "SplitToningBalance",
        ] {
            check_owner(desc, field)?;
        }
    }
    let mut r = UniversalRecipe {
        source_format: "xmp".into(),
        name: settings.name.clone(),
        description: settings.description.clone(),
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
        point_curve: curve(&settings, "ToneCurvePV2012")?,
        point_curve_red: curve(&settings, "ToneCurvePV2012Red")?,
        point_curve_green: curve(&settings, "ToneCurvePV2012Green")?,
        point_curve_blue: curve(&settings, "ToneCurvePV2012Blue")?,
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
    validate(&r)?;
    let midtone_hue = r.color_grading.map_or(0, |cg| cg.midtone.hue);
    for (field, n, min, max) in [
        ("Texture", r.texture, -100, 100),
        ("PostCropVignetteAmount", r.vignette_amount, -100, 100),
        ("PostCropVignetteMidpoint", r.vignette_midpoint, 0, 100),
        ("PostCropVignetteFeather", r.vignette_feather, 0, 100),
        ("PostCropVignetteRoundness", r.vignette_roundness, -100, 100),
        ("ColorGradeMidtoneHue", midtone_hue, 0, 360),
    ] {
        check_range(field, n, min, max)?;
    }
    if canonical {
        // Match Go's first conflict when both wheels disagree.
        for (field, alias) in [
            ("SplitToningHighlightHue", "ColorGradeHighlightHue"),
            ("SplitToningHighlightSaturation", "ColorGradeHighlightSat"),
            ("SplitToningShadowHue", "ColorGradeShadowHue"),
            ("SplitToningShadowSaturation", "ColorGradeShadowSat"),
        ] {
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
            super::check_grading(*cg)?;
        }
        r.xmp_canonical_color_grading = true;
    }
    Ok(r)
}
