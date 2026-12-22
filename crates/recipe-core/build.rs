//! Compile the Go model's JSON directly into typed arrays. No runtime JSON
//! decoding, duplicated weight files or hand-copied coefficients in WASM.
use serde_json::Value;
use std::{env, error::Error, fmt::Write, fs, path::PathBuf};

fn array(out: &mut String, v: &Value, integer: bool) -> Result<(), Box<dyn Error>> {
    if let Some(items) = v.as_array() {
        out.push('[');
        for item in items {
            array(out, item, integer)?;
            out.push(',');
        }
        out.push(']');
    } else if integer {
        write!(out, "{}", v.as_i64().ok_or("expected integer control")?)?;
    } else {
        write!(
            out,
            "{:?}",
            v.as_f64().ok_or("expected numeric coefficient")?
        )?;
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut out = String::new();
    let mut common = std::collections::BTreeSet::new();
    for name in ["reference", "current", "controls"] {
        let file = format!("../../internal/lut/v5/{name}.json");
        println!("cargo:rerun-if-changed={file}");
        let fields: std::collections::BTreeMap<String, Value> =
            serde_json::from_slice(&fs::read(file)?)?;
        let ty = if name == "controls" {
            "Controls"
        } else {
            "Fit"
        };
        write!(out, "static {}: {ty} = {ty} {{", name.to_uppercase())?;
        let mut local = String::new();
        for (key, v) in fields {
            // The older reference has exactly the fields common to both fits.
            if name == "reference" {
                common.insert(key.clone());
            }
            let target = if name == "current" && !common.contains(&key) {
                &mut local
            } else {
                &mut out
            };
            let integer =
                name == "controls" && matches!(key.as_str(), "blender" | "gradeSteps" | "tone");
            write!(
                target,
                "{}:",
                if key == "gradeSteps" {
                    "grade_steps"
                } else {
                    &key
                }
            )?;
            array(target, &v, integer)?;
            target.push(',');
        }
        match name {
            "reference" => out.push_str("local:None"),
            "current" => write!(out, "local:Some(&Local{{{local}}})")?,
            _ => {}
        }
        out.push_str("};\n");
    }
    fs::write(PathBuf::from(env::var("OUT_DIR")?).join("v5.rs"), out)?;
    Ok(())
}
