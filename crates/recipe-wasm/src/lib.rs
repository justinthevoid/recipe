//! Browser bindings. The JS adapter supplies the Promise and readiness contract.
#![forbid(unsafe_code)]
use recipe_core::{
    ConvertOptions, Format, UniversalRecipe, convert_with_options_report, lut, np3, wire,
};
use serde_json::json;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace=console,js_name=warn)]
    fn warn(text: &str);
}

#[wasm_bindgen(js_name=detectFormat)]
pub fn detect(data: &[u8]) -> Result<String, String> {
    Format::detect(data).map(|f| f.name().into())
}

#[wasm_bindgen]
pub fn convert(
    data: &[u8],
    from: &str,
    to: &str,
    flatten: bool,
    densify: bool,
    engine: Option<String>,
) -> Result<Vec<u8>, String> {
    let engine = engine.as_deref().unwrap_or_default();
    if engine == "v3" || (engine == "v5" && to == "np3") {
        // Go validates the conversion before reporting a missing model.
        validate_card(data, from, to, flatten, densify, engine)?;
        return Err(format!(
            "reverse xmp: engine {engine} requires a reverse model"
        ));
    }
    let format = |s: &str| {
        s.parse::<Format>()
            .map_err(|e| format!("validate {s}: {e}"))
    };
    let source = if from.is_empty() {
        Format::detect(data).map_err(|e| format!("detect unknown: {e}"))?
    } else {
        format(from)?
    };
    let (out, report) = convert_with_options_report(
        data,
        source,
        format(to)?,
        ConvertOptions {
            engine,
            flatten_curves: flatten,
            densify_curves: densify,
            ..Default::default()
        },
    )?;
    if !report.is_empty() {
        warn(&report)
    }
    Ok(out)
}

#[wasm_bindgen(js_name=compiledModule)]
pub fn compiled_module() -> JsValue {
    wasm_bindgen::module()
}

#[wasm_bindgen(js_name=runBatch)]
pub fn run_batch(input: &[f64], id: usize, width: usize) -> Result<Vec<f64>, String> {
    recipe_core::reverse::evaluate(input, id, width)
}

#[wasm_bindgen]
pub struct ReverseFit(recipe_core::reverse::Conversion);

#[wasm_bindgen]
impl ReverseFit {
    pub fn advance(&mut self, reply: Vec<f64>) -> Result<Option<String>, String> {
        use recipe_core::reverse;
        Ok(self
            .0
            .advance(reply)
            .map_err(|e| format!("reverse xmp: {e}"))?
            .map(|(bytes, card)| {
                json!({"bytes":bytes,"card":card,"warnings":[reverse::WARNING]}).to_string()
            }))
    }
    pub fn request(&self) -> Vec<f64> {
        self.0.take_request()
    }
}

// Keep the original seven JS arguments in order for existing callers.
#[expect(
    clippy::too_many_arguments,
    reason = "append the optional engine without breaking convertCard callers"
)]
#[wasm_bindgen(js_name=convertCard)]
pub fn convert_card(
    data: &[u8],
    from: &str,
    to: &str,
    flatten: bool,
    densify: bool,
    model: &[u8],
    workers: usize,
    engine: Option<String>,
) -> Result<ReverseFit, String> {
    use recipe_core::reverse;
    let m = reverse::Model::load(model)?;
    let engine = engine.as_deref().unwrap_or("v3");
    validate_card(data, from, to, flatten, densify, engine)?;
    if engine != m.engine() {
        return Err(format!("reverse model does not match engine {engine}"));
    }
    Ok(ReverseFit(reverse::Conversion::new(
        m,
        data.to_vec(),
        workers,
    )))
}

fn validate_card(
    data: &[u8],
    from: &str,
    to: &str,
    flatten: bool,
    densify: bool,
    engine: &str,
) -> Result<(), String> {
    let source = if from.is_empty() {
        Format::detect(data)
            .map_err(|e| format!("detect unknown: {e}"))?
            .name()
    } else {
        from
    };
    if source != "xmp" || to != "np3" || flatten || densify {
        return Err(format!(
            "validate {to}: engine {engine} requires XMP→NP3 without other conversion options"
        ));
    }
    Ok(())
}

#[wasm_bindgen(js_name=extractFullRecipe)]
pub fn extract_full(data: &[u8], fmt: &str) -> Result<String, String> {
    let f = fmt
        .parse::<Format>()
        .map_err(|_| format!("unknown format: {fmt}"))?;
    let recipe = f.parse(data).map_err(|e| format!("parse failed: {e}"))?;
    wire::json(&recipe, false).map_err(|e| format!("JSON encode failed: {e}"))
}

#[wasm_bindgen(js_name=extractParameters)]
pub fn parameters(data: &[u8], fmt: &str) -> Result<String, String> {
    let f = fmt
        .parse::<Format>()
        .map_err(|_| format!("unknown format: {fmt} (expected np3 or xmp)"))?;
    let r = f.parse(data).map_err(|e| {
        format!(
            "parameter extraction failed: parse {}: {e}",
            fmt.to_uppercase()
        )
    })?;
    let mut p = json!({
        "Vibrance": r.vibrance, "Saturation": r.saturation,
        "Sharpness": r.sharpness, "Temperature": r.temperature, "Tint": r.tint,
    });
    let suffix = if f == Format::Xmp {
        p["Dehaze"] = r.dehaze.into();
        p["Texture"] = r.texture.into();
        "2012"
    } else {
        if !r.name.is_empty() {
            p["Name"] = r.name.into()
        }
        ""
    };
    p[format!("Exposure{suffix}")] = r.exposure.into();
    for (key, n) in [
        ("Contrast", r.contrast),
        ("Highlights", r.highlights),
        ("Shadows", r.shadows),
        ("Whites", r.whites),
        ("Blacks", r.blacks),
        ("Clarity", r.clarity),
    ] {
        p[format!("{key}{suffix}")] = n.into()
    }
    // CLI builds may enable serde_json's preserve_order feature. Go sorts map keys.
    p.sort_all_objects();
    wire::json(&p, false).map_err(|e| format!("JSON encoding failed: {e}"))
}

/// Report what a preset sets, without converting it. See docs/preset-inspection.md.
#[wasm_bindgen]
pub fn inspect(data: &[u8], fmt: &str) -> Result<String, String> {
    recipe_core::inspect::inspect(data, fmt)
}

// Translate common serde diagnostics into encoding/json's rejection strings.
fn json_kind(value: &serde_json::Value) -> &'static str {
    use serde_json::Value::*;
    match value {
        String(_) => "string",
        Bool(_) => "bool",
        Array(_) => "array",
        Object(_) => "object",
        Number(_) => "number",
        Null => "null",
    }
}

fn type_error(value: &serde_json::Value) -> Option<String> {
    let Some(obj) = value.as_object() else {
        let kind = json_kind(value);
        return Some(format!(
            "json: cannot unmarshal {kind} into Go value of type models.UniversalRecipe"
        ));
    };
    for (key, value) in obj {
        let Err(err) = serde_json::from_value::<UniversalRecipe>(json!({key:value})) else {
            continue;
        };
        let detail = err.to_string();
        let types = [
            ("expected i64", "int"),
            ("expected f64", "float64"),
            ("expected a string", "string"),
            ("expected a boolean", "bool"),
        ];
        let (_, ty) = types.iter().find(|(needle, _)| detail.contains(needle))?;
        let kind = json_kind(value);
        return Some(format!(
            "json: cannot unmarshal {kind} into Go struct field UniversalRecipe.{key} of type {ty}"
        ));
    }
    None
}

fn syntax_error(s: &str, e: serde_json::Error) -> String {
    if e.is_eof() {
        return "unexpected end of JSON input".into();
    }
    let line = s
        .lines()
        .nth(e.line().saturating_sub(1))
        .unwrap_or_default();
    let idx = e.column().saturating_sub(1);
    let ch = line.as_bytes().get(idx).copied().unwrap_or(b'?') as char;
    let message = e.to_string();
    if message.starts_with("expected ident") {
        let before = line.get(..idx).unwrap_or_default();
        for word in ["true", "false", "null"] {
            for n in 1..word.len() {
                if before.ends_with(&word[..n]) {
                    let expected = word.as_bytes()[n] as char;
                    return format!(
                        "invalid character '{ch}' in literal {word} (expecting '{expected}')"
                    );
                }
            }
        }
    }
    let why = if message.starts_with("key must be a string") {
        "looking for beginning of object key string"
    } else if message.starts_with("expected value") || message.starts_with("expected ident") {
        "looking for beginning of value"
    } else {
        return message;
    };
    format!("invalid character '{ch}' {why}")
}

/// Go leaves a null field at its zero value, at any depth.
fn drop_nulls(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(fields) => {
            fields.retain(|_, v| !v.is_null());
            fields.values_mut().for_each(drop_nulls)
        }
        serde_json::Value::Array(items) => {
            for item in items {
                if item.is_null() {
                    *item = json!({})
                } else {
                    drop_nulls(item)
                }
            }
        }
        _ => {}
    }
}

fn decode(s: &str) -> Result<UniversalRecipe, String> {
    if s.trim() == "null" {
        return Ok(Default::default());
    }
    // Serde permits struct sequences. Go accepts only an object or null.
    let decoded = serde_json::from_str::<UniversalRecipe>(s);
    if !s.trim_start().starts_with('[')
        && let Ok(recipe) = decoded
    {
        return Ok(recipe);
    }
    let detail = match serde_json::from_str::<serde_json::Value>(s) {
        Ok(mut value) => {
            if let Some(obj) = value.as_object_mut() {
                obj.retain(|_, v| !v.is_null());
                // The free-form maps keep their nulls.
                for (key, v) in obj.iter_mut() {
                    if key != "metadata" && !key.starts_with("np3") {
                        drop_nulls(v)
                    }
                }
                if let Ok(recipe) = serde_json::from_value(value.clone()) {
                    return Ok(recipe);
                }
            }
            type_error(&value).unwrap_or_else(|| decoded.unwrap_err().to_string())
        }
        Err(e) => syntax_error(s, e),
    };
    Err(format!("JSON decode failed: {detail}"))
}

#[wasm_bindgen]
pub fn generate(s: &str) -> Result<Vec<u8>, String> {
    np3::generate(&decode(s)?).map_err(|e| format!("NP3 generation failed: {e}"))
}
#[wasm_bindgen(js_name=generateV5)]
pub fn generate_v5(s: &str) -> Result<Vec<u8>, String> {
    recipe_core::generate_v5(&decode(s)?)
}

#[wasm_bindgen(js_name=generateV5FromCanonicalXMP)]
pub fn generate_v5_from_canonical_xmp(input: &[u8]) -> Result<Vec<u8>, String> {
    recipe_core::generate_v5_from_canonical_xmp(input)
}

#[wasm_bindgen(js_name=generateLUT)]
pub fn generate_lut(s: &str, size: i32) -> Result<Vec<u8>, String> {
    let recipe = decode(s)?;
    lut::preview(&recipe, size as usize).map_err(|_| {
        format!("LUT generation failed: LUT size must be between 2 and 65, got {size}")
    })
}
#[wasm_bindgen(js_name=getVersion)]
pub fn version() -> String {
    "1.0.0-wasm".into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use recipe_core::models::ToneCurvePoint;

    #[test]
    fn nulls_are_zero_values_at_any_depth() {
        let r = decode(
            r#"{"contrast":null,"red":{"hue":null,"saturation":5},"blue":null,
            "colorGrading":{"highlights":null,"midtone":{"hue":9,"chroma":null},"blending":null,"balance":4},
            "pointCurve":[{"input":null,"output":3},null,{"input":255,"output":255}],
            "metadata":{"a":{"b":null}}}"#,
        )
        .unwrap();
        let grade = r.color_grading.unwrap();
        assert_eq!((r.contrast, r.red.hue, r.red.saturation), (0, 0, 5));
        assert_eq!((grade.midtone.hue, grade.midtone.chroma), (9, 0));
        assert_eq!((grade.blending, grade.balance), (0, 4));
        let point = |input, output| ToneCurvePoint { input, output };
        assert_eq!(r.point_curve, [point(0, 3), point(0, 0), point(255, 255)]);
        assert_eq!(json!(r.metadata), json!({"a":{"b":null}}));
    }

    #[test]
    fn nulls_do_not_hide_wrong_types() {
        assert_eq!(decode(" null ").unwrap(), UniversalRecipe::default());
        for bad in [
            r#"{"red":{"hue":"a","saturation":null}}"#,
            r#"{"red":{"hue":null},"contrast":"x"}"#,
            r#"{"red":[null]}"#,
            r#"{"pointCurve":{"input":null}}"#,
            r#"{"red":{"hue":null}"#,
        ] {
            let e = decode(bad).unwrap_err();
            assert!(e.starts_with("JSON decode failed: "), "{e}");
        }
    }
}
