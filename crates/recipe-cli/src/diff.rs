use super::{UniversalRecipe, debug, detect, read, wire};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Serialize;
use serde_json::{Value, json};
use std::{fmt::Write, io::IsTerminal, path::Path};

#[derive(Serialize)]
struct Change {
    field: &'static str,
    old_value: Value,
    new_value: Value,
    change_type: &'static str,
    significant: bool,
}
#[derive(Serialize)]
struct Report<'a> {
    file1: &'a str,
    file2: &'a str,
    changes: usize,
    significant_changes: usize,
    fields_compared: usize,
    differences: Option<&'a [Change]>,
}

fn binary(r: &UniversalRecipe) -> Value {
    if r.format_specific_binary.is_empty() {
        return Value::Null;
    }
    Value::Object(
        r.format_specific_binary
            .iter()
            .map(|(k, v)| (k.clone(), STANDARD.encode(v).into()))
            .collect(),
    )
}

// Compare in declaration order. Go's reflect-based diff sees zero values and
// retained binary data that are absent from the exported recipe JSON.
fn changes(a: &UniversalRecipe, b: &UniversalRecipe, tolerance: f64) -> Vec<Change> {
    let mut changes = vec![];
    let mut add = |field, old_value: Value, new_value: Value, pointer: bool| {
        let change_type = if pointer && old_value.is_null() {
            "added"
        } else if pointer && new_value.is_null() {
            "removed"
        } else {
            "modified"
        };
        let significant = match (old_value.as_f64(), new_value.as_f64()) {
            (Some(x), Some(y)) => {
                if old_value.is_f64() && (x - y).abs() <= tolerance {
                    return;
                }
                if x == 0. {
                    y != 0.
                } else {
                    ((y - x) / x).abs() > 0.05
                }
            }
            _ => true,
        };
        changes.push(Change {
            field,
            old_value,
            new_value,
            change_type,
            significant,
        })
    };
    macro_rules! check {
        ($key:ident,$name:literal) => {
            if a.$key != b.$key {
                add($name, json!(a.$key), json!(b.$key), false)
            }
        };
        ($key:ident,$name:literal,ptr) => {
            if a.$key != b.$key {
                add($name, json!(a.$key), json!(b.$key), true)
            }
        };
        ($key:ident,$name:literal,list) => {
            if a.$key != b.$key {
                add(
                    $name,
                    json!((!a.$key.is_empty()).then_some(&a.$key)),
                    json!((!b.$key.is_empty()).then_some(&b.$key)),
                    false,
                )
            }
        };
    }
    check!(name, "Name");
    check!(description, "Description");
    check!(source_format, "SourceFormat");
    check!(exposure, "Exposure");
    check!(contrast, "Contrast");
    check!(highlights, "Highlights");
    check!(shadows, "Shadows");
    check!(whites, "Whites");
    check!(blacks, "Blacks");
    check!(texture, "Texture");
    check!(clarity, "Clarity");
    check!(dehaze, "Dehaze");
    check!(vibrance, "Vibrance");
    check!(saturation, "Saturation");
    check!(sharpness, "Sharpness");
    check!(sharpness_radius, "SharpnessRadius");
    check!(sharpness_detail, "SharpnessDetail");
    check!(sharpness_masking, "SharpnessMasking");
    check!(mid_range_sharpening, "MidRangeSharpening");
    check!(temperature, "Temperature", ptr);
    check!(tint, "Tint");
    check!(incremental_temperature, "IncrementalTemperature");
    check!(incremental_tint, "IncrementalTint");
    check!(red, "Red");
    check!(orange, "Orange");
    check!(yellow, "Yellow");
    check!(green, "Green");
    check!(aqua, "Aqua");
    check!(blue, "Blue");
    check!(purple, "Purple");
    check!(magenta, "Magenta");
    check!(color_grading, "ColorGrading", ptr);
    check!(tone_curve_shadows, "ToneCurveShadows");
    check!(tone_curve_darks, "ToneCurveDarks");
    check!(tone_curve_lights, "ToneCurveLights");
    check!(tone_curve_highlights, "ToneCurveHighlights");
    check!(tone_curve_shadow_split, "ToneCurveShadowSplit");
    check!(tone_curve_midtone_split, "ToneCurveMidtoneSplit");
    check!(tone_curve_highlight_split, "ToneCurveHighlightSplit");
    check!(point_curve, "PointCurve", list);
    check!(point_curve_red, "PointCurveRed", list);
    check!(point_curve_green, "PointCurveGreen", list);
    check!(point_curve_blue, "PointCurveBlue", list);
    check!(
        xmp_point_curve_refine_saturation,
        "XMPPointCurveRefineSaturation",
        ptr
    );
    check!(split_shadow_hue, "SplitShadowHue");
    check!(split_shadow_saturation, "SplitShadowSaturation");
    check!(split_highlight_hue, "SplitHighlightHue");
    check!(split_highlight_saturation, "SplitHighlightSaturation");
    check!(split_balance, "SplitBalance");
    check!(camera_profile_name, "CameraProfileName");
    check!(camera_profile, "CameraProfile");
    check!(grain_amount, "GrainAmount");
    check!(grain_size, "GrainSize");
    check!(grain_roughness, "GrainRoughness");
    check!(vignette_amount, "VignetteAmount");
    check!(vignette_midpoint, "VignetteMidpoint");
    check!(vignette_roundness, "VignetteRoundness");
    check!(vignette_feather, "VignetteFeather");
    check!(np3_color_data, "NP3ColorData", list);
    check!(np3_raw_params, "NP3RawParams", list);
    check!(np3_tone_curve_raw, "NP3ToneCurveRaw", list);
    check!(metadata, "Metadata");
    if a.format_specific_binary != b.format_specific_binary {
        add("FormatSpecificBinary", binary(a), binary(b), false);
    }
    changes
}

fn tuple(value: &Value, keys: &[&str]) -> String {
    let numbers = keys
        .iter()
        .map(|k| value[k].as_i64().unwrap_or_default().to_string())
        .collect::<Vec<_>>();
    format!("{{{}}}", numbers.join(" "))
}
fn display(field: &str, v: &Value) -> String {
    match v {
        Value::String(s) => s.to_owned(),
        Value::Number(n) if n.is_f64() => format!("{:.2}", n.as_f64().unwrap()),
        Value::Array(points) => format!(
            "[{}]",
            points
                .iter()
                .map(|p| tuple(p, &["input", "output"]))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        Value::Null if field == "FormatSpecificBinary" => "map[]".into(),
        Value::Null => "[]".into(),
        Value::Object(obj) => match field {
            "FormatSpecificBinary" => {
                let pairs = obj
                    .iter()
                    .map(|(key, encoded)| {
                        let bytes = STANDARD.decode(encoded.as_str().unwrap()).unwrap();
                        let values = bytes
                            .iter()
                            .map(u8::to_string)
                            .collect::<Vec<_>>()
                            .join(" ");
                        format!("{key}:[{values}]")
                    })
                    .collect::<Vec<_>>();
                format!("map[{}]", pairs.join(" "))
            }
            "CameraProfile" => tuple(
                v,
                &[
                    "redHue",
                    "redSaturation",
                    "greenHue",
                    "greenSaturation",
                    "blueHue",
                    "blueSaturation",
                ],
            ),
            "ColorGrading" => {
                let zone = |k: &str| tuple(&v[k], &["hue", "chroma", "brightness"]);
                format!(
                    "{{{} {} {} {} {}}}",
                    zone("highlights"),
                    zone("midtone"),
                    zone("shadows"),
                    v["blending"].as_i64().unwrap_or(0),
                    v["balance"].as_i64().unwrap_or(0)
                )
            }
            _ => tuple(v, &["hue", "saturation", "luminance"]),
        },
        _ => v.to_string(),
    }
}
fn text(rows: &[Change], unified: bool, color: bool) -> String {
    if rows.is_empty() {
        return "✓ No differences found".into();
    }
    let mut out = String::new();
    let mut counts = [0; 3];
    let mut significant = 0;
    for (i, (kind, title, ansi)) in [
        ("modified", "MODIFIED", "\x1b[33m\x1b[1m"),
        ("added", "ADDED (only in file 2)", "\x1b[32m"),
        ("removed", "REMOVED (only in file 1)", "\x1b[31m"),
    ]
    .into_iter()
    .enumerate()
    {
        for c in rows.iter().filter(|c| c.change_type == kind) {
            if counts[i] == 0 {
                writeln!(out, "{title}:").unwrap()
            }
            counts[i] += 1;
            if color {
                out.push_str(ansi)
            }
            write!(out, "  {}: ", c.field).unwrap();
            if kind != "added" {
                out.push_str(&display(c.field, &c.old_value))
            }
            if kind == "modified" {
                out.push_str(" → ")
            }
            if kind != "removed" {
                out.push_str(&display(c.field, &c.new_value))
            }
            if kind == "modified" && c.significant {
                significant += 1;
                out.push_str("                  *significant")
            }
            if color {
                out.push_str("\x1b[0m")
            }
            out.push('\n')
        }
        if counts[i] > 0 {
            out.push('\n')
        }
    }
    write!(out, "Summary: {} modified", counts[0]).unwrap();
    if significant > 0 {
        write!(out, " ({significant} significant)").unwrap()
    }
    write!(out, ", {} added, {} removed", counts[1], counts[2]).unwrap();
    if unified {
        out.push_str(", 0 unchanged")
    }
    out
}

pub fn run(
    file1: &str,
    file2: &str,
    unified: bool,
    format: &str,
    tolerance: f64,
    no_color: bool,
    verbose: bool,
) -> Result<bool, String> {
    if !matches!(format, "text" | "json") {
        return Err(format!(
            "invalid format: {format:?} (must be 'text' or 'json')"
        ));
    }
    for file in [file1, file2] {
        if !Path::new(file).exists() {
            return Err(format!("file not found: {file}"));
        }
    }
    let parse = |file: &str| -> Result<UniversalRecipe, String> {
        debug(verbose, &format!("reading file={file}"));
        let f = detect(file).map_err(|e| {
            format!("unable to detect format for {file}: {e}\nSupported formats: .np3, .xmp")
        })?;
        f.parse(&read(file)?).map_err(|e|format!("failed to parse {file}: {e}\nFile may be corrupted. Try re-exporting from source application."))
    };
    let rows = changes(&parse(file1)?, &parse(file2)?, tolerance);
    if format == "json" {
        let report = Report {
            file1,
            file2,
            changes: rows.len(),
            significant_changes: rows.iter().filter(|r| r.significant).count(),
            fields_compared: rows.len(),
            differences: (!rows.is_empty()).then_some(&rows),
        };
        println!("{}", wire::json(&report, true)?);
        return Ok(true);
    }
    let color = !no_color
        && std::env::var_os("NO_COLOR").is_none_or(|s| s.is_empty())
        && std::io::stdout().is_terminal();
    println!("{}", text(&rows, unified, color));
    Ok(rows.is_empty())
}
