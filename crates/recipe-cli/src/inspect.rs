use super::{UniversalRecipe, VERSION, debug, detect, read, wire, write};
use recipe_core::Format;
use serde::Serialize;
use std::{io::Write, path::Path, time::SystemTime};
#[derive(Serialize)]
struct Metadata<'a> {
    source_file: &'a str,
    source_format: &'a str,
    parsed_at: String,
    recipe_version: &'a str,
}
#[derive(Serialize)]
struct Inspection<'a> {
    metadata: Metadata<'a>,
    parameters: UniversalRecipe,
}

pub fn run(file: &str, output: Option<String>, binary: bool, verbose: bool) -> Result<(), String> {
    debug(verbose, &format!("reading input file={file}"));
    let data = read(file).map_err(|e| format!("failed to read file: {file}: {e}"))?;
    let format = detect(file).map_err(|_| {
        format!("unable to detect format for '{file}'\nSupported formats: .np3, .xmp")
    })?;
    let bytes = if binary {
        if format != Format::Np3 {
            return Err("--binary flag only works with NP3 files\nXMP files are XML-based text files. View them with any text editor.\nUse 'recipe inspect XML' for JSON parameter output.".into());
        }
        dump(&data)
    } else {
        let parameters = format
            .parse(&data)
            .map_err(|e| format!("parse {}: {e}", format.name()))?;
        let metadata = Metadata {
            source_file: Path::new(file)
                .file_name()
                .and_then(|f| f.to_str())
                .unwrap_or(file),
            source_format: format.name(),
            parsed_at: humantime::format_rfc3339_seconds(SystemTime::now()).to_string(),
            recipe_version: VERSION,
        };
        wire::json(
            &Inspection {
                metadata,
                parameters,
            },
            true,
        )?
        .into_bytes()
    };
    if let Some(path) = output.filter(|s| !s.is_empty()) {
        write(&path, &bytes)?;
        let label = if binary { "Binary dump saved" } else { "Saved" };
        eprintln!("✓ {label} to {path}")
    } else {
        std::io::stdout()
            .lock()
            .write_all(&bytes)
            .map_err(|e| e.to_string())?
    }
    Ok(())
}

// Preserve the name bytes, including invalid UTF-8, just like Go's %s.
fn dump(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() * 15);
    if data.len() >= 3 && !data.starts_with(b"NCP") {
        let actual: String = data[..3].iter().copied().map(char::from).collect();
        writeln!(out,"⚠ Warning: Invalid magic bytes (expected 'NCP', got '{actual}')\nProceeding with hex dump...\n").unwrap();
    }
    for (i, &b) in data.iter().enumerate() {
        write!(out, "[0x{i:04X}] {b:02X}").unwrap();
        let adj = i32::from(b) - 128;
        let label = match i {
            0..=2 => format!("Magic Bytes ('{}')", char::from(b)),
            3 if data.len() >= 7 => format!(
                "Version (byte 1) (version {})",
                u32::from_le_bytes(data[3..7].try_into().unwrap())
            ),
            3..=6 => format!("Version (byte {})", i - 2),
            7..=19 => "Reserved".into(),
            20 if data.len() >= 60 => {
                let raw = &data[20..60];
                let end = raw
                    .iter()
                    .position(|&v| v == 0)
                    .filter(|&n| n != 0)
                    .unwrap_or(raw.len());
                out.extend(b"  Preset Name (start) (\"");
                out.extend(&raw[..end]);
                out.extend(b"\")\n");
                continue;
            }
            20 => "Preset Name (start)".into(),
            60..=63 => "Reserved (post-name)".into(),
            64..=65 => format!("Raw Parameter ({i}) (raw: {b}, adjusted: {adj})"),
            66..=79 => {
                let (field, first, len, value) = match i {
                    66..=70 => ("Sharpness", 66, 5, format!("{:.1}", b as f64 / 255. * 9.)),
                    71..=75 => ("Brightness", 71, 5, format!("{:.2}", adj as f64 / 128.)),
                    _ => ("Hue", 76, 4, format!("{}°", adj * 9 / 128)),
                };
                let meaning = if b != 128 {
                    format!("normalized: {value}")
                } else if i >= 76 {
                    "(neutral/0°)".into()
                } else {
                    "(neutral/0)".into()
                };
                let sep = if b == 128 { "" } else { "," };
                format!(
                    "{field} ({i}, byte {}/{len}) (raw: {b}{sep} {meaning})",
                    i - first + 1
                )
            }
            80 => "Reserved (80-99)".into(),
            100 => "Color Data Section (start) (RGB triplets for saturation)".into(),
            150 => "Tone Curve Section (start) (paired values for contrast)".into(),
            _ => String::new(),
        };
        if !label.is_empty() {
            write!(out, "  {label}").unwrap()
        }
        out.push(b'\n');
    }
    out
}
