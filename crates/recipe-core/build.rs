//! Compile the Go model's JSON directly into typed arrays. No runtime JSON
//! decoding, duplicated number files or hand-copied numbers in WASM.
use serde_json::Value;
use std::{env, error::Error, fmt::Write, fs, path::PathBuf};

fn literal(out: &mut String, key: &str, v: &Value) -> Result<(), Box<dyn Error>> {
    if let Some(fields) = v.as_object() {
        // The field "tone" has the type "ToneNumbers", and so on.
        write!(out, "{}{}Numbers{{", key[..1].to_uppercase(), &key[1..])?;
        for (key, v) in fields {
            write!(out, "{key}:")?;
            literal(out, key, v)?;
            out.push(',');
        }
        out.push('}');
    } else if let Some(items) = v.as_array() {
        out.push('[');
        for item in items {
            literal(out, key, item)?;
            out.push(',');
        }
        out.push(']');
    } else if key == "blender" {
        // Whole thousandths, kept in two bytes each.
        write!(out, "{}", v.as_i64().ok_or("expected whole thousandths")?)?;
    } else {
        write!(out, "{:?}", v.as_f64().ok_or("expected a number")?)?;
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let file = "../../internal/lut/v5/numbers.json";
    println!("cargo:rerun-if-changed={file}");
    let mut out = String::from("static FITTED: FittedNumbers = ");
    literal(
        &mut out,
        "fitted",
        &serde_json::from_slice(&fs::read(file)?)?,
    )?;
    out.push_str(";\n");
    fs::write(PathBuf::from(env::var("OUT_DIR")?).join("v5.rs"), out)?;
    Ok(())
}
