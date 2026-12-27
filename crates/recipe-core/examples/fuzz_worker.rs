//! The Rust side of `crates/parity/fuzz`. Reads cases on stdin and answers each
//! one on stdout, in order. `answer` in crates/parity/fuzz/answer.go must do
//! the same work.
//!
//! Case: operation byte, length (u32 LE), input. Answer: status byte (0 output,
//! 1 error text, 2 panic), microseconds (u32 LE), length (u32 LE), bytes.
#![forbid(unsafe_code)]

use Format::{Np3, Xmp};
use recipe_core::{
    ConvertOptions, Format, UniversalRecipe, convert_with_options_report, generate_v5,
    generate_v5_from_canonical_xmp, inspect, lut, np3, reverse::Model, wire,
};
use serde_json::Value;
use std::{
    io::{Read, Write, stdin, stdout},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::LazyLock,
    time::Instant,
};

type Answer = Result<Vec<u8>, String>;

static MODEL: LazyLock<Model> = LazyLock::new(|| {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../models/reverse-v5.bin");
    Model::load(&std::fs::read(path).unwrap()).unwrap()
});

/// The output, a NUL and the diagnostics.
fn convert(data: &[u8], from: Format, to: Format, options: ConvertOptions<'_>) -> Answer {
    let (mut out, report) = convert_with_options_report(data, from, to, options)?;
    out.push(0);
    out.extend(report.bytes());
    Ok(out)
}
fn plain(data: &[u8], from: Format, to: Format) -> Answer {
    convert(data, from, to, Default::default()).map(|mut out| {
        out.truncate(out.iter().rposition(|&b| b == 0).unwrap());
        out
    })
}
fn chain(data: &[u8], from: Format, to: Format) -> Answer {
    let there = plain(data, from, to)?;
    let back = plain(&there, to, from)?;
    let again = plain(&back, from, to)?;
    Ok([there, back, again].concat())
}
fn model(data: &[u8], format: Format) -> Answer {
    Ok(wire::json(&format.parse(data)?, false)?.into_bytes())
}
fn recipe(data: &[u8]) -> Result<UniversalRecipe, String> {
    serde_json::from_slice(data).map_err(|e| format!("JSON: {e}"))
}

/// Set fields like Go's json.Unmarshal into an existing recipe.
fn overlay(target: &mut Value, patch: Value) {
    match (target, patch) {
        (_, Value::Null) => {}
        (Value::Object(target), Value::Object(patch)) => {
            for (key, value) in patch {
                overlay(target.entry(key).or_insert(Value::Null), value);
            }
        }
        (target, patch) => *target = patch,
    }
}
/// The length of a JSON overlay, the overlay and the file.
fn edit(data: &[u8]) -> Answer {
    let (len, rest) = data.split_first_chunk::<4>().unwrap();
    let (patch, file) = rest.split_at(u32::from_le_bytes(*len) as usize);
    let parsed = np3::parse(file)?;
    let mut value = serde_json::to_value(&parsed).unwrap();
    overlay(&mut value, serde_json::from_slice(patch).unwrap());
    let mut edited: UniversalRecipe = serde_json::from_value(value).unwrap();
    edited.format_specific_binary = parsed.format_specific_binary;
    np3::generate(&edited)
}

const MODES: [&str; 11] = [
    "auto",
    "basic-soft",
    "tone-hsl-soft",
    "tone-soft",
    "hsl-luma-soft",
    "hsl-luma-strong",
    "pointcurve-soft",
    "hsl-color-restore",
    "heavy-flexible-color",
    "color-stage-soft",
    "color-stage-balanced",
];

fn answer(operation: u8, data: &[u8]) -> Answer {
    let options = ConvertOptions::default();
    match operation {
        0 => convert(data, Np3, Xmp, options),
        1 | 11 => {
            let options = ConvertOptions {
                flatten_curves: true,
                ..options
            };
            let (from, to) = if operation == 1 {
                (Np3, Xmp)
            } else {
                (Xmp, Np3)
            };
            convert(data, from, to, options)
        }
        2 => {
            let options = ConvertOptions {
                densify_curves: true,
                ..options
            };
            convert(data, Np3, Xmp, options)
        }
        3 => {
            let options = ConvertOptions {
                disable_xmp_visual_calibration: true,
                ..options
            };
            convert(data, Np3, Xmp, options)
        }
        4 => {
            let options = ConvertOptions {
                engine: "v5",
                ..options
            };
            convert(data, Np3, Xmp, options)
        }
        5 => convert(data, Np3, Np3, options),
        6 => inspect::inspect(data, "np3").map(String::into_bytes),
        7 => model(data, Np3),
        8 => chain(data, Np3, Xmp),
        9 => {
            let options = ConvertOptions {
                xmp_canonical_grading_export: true,
                xmp_auto_lateral_ca: Some(true),
                xmp_lens_profile_enable: Some(false),
                ..options
            };
            convert(data, Np3, Xmp, options)
        }
        10 => convert(data, Xmp, Np3, options),
        12 => convert(data, Xmp, Xmp, options),
        13 => inspect::inspect(data, "xmp").map(String::into_bytes),
        14 => model(data, Xmp),
        15 => chain(data, Xmp, Np3),
        16 => {
            let options = ConvertOptions {
                xmp_canonical_grading_import: true,
                ..options
            };
            convert(data, Xmp, Np3, options)
        }
        17 => generate_v5_from_canonical_xmp(data),
        18 => {
            let (mut out, card) = MODEL.convert(data)?;
            out.extend(serde_json::to_vec(&card).unwrap());
            Ok(out)
        }
        19 => np3::generate(&recipe(data)?),
        20 => generate_v5(&recipe(data)?),
        21 => lut::preview(&recipe(data)?, 9),
        22 => Format::detect(data).map(|f| f.name().into()),
        23 => {
            let options = ConvertOptions {
                preserve_native_curve_points: true,
                disable_xmp_visual_calibration: true,
                ..options
            };
            convert(data, Np3, Xmp, options)
        }
        24 => edit(data),
        30.. => {
            let options = ConvertOptions {
                xmp_visual_calibration_mode: MODES[usize::from(operation - 30)],
                ..options
            };
            convert(data, Np3, Xmp, options)
        }
        _ => unreachable!("operation {operation}"),
    }
}

fn main() {
    std::panic::set_hook(Box::new(|_| {}));
    let (mut input, mut output) = (stdin().lock(), stdout().lock());
    let mut header = [0; 5];
    while input.read_exact(&mut header).is_ok() {
        let [operation, len @ ..] = header;
        let mut data = vec![0; u32::from_le_bytes(len) as usize];
        input.read_exact(&mut data).unwrap();
        let start = Instant::now();
        let (status, bytes) = match catch_unwind(AssertUnwindSafe(|| answer(operation, &data))) {
            Ok(Ok(bytes)) => (0, bytes),
            Ok(Err(text)) => (1, text.into_bytes()),
            Err(panic) => {
                let text = panic.downcast_ref::<String>().cloned();
                let text = text.or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()));
                (2, text.unwrap_or_default().into_bytes())
            }
        };
        let micros = start.elapsed().as_micros() as u32;
        output.write_all(&[status]).unwrap();
        output.write_all(&micros.to_le_bytes()).unwrap();
        output
            .write_all(&(bytes.len() as u32).to_le_bytes())
            .unwrap();
        output.write_all(&bytes).unwrap();
        output.flush().unwrap();
    }
}
