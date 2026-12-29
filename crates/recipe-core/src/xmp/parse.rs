use super::{CRS, Direction, META, RDF, quote, tag_end};
use crate::models::{
    CameraProfile, ColorAdjustment, ColorGrading, ColorGradingZone, ToneCurvePoint, UniversalRecipe,
};
use roxmltree::{Document, Node};
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashSet},
};

/// RDF containers directly inside an element.
fn children<'a, 'b>(node: Node<'a, 'b>, name: &str) -> impl Iterator<Item = Node<'a, 'b>> {
    node.children().filter(move |n| n.has_tag_name((RDF, name)))
}

/// The element that holds the value of a property, or the value itself when it is
/// an attribute. RDF can add notes to a value, which then moves into a single
/// rdf:value beside them.
fn unqualified<'a, 'b: 'a>(node: Node<'a, 'b>) -> Result<Node<'a, 'b>, &'a str> {
    let blank = |n: Node<'_, '_>| own_text(n).trim().is_empty();
    let mut inside = node.children().filter(Node::is_element);
    let holder = match (
        node.attribute((RDF, "parseType")).unwrap_or_default(),
        inside.next(),
        inside.next(),
    ) {
        ("Resource", ..) | ("", None, _) => node,
        ("", Some(only), None) if only.has_tag_name((RDF, "Description")) => only,
        _ => return Ok(node),
    };
    if !blank(node) || !blank(holder) {
        return Ok(node);
    }
    let mut elements = children(holder, "value");
    match (
        holder.attribute((RDF, "value")),
        elements.next(),
        elements.next(),
    ) {
        (Some(value), None, None) => Err(value),
        (None, Some(value), None) => unqualified(value),
        _ => Ok(node),
    }
}

/// The text of a property.
fn text(node: Node<'_, '_>) -> String {
    unqualified(node).map_or_else(str::to_owned, own_text)
}

/// The last RDF container of one kind that a property holds.
fn container<'a, 'b: 'a>(node: Node<'a, 'b>, name: &str) -> Option<Node<'a, 'b>> {
    children(unqualified(node).ok()?, name).last()
}

/// All text directly inside an element. A comment splits it into several nodes.
fn own_text(node: Node<'_, '_>) -> String {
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
                if let Some(seq) = container(n, "Seq") {
                    self.curves.insert(name, seq);
                }
            } else if matches!(name, "Name" | "Description") {
                let value = match container(n, "Alt") {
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
                let n=atoi(s).map_err(|e|format!("{prefix}invalid tone curve {kind} value at index {i}: {e}"))?;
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

/// Explicit canonical grading accepts one preset description, and one plain,
/// nonempty value per setting, as an attribute or an element.
fn check_canonical(doc: &Document<'_>) -> Result<(), String> {
    let mut descriptions = doc.descendants().filter(|n| n.has_tag_name("Description"));
    let owner = match (descriptions.next(), descriptions.next()) {
        (Some(only), None) => {
            let rdf = only.parent().filter(|p| p.has_tag_name((RDF, "RDF")));
            let root = rdf.and_then(|rdf| rdf.parent());
            (only.has_tag_name((RDF, "Description"))
                && root == Some(doc.root_element())
                && doc.root_element().has_tag_name((META, "xmpmeta")))
            .then_some(only)
        }
        _ => None,
    }
    .ok_or("parse xmp (rdf:Description): explicit canonical grading requires one RDF Description inside the XMP metadata/RDF container")?;
    let attributes = owner.attributes().map(|a| {
        let valid = a.namespace() == Some(CRS) && !a.value().is_empty();
        (a.name(), valid)
    });
    let elements = owner
        .children()
        .filter(|n| n.tag_name().namespace() == Some(CRS))
        .map(|n| {
            let plain = !n.children().any(|child| child.is_element());
            (n.tag_name().name(), plain && !text(n).trim().is_empty())
        });
    let mut seen = vec![];
    for (name, valid) in attributes.chain(elements) {
        if !CANONICAL.contains(&name) {
            continue;
        }
        if !valid || seen.contains(&name) {
            return Err(format!(
                "parse xmp ({name}): canonical grading attributes must be nonempty, unique and in the Camera Raw namespace"
            ));
        }
        seen.push(name);
    }
    Ok(())
}
const CANONICAL: [&str; 9] = [
    "SplitToningHighlightHue",
    "ColorGradeHighlightHue",
    "SplitToningHighlightSaturation",
    "ColorGradeHighlightSat",
    "SplitToningShadowHue",
    "ColorGradeShadowHue",
    "SplitToningShadowSaturation",
    "ColorGradeShadowSat",
    "SplitToningBalance",
];

/// Resources that properties point at or describe.
fn described<'a>(rdf: impl Iterator<Item = Node<'a, 'a>>) -> HashSet<String> {
    rdf.flat_map(|rdf| rdf.children())
        .flat_map(|top| top.children())
        .flat_map(|property| property.descendants())
        .flat_map(|n| n.attributes())
        .filter(|a| a.namespace() == Some(RDF))
        .filter_map(|a| match a.name() {
            "resource" | "about" => Some(a.value().to_owned()),
            "ID" => Some(format!("#{}", a.value())),
            "nodeID" => Some(format!("_:{}", a.value())),
            _ => None,
        })
        .collect()
}

/// Whether a block holds the value of some property, such as the settings
/// inside a look, and not the preset's own settings. An empty rdf:about is the
/// file itself.
fn is_shared(block: Node<'_, '_>, described: &HashSet<String>) -> bool {
    let names = [("about", ""), ("ID", "#"), ("nodeID", "_:")];
    names.into_iter().any(|(kind, prefix)| {
        let id = block
            .attribute((RDF, kind))
            .map(|id| format!("{prefix}{id}"));
        id.is_some_and(|id| !id.is_empty() && described.contains(&id))
    })
}

/// No writer comes near this. Some of the code here and in Go is recursive.
const MAX_DEPTH: i64 = 256;

/// Checked before parsing, like Go, so that missing end tags do not matter.
fn nested_too_deeply(xml: &str) -> bool {
    let mut depth = 0;
    let mut rest = xml;
    while let Some(start) = rest.find('<') {
        rest = &rest[start..];
        let skipped = [("<!--", "-->"), ("<![CDATA[", "]]>"), ("<?", "?>")]
            .into_iter()
            .find(|(open, _)| rest.starts_with(open));
        let end = if let Some((open, close)) = skipped {
            rest[open.len()..]
                .find(close)
                .map(|at| open.len() + at + close.len())
        } else if rest.starts_with("<!") {
            None // The parser refuses document types.
        } else {
            tag_end(rest).map(|at| at + 1)
        };
        // The parser reports what is wrong with an unfinished tag.
        let Some(end) = end else { return false };
        if rest.starts_with("</") {
            depth -= 1;
        } else if skipped.is_none() {
            depth += 1;
            if depth > MAX_DEPTH {
                return true;
            }
            if rest[..end].ends_with("/>") {
                depth -= 1;
            }
        }
        rest = &rest[end..];
    }
    false
}

/// Read a whole number like Go's strconv.Atoi.
fn atoi(s: &str) -> Result<i64, String> {
    use std::num::IntErrorKind::{NegOverflow, PosOverflow};
    s.parse::<i64>().map_err(|e| {
        let reason = match e.kind() {
            PosOverflow | NegOverflow => "value out of range",
            _ => "invalid syntax",
        };
        format!("strconv.Atoi: parsing {}: {reason}", quote(s))
    })
}

/// The wheels as written, or None without any wheel setting.
fn color_grading<'a>(
    attr: &impl Fn(&str) -> &'a str,
    int: &impl Fn(&str) -> Result<i64, String>,
) -> Result<Option<ColorGrading>, String> {
    let present = ["Highlight", "Midtone", "Shadow", "Global"]
        .iter()
        .flat_map(|zone| ["Hue", "Sat", "Lum"].map(|kind| format!("ColorGrade{zone}{kind}")))
        .any(|key| !attr(&key).is_empty());
    if !present && attr("ColorGradeBlending").is_empty() {
        return Ok(None);
    }
    let zone = |name: &str| -> Result<ColorGradingZone, String> {
        Ok(ColorGradingZone {
            hue: int(&format!("ColorGrade{name}Hue"))?,
            chroma: int(&format!("ColorGrade{name}Sat"))?,
            brightness: int(&format!("ColorGrade{name}Lum"))?,
        })
    };
    Ok(Some(ColorGrading {
        highlights: zone("Highlight")?,
        midtone: zone("Midtone")?,
        shadows: zone("Shadow")?,
        blending: int("ColorGradeBlending")?,
        balance: 0,
    }))
}

/// Parse Lightroom CRS settings and PV2012 sequences from an XMP packet.
pub fn parse(input: &[u8]) -> Result<UniversalRecipe, String> {
    parse_with_options(input, false)
}
pub fn parse_with_options(input: &[u8], canonical: bool) -> Result<UniversalRecipe, String> {
    packet(input, canonical, None)
}

/// Whether a preset keeps a Nikon look in a color table, as presets made from
/// an NP3 with the v5 engine do. `parse` can't read the table, so an NP3 made
/// from the other settings would lose the colors.
pub fn has_nikon_table(input: &[u8]) -> bool {
    let Ok(xml) = std::str::from_utf8(input) else {
        return false;
    };
    let (Some(start), Some(end)) = (xml.find('<'), xml.rfind('>')) else {
        return false;
    };
    let xml = xml.get(start..=end).unwrap_or(xml);
    if nested_too_deeply(xml) {
        return false;
    }
    let Ok(doc) = Document::parse(xml) else {
        return false;
    };
    let (mut table, mut nikon) = (false, false);
    let mut check = |space: Option<&str>, name: &str, value: &str| {
        let value = value.trim();
        if space == Some(CRS) && !value.is_empty() {
            table |= name == "RGBTable";
            nikon |= name == "CameraProfile" && value == "Camera Flexible Color";
        }
    };
    for node in doc.descendants().filter(Node::is_element) {
        for a in node.attributes() {
            check(a.namespace(), a.name(), a.value());
        }
        let tag = node.tag_name();
        check(tag.namespace(), tag.name(), node.text().unwrap_or(""));
    }
    table && nikon
}

/// Reads the black-and-white switch. A file without one is black and white
/// when it has a monochrome profile or a black-and-white mix, which Lightroom
/// writes only for black and white.
fn monochrome<'a>(attr: &impl Fn(&str) -> &'a str) -> bool {
    match attr("ConvertToGrayscale").trim().to_lowercase().as_str() {
        "true" | "1" => true,
        "false" | "0" => false,
        _ => {
            attr("CameraProfile").to_lowercase().contains("monochrome")
                || [
                    "GrayMixerRed",
                    "GrayMixerOrange",
                    "GrayMixerYellow",
                    "GrayMixerGreen",
                    "GrayMixerAqua",
                    "GrayMixerBlue",
                    "GrayMixerPurple",
                    "GrayMixerMagenta",
                ]
                .iter()
                .any(|k| {
                    attr(k)
                        .parse::<f64>()
                        .is_ok_and(|v| v.is_finite() && v != 0.)
                })
        }
    }
}

// Additional global settings needed before ordinary WB and blend defaults.
#[derive(Debug)]
pub(crate) struct PredictorFields {
    pub global: [i64; 7],
    pub emulator: Result<[f64; 16], String>,
}
pub(crate) fn predictor(input: &[u8]) -> Result<(UniversalRecipe, PredictorFields), String> {
    let mut fields = PredictorFields {
        global: [0; 7],
        emulator: Ok([0.; 16]),
    };
    Ok((packet(input, false, Some(&mut fields))?, fields))
}
fn packet(
    input: &[u8],
    canonical: bool,
    extra: Option<&mut PredictorFields>,
) -> Result<UniversalRecipe, String> {
    let xml = std::str::from_utf8(input).map_err(|e| e.to_string())?;
    let (Some(start), Some(end)) = (xml.find('<'), xml.rfind('>')) else {
        return Err("parse xmp: invalid XML: no XML tags found".into());
    };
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
    // Go skips a blank line or other text around the document, such as padding.
    let xml = xml.get(start..=end).unwrap_or(xml);
    if nested_too_deeply(xml) {
        return Err(format!(
            "parse xmp: elements are nested more than {MAX_DEPTH} levels deep"
        ));
    }
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    if !root.has_tag_name("xmpmeta") {
        return Err("missing xmpmeta".into());
    }
    if canonical {
        check_canonical(&doc)?;
    }
    let mut blocks = children(root, "RDF")
        .flat_map(|rdf| children(rdf, "Description"))
        .peekable();
    blocks.peek().ok_or("parse xmp: missing rdf:Description")?;
    if extra.is_some()
        && (!root.has_tag_name((META, "xmpmeta"))
            || children(root, "RDF").count() != 1
            || children(root, "RDF")
                .flat_map(|rdf| children(rdf, "Description"))
                .count()
                != 1)
    {
        return Err("reverse model requires one global RDF Description".into());
    }
    let described = described(children(root, "RDF"));
    let mut settings = Settings::default();
    for block in blocks.filter(|block| !is_shared(*block, &described)) {
        settings.add(block);
    }
    let attr = |key: &str| settings.get(key);
    let integer = |key: &str, value: &str| match value {
        "" => Ok(0),
        s => atoi(s).map_err(|e| format!("parse xmp ({key}): invalid value {}: {e}", quote(s))),
    };
    let int = |key: &str| integer(key, attr(key));
    let float = |key: &str| match attr(key) {
        "" => Ok(0.),
        s => match s.parse::<f64>() {
            Ok(n) if n.is_finite() => Ok(n),
            Ok(_) => Err(format!(
                "parse xmp ({key}): invalid value {}: not a finite number",
                quote(s)
            )),
            Err(_) => Err(format!(
                "parse xmp ({key}): invalid value {0}: strconv.ParseFloat: parsing {0}: invalid syntax",
                quote(s)
            )),
        },
    };
    let color = |name: &str| -> Result<_, String> {
        let value = |kind: &str| {
            let key = format!("{kind}Adjustment{name}");
            let source = if attr(&key).is_empty() {
                format!("{kind}{name}")
            } else {
                key
            };
            integer(&format!("{name}{kind}"), attr(&source))
        };
        Ok(ColorAdjustment {
            hue: value("Hue")?,
            saturation: value("Saturation")?,
            luminance: value("Luminance")?,
        })
    };
    let refinement = match attr("CurveRefineSaturation") {
        "" => None,
        _ => {
            let value = int("CurveRefineSaturation")?;
            if !(0..=100).contains(&value) {
                return Err(format!(
                    "validate xmp (CurveRefineSaturation): value {value} out of range [0, 100]"
                ));
            }
            Some(value)
        }
    };
    // Read in Go's order. The first bad value is the one reported.
    let mut r = UniversalRecipe {
        source_format: "xmp".into(),
        name: settings.name.clone(),
        description: settings.description.clone(),
        camera_profile_name: attr("CameraProfile").into(),
        xmp_point_curve_refine_saturation: refinement,
        exposure: float("Exposure2012")?,
        contrast: int("Contrast2012")?,
        highlights: int("Highlights2012")?,
        shadows: int("Shadows2012")?,
        whites: int("Whites2012")?,
        blacks: int("Blacks2012")?,
        saturation: int("Saturation")?,
        vibrance: int("Vibrance")?,
        monochrome: monochrome(&attr),
        clarity: int("Clarity2012")?,
        sharpness: int("Sharpness")?,
        temperature: Some(int("Temperature")?).filter(|t| *t != 0),
        tint: int("Tint")?,
        incremental_temperature: int("IncrementalTemperature")?,
        incremental_tint: int("IncrementalTint")?,
        texture: int("Texture")?,
        dehaze: int("Dehaze")?,
        sharpness_radius: float("SharpenRadius")?,
        sharpness_detail: int("SharpenDetail")?,
        sharpness_masking: int("SharpenEdgeMasking")?,
        vignette_amount: int("PostCropVignetteAmount")?,
        vignette_midpoint: int("PostCropVignetteMidpoint")?,
        vignette_feather: int("PostCropVignetteFeather")?,
        vignette_roundness: int("PostCropVignetteRoundness")?,
        grain_amount: int("GrainAmount")?,
        grain_size: int("GrainSize")?,
        grain_roughness: int("GrainFrequency")?,
        red: color("Red")?,
        orange: color("Orange")?,
        yellow: color("Yellow")?,
        green: color("Green")?,
        aqua: color("Aqua")?,
        blue: color("Blue")?,
        purple: color("Purple")?,
        magenta: color("Magenta")?,
        split_shadow_hue: int("SplitToningShadowHue")?,
        split_shadow_saturation: int("SplitToningShadowSaturation")?,
        split_highlight_hue: int("SplitToningHighlightHue")?,
        split_highlight_saturation: int("SplitToningHighlightSaturation")?,
        split_balance: int("SplitToningBalance")?,
        color_grading: color_grading(&attr, &int)?,
        tone_curve_shadows: int("ParametricShadows")?,
        tone_curve_darks: int("ParametricDarks")?,
        tone_curve_lights: int("ParametricLights")?,
        tone_curve_highlights: int("ParametricHighlights")?,
        tone_curve_shadow_split: int("ParametricShadowSplit")?,
        tone_curve_midtone_split: int("ParametricMidtoneSplit")?,
        tone_curve_highlight_split: int("ParametricHighlightSplit")?,
        point_curve: curve(&settings, "ToneCurvePV2012")?,
        point_curve_red: curve(&settings, "ToneCurvePV2012Red")?,
        point_curve_green: curve(&settings, "ToneCurvePV2012Green")?,
        point_curve_blue: curve(&settings, "ToneCurvePV2012Blue")?,
        camera_profile: CameraProfile {
            red_hue: int("RedHue")?,
            red_saturation: int("RedSaturation")?,
            green_hue: int("GreenHue")?,
            green_saturation: int("GreenSaturation")?,
            blue_hue: int("BlueHue")?,
            blue_saturation: int("BlueSaturation")?,
        },
        ..Default::default()
    };
    int("ShadowTint")?;
    if !attr("IncrementalTemperature").is_empty() || !attr("IncrementalTint").is_empty() {
        r.tint = r.incremental_tint;
        r.temperature = None;
    }
    super::validate_settings(&r, Direction::Import)?;
    let bounded = |key: &str, lo, hi| {
        let n = int(key)?;
        if !(lo..=hi).contains(&n) {
            return Err(format!("invalid {key}"));
        }
        Ok(n)
    };
    let global = || -> Result<_, String> {
        Ok([
            bounded("ColorGradeGlobalHue", 0, 360)?,
            bounded("ColorGradeGlobalSat", 0, 100)?,
            bounded("ColorGradeGlobalLum", -100, 100)?,
        ])
    };
    // Check raw wheels before SplitToning can override an alias.
    if extra.is_some()
        && let Some(g) = r.color_grading
    {
        g.validate_for_lut()
            .map_err(|e| format!("build recipe: validation errors: [{e}]"))?;
    }
    if canonical {
        global()?;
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
            super::check_grading(*cg, "parse")?;
        }
        r.xmp_canonical_color_grading = true;
    }
    super::validate_white_balance(&r)?;
    if let Some(extra) = extra {
        // Keep the original absolute WB and blending, even if defaults replaced them.
        let kelvin = bounded("Temperature", 0, 50000)?;
        let tint = bounded("Tint", -150, 150)?;
        let lens = bounded("VignetteAmount", -100, 100)?;
        let blend = int("ColorGradeBlending")?;
        let [h, s, l] = global()?;
        extra.global = [kelvin, tint, lens, blend, h, s, l];
        // V5-only settings. Preserve the v3 parser's acceptance of unknown fields.
        extra.emulator = (|| {
            let mut out = [0.; 16];
            out[..8].copy_from_slice(&[0.25, 0.5, 0.75, 0., 0., 0., 1., 0.]);
            for (i, k) in [
                "ParametricShadowSplit",
                "ParametricMidtoneSplit",
                "ParametricHighlightSplit",
                "ShadowTint",
                "LensProfileEnable",
                "ProcessVersion",
                "GrayMixerRed",
                "GrayMixerOrange",
                "GrayMixerYellow",
                "GrayMixerGreen",
                "GrayMixerAqua",
                "GrayMixerBlue",
                "GrayMixerPurple",
                "GrayMixerMagenta",
            ]
            .into_iter()
            .enumerate()
            {
                if attr(k).is_empty() {
                    continue;
                }
                let v = float(k)?;
                if !(-100.0..=100.0).contains(&v) {
                    return Err(format!("invalid {k}"));
                }
                match i {
                    0..=3 => out[i] = v / 100.,
                    4 => out[7] = v,
                    5 => {
                        out[5] = (v < 8.) as u8 as f64;
                        out[6] = (v >= 14.) as u8 as f64
                    }
                    _ => out[2 + i] = v / 100.,
                }
            }
            if let Some(raw) = settings.values.get("ConvertToGrayscale")
                && !["true", "1", "false", "0"].contains(&raw.trim().to_lowercase().as_str())
            {
                return Err("invalid ConvertToGrayscale".into());
            }
            out[4] = r.monochrome as u8 as f64;
            Ok(out)
        })();
    }
    Ok(r)
}
