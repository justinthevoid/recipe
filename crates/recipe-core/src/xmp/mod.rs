mod generate;
mod parse;
use crate::UniversalRecipe;
pub use generate::{GenerateOptions, generate, generate_with_options, simplify};
pub use parse::parse;
pub use parse::parse_with_options;
pub(crate) use parse::predictor;
const META: &str = "adobe:ns:meta/";
const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const CRS: &str = "http://ns.adobe.com/camera-raw-settings/1.0/";

fn check_range(field: &str, n: i64, min: i64, max: i64) -> Result<(), String> {
    if (min..=max).contains(&n) {
        return Ok(());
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
    validate_settings(r)?;
    validate_white_balance(r)
}

fn validate_settings(r: &UniversalRecipe) -> Result<(), String> {
    if !(-5.0..=5.0).contains(&r.exposure) {
        return Err(format!(
            "validate xmp (Exposure): value {:.2} out of range (expected -5.0 to +5.0)",
            r.exposure
        ));
    }
    for (field, n) in [
        ("Contrast", r.contrast),
        ("Highlights", r.highlights),
        ("Shadows", r.shadows),
        ("Whites", r.whites),
        ("Blacks", r.blacks),
        ("Saturation", r.saturation),
        ("Vibrance", r.vibrance),
        ("Clarity", r.clarity),
    ] {
        check_range(field, n, -100, 100)?;
    }
    check_range("Sharpness", r.sharpness, 0, 150)?;
    for (name, c) in crate::models::COLORS.into_iter().zip(r.colors()) {
        for (key, n) in [
            ("Hue", c.hue),
            ("Saturation", c.saturation),
            ("Luminance", c.luminance),
        ] {
            if !(-100..=100).contains(&n) {
                check_range(&format!("{name} {key}"), n, -100, 100)?
            }
        }
    }
    for (field, n, max) in [
        ("GrainAmount", r.grain_amount, 100),
        ("GrainSize", r.grain_size, 100),
        ("GrainFrequency", r.grain_roughness, 100),
        ("SplitShadowHue", r.split_shadow_hue, 360),
        ("SplitShadowSaturation", r.split_shadow_saturation, 100),
        ("SplitHighlightHue", r.split_highlight_hue, 360),
        (
            "SplitHighlightSaturation",
            r.split_highlight_saturation,
            100,
        ),
    ] {
        check_range(field, n, 0, max)?;
    }
    check_range("SplitBalance", r.split_balance, -100, 100)?;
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
