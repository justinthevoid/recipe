mod generate;
mod parse;
use crate::UniversalRecipe;
pub use generate::{GenerateOptions, generate, generate_with_options, simplify};
pub use parse::parse_with_options;
pub(crate) use parse::predictor;
pub use parse::{has_nikon_table, parse};
const META: &str = "adobe:ns:meta/";
const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const CRS: &str = "http://ns.adobe.com/camera-raw-settings/1.0/";

/// Write text like Go's %q. Rust's {:?} spells other escapes differently.
/// Go also escapes code points that Unicode has not assigned yet.
fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        // Control, space, format and private-use characters.
        let hidden = c.is_control()
            || c.is_whitespace() && c != ' '
            || matches!(c,
                '\u{ad}' | '\u{600}'..='\u{605}' | '\u{61c}' | '\u{6dd}' | '\u{70f}'
                | '\u{890}'..='\u{891}' | '\u{8e2}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{e000}'..='\u{f8ff}'
                | '\u{feff}' | '\u{fff0}'..='\u{fffb}' | '\u{fffe}' | '\u{ffff}'
                | '\u{110bd}' | '\u{110cd}' | '\u{13430}'..='\u{1343f}' | '\u{1bca0}'..='\u{1bca3}'
                | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e00ff}' | '\u{f0000}'..);
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\x07' => out.push_str("\\a"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x0b' => out.push_str("\\v"),
            _ if !hidden => out.push(c),
            '\0'..='\x7f' => out.push_str(&format!("\\x{:02x}", c as u32)),
            '\u{10000}'.. => out.push_str(&format!("\\U{:08x}", c as u32)),
            _ => out.push_str(&format!("\\u{:04x}", c as u32)),
        }
    }
    out + "\""
}

/// Where a tag ends, counted from its `<`. A quoted value may hold a `>`.
fn tag_end(tag: &str) -> Option<usize> {
    let mut quoted = None;
    tag.bytes().position(|b| {
        match quoted {
            Some(q) if q == b => quoted = None,
            None if matches!(b, b'"' | b'\'') => quoted = Some(b),
            None => return b == b'>',
            _ => (),
        }
        false
    })
}

/// Go words and names some of these differently when it writes a preset.
#[derive(Clone, Copy, PartialEq)]
enum Direction {
    Import,
    Export,
}

fn check_range(at: Direction, field: &str, n: i64, min: i64, max: i64) -> Result<(), String> {
    if (min..=max).contains(&n) {
        return Ok(());
    }
    if at == Direction::Export {
        return Err(format!(
            "generate xmp ({field}): value {n} out of range [{min}, {max}]"
        ));
    }
    let hi = if min < 0 {
        format!("+{max}")
    } else {
        max.to_string()
    };
    Err(format!(
        "validate xmp ({field}): value {n} out of range (expected {min} to {hi})"
    ))
}

fn validate(r: &UniversalRecipe) -> Result<(), String> {
    validate_settings(r, Direction::Export)
}

/// Check in Go's order, so that a file with several bad values gives the same error.
fn validate_settings(r: &UniversalRecipe, at: Direction) -> Result<(), String> {
    let export = at == Direction::Export;
    if !(-5.0..=5.0).contains(&r.exposure) {
        return Err(if export {
            format!(
                "generate xmp (Exposure): value {:.2} out of range [-5.0, +5.0]",
                r.exposure
            )
        } else {
            format!(
                "validate xmp (Exposure): value {:.2} out of range (expected -5.0 to +5.0)",
                r.exposure
            )
        });
    }
    let roughness = if export {
        "GrainRoughness"
    } else {
        "GrainFrequency"
    };
    for (field, n, min, max) in [
        ("Contrast", r.contrast, -100, 100),
        ("Highlights", r.highlights, -100, 100),
        ("Shadows", r.shadows, -100, 100),
        ("Whites", r.whites, -100, 100),
        ("Blacks", r.blacks, -100, 100),
        ("Saturation", r.saturation, -100, 100),
        ("Vibrance", r.vibrance, -100, 100),
        ("Clarity", r.clarity, -100, 100),
        ("Sharpness", r.sharpness, 0, 150),
        ("GrainAmount", r.grain_amount, 0, 100),
        ("GrainSize", r.grain_size, 0, 100),
        (roughness, r.grain_roughness, 0, 100),
    ] {
        check_range(at, field, n, min, max)?;
    }
    if export {
        if let Some(t) = r.temperature {
            check_range(at, "Temperature", t, 2000, 50000)?;
        }
        check_range(at, "Tint", r.tint, -150, 150)?;
    }
    for (name, c) in crate::models::COLORS.into_iter().zip(r.colors()) {
        for (key, n) in [
            ("Hue", c.hue),
            ("Saturation", c.saturation),
            ("Luminance", c.luminance),
        ] {
            if !(-100..=100).contains(&n) {
                let field = if export {
                    format!("{key}{name}")
                } else {
                    format!("{name} {key}")
                };
                check_range(at, &field, n, -100, 100)?
            }
        }
    }
    for (field, n, min, max) in [
        ("SplitShadowHue", r.split_shadow_hue, 0, 360),
        ("SplitShadowSaturation", r.split_shadow_saturation, 0, 100),
        ("SplitHighlightHue", r.split_highlight_hue, 0, 360),
        (
            "SplitHighlightSaturation",
            r.split_highlight_saturation,
            0,
            100,
        ),
        ("SplitBalance", r.split_balance, -100, 100),
    ] {
        check_range(at, field, n, min, max)?;
    }
    Ok(())
}

/// Go checks these while it builds the recipe, after any canonical grading.
fn validate_white_balance(r: &UniversalRecipe) -> Result<(), String> {
    let mut errors = vec![];
    if let Some(t) = r.temperature
        && !(2000..=50000).contains(&t)
    {
        errors.push(format!(
            "temperature value {t} is out of range (must be between 2000 and 50000 Kelvin)"
        ))
    }
    if !(-150..=150).contains(&r.tint) {
        errors.push(format!(
            "tint value {} is out of range (must be between -150 and +150)",
            r.tint
        ))
    }
    if !errors.is_empty() {
        return Err(format!(
            "build xmp: build recipe: validation errors: [{}]",
            errors.join(" ")
        ));
    }
    Ok(())
}

pub(crate) fn check_split(r: &UniversalRecipe) -> Result<(), String> {
    let cg = r
        .color_grading
        .ok_or("canonical XMP color grading requires ColorGrading")?;
    let split = [
        r.split_highlight_hue,
        r.split_highlight_saturation,
        r.split_shadow_hue,
        r.split_shadow_saturation,
    ];
    if split != [0; 4]
        && split
            != [
                cg.highlights.hue,
                cg.highlights.chroma,
                cg.shadows.hue,
                cg.shadows.chroma,
            ]
    {
        return Err(
            "canonical XMP color grading conflicts with Split Toning hue/saturation".into(),
        );
    }
    Ok(())
}
fn check_grading(cg: crate::models::ColorGrading, operation: &str) -> Result<(), String> {
    for (field, n, lo, hi) in [
        ("SplitToningHighlightHue", cg.highlights.hue, 0, 360),
        (
            "SplitToningHighlightSaturation",
            cg.highlights.chroma,
            0,
            100,
        ),
        (
            "ColorGradeHighlightLum",
            cg.highlights.brightness,
            -100,
            100,
        ),
        ("ColorGradeMidtoneHue", cg.midtone.hue, 0, 360),
        ("ColorGradeMidtoneSat", cg.midtone.chroma, 0, 100),
        ("ColorGradeMidtoneLum", cg.midtone.brightness, -100, 100),
        ("SplitToningShadowHue", cg.shadows.hue, 0, 360),
        ("SplitToningShadowSaturation", cg.shadows.chroma, 0, 100),
        ("ColorGradeShadowLum", cg.shadows.brightness, -100, 100),
        ("ColorGradeBlending", cg.blending, 0, 100),
        ("SplitToningBalance", cg.balance, -100, 100),
    ] {
        if !(lo..=hi).contains(&n) {
            return Err(format!(
                "{operation} xmp ({field}): canonical grading value {n} out of range [{lo}, {hi}]"
            ));
        }
    }
    Ok(())
}
mod preset_identity;
pub use preset_identity::{PresetIdentity, with_preset_identity};
mod enhanced_lut;
pub(crate) use enhanced_lut::generate_v5;
pub use enhanced_lut::{generate_profile_with_lut, generate_with_lut};
