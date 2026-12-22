#![forbid(unsafe_code)]
use recipe_core::{ConvertOptions, Format, convert, convert_with_options, np3, xmp};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

#[derive(Deserialize)]
struct File {
    path: String,
    sha256: String,
}
#[derive(Deserialize)]
struct Case {
    input: File,
    model: Option<File>,
    roundtrip: Option<File>,
    converted: Option<File>,
    error: Option<String>,
    #[serde(default)]
    variants: std::collections::BTreeMap<String, Variant>,
}
#[derive(Deserialize)]
struct Variant {
    sha256: Option<String>,
    output: Option<File>,
    error: Option<String>,
}

fn read(path: &str) -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}
impl File {
    fn checked(&self) -> Vec<u8> {
        let data = read(&self.path);
        assert_eq!(
            format!("{:x}", Sha256::digest(&data)),
            self.sha256,
            "stale file {}",
            self.path
        );
        data
    }
}
fn compare(expected: &[u8], actual: &[u8]) -> Result<(), String> {
    if expected == actual {
        return Ok(());
    }
    let i = expected
        .iter()
        .zip(actual)
        .position(|(a, b)| a != b)
        .unwrap_or(expected.len().min(actual.len()));
    Err(format!(
        "byte {i:#x}, Go {:02x?} ({} bytes), Rust {:02x?} ({} bytes)",
        &expected[i..expected.len().min(i + 12)],
        expected.len(),
        &actual[i..actual.len().min(i + 12)],
        actual.len()
    ))
}

#[derive(Deserialize)]
struct Descriptions {
    input: File,
    outputs: Vec<File>,
}
#[derive(Deserialize)]
struct Manifest {
    descriptions: Descriptions,
    fixtures: Vec<Case>,
    filenames: File,
}
fn manifest() -> Manifest {
    serde_json::from_slice(&read("testdata/golden/manifest.json")).unwrap()
}
#[test]
fn forward_v5() {
    let cases: Vec<Case> = serde_json::from_slice(&read("testdata/golden/v5.json")).unwrap();
    assert_eq!(cases.len(), 30);
    for case in cases {
        let data = case.input.checked();
        for engine in ["", "default", "v5"] {
            let out = convert_with_options(
                &data,
                Format::Np3,
                Format::Xmp,
                ConvertOptions {
                    engine,
                    ..Default::default()
                },
            )
            .unwrap();
            if engine == "v5" {
                let packet = std::str::from_utf8(&out).unwrap();
                let (_, table) = packet.split_once(" crs:Table_").unwrap();
                let (_, value) = table.split_once("=\"").unwrap();
                let (raw, _) = value.split_once('"').unwrap();
                assert_eq!(
                    raw.len() % 5,
                    0,
                    "partial Base85 word in {}",
                    case.input.path
                );
                assert!(!raw.contains("&#"), "escaped Base85 in {}", case.input.path);
            }
            let key = if engine.is_empty() { "default" } else { engine };
            assert_eq!(
                format!("{:x}", Sha256::digest(out)),
                *case.variants[key].sha256.as_ref().unwrap(),
                "{} {engine}",
                case.input.path
            );
        }
    }
}

fn cases() -> Vec<Case> {
    manifest().fixtures
}
impl Case {
    fn format(&self) -> Format {
        if self.input.path.to_ascii_lowercase().ends_with(".np3") {
            Format::Np3
        } else {
            Format::Xmp
        }
    }
    fn other(&self) -> Format {
        match self.format() {
            Format::Np3 => Format::Xmp,
            Format::Xmp => Format::Np3,
        }
    }
    fn parse(&self, data: &[u8]) -> Result<recipe_core::UniversalRecipe, String> {
        match self.format() {
            Format::Np3 => np3::parse(data),
            Format::Xmp => xmp::parse(data),
        }
    }
    fn variant(&self, key: &str, data: &[u8]) -> Result<Vec<u8>, String> {
        let mut opts = ConvertOptions::default();
        match key {
            "flatten" => opts.flatten_curves = true,
            "densify" => opts.densify_curves = true,
            "canonical-import" => opts.xmp_canonical_grading_import = true,
            "canonical-export" => opts.xmp_canonical_grading_export = true,
            "raw-stat-transfer" => opts.disable_xmp_visual_calibration = true,
            "preserve-native-curve-points" => {
                opts.disable_xmp_visual_calibration = true;
                opts.preserve_native_curve_points = true;
            }
            "optics-on-off" | "optics-off-on" => {
                opts.xmp_auto_lateral_ca = Some(key == "optics-on-off");
                opts.xmp_lens_profile_enable = Some(key == "optics-off-on");
            }
            "camera-profile" => {
                return xmp::generate_with_options(
                    &self.parse(data)?,
                    xmp::GenerateOptions {
                        camera_profile_override: "Camera Neutral",
                        ..Default::default()
                    },
                );
            }
            "identity" => {
                return xmp::with_preset_identity(
                    &convert(data, self.format(), self.other())?,
                    xmp::PresetIdentity {
                        name: "A & B",
                        group: "Test <Group>",
                        uuid: "00112233445566778899AABBCCDDEEFF",
                    },
                );
            }
            "native-edit" => {
                let mut r = self.parse(data)?;
                r.description = "Synthetic edit".into();
                r.contrast = 17;
                return np3::generate(&r);
            }
            "gamma" => {
                let g = np3::inspect_native_curve(data)?.ok_or("no gamma")?;
                let mut b = serde_json::to_vec_pretty(g.samples.as_slice()).unwrap();
                b.push(b'\n');
                return Ok(b);
            }
            "preview" => return recipe_core::lut::preview(&self.parse(data)?, 9),
            "lut" => return Ok(recipe_core::lut::generate_3d_lut(&self.parse(data)?)),
            "enhanced" => return xmp::generate_with_lut(&self.parse(data)?),
            "profile" => {
                return xmp::generate_profile_with_lut(&self.parse(data)?, "Camera Neutral", 250);
            }
            mode => opts.xmp_visual_calibration_mode = mode,
        }
        convert_with_options(data, self.format(), self.other(), opts)
    }
}

#[derive(Default)]
struct Results(std::collections::BTreeMap<String, (usize, usize, Option<String>)>);
impl Results {
    fn record(&mut self, key: &str, c: &Case, result: Result<(), String>) {
        let (total, failed, first) = self.0.entry(key.to_string()).or_default();
        *total += 1;
        if let Err(e) = result {
            *failed += 1;
            first.get_or_insert_with(|| format!("{} {e}", c.input.path));
        }
    }
    fn verify(self) {
        assert!(!self.0.is_empty());
        let mut errors = vec![];
        for (key, (total, failed, first)) in self.0 {
            println!("{key} {}/{total}", total - failed);
            if let Some(e) = first {
                errors.push(format!("{key}: {e}"))
            }
        }
        assert!(errors.is_empty(), "{}", errors.join("\n"));
    }
}

#[test]
fn defaults() {
    let mut results = Results::default();
    for c in cases() {
        let data = c.input.checked();
        let from = c.format();
        let parsed = c.parse(&data);
        if let Some(err) = &c.error {
            assert_eq!(parsed.unwrap_err(), *err, "{}", c.input.path);
            results.record("parse rejection", &c, Ok(()));
            continue;
        }
        let expected: Value = serde_json::from_slice(&c.model.as_ref().unwrap().checked()).unwrap();
        results.record(
            &format!("{from:?} model"),
            &c,
            parsed.and_then(|r| {
                let actual = serde_json::to_value(r).unwrap();
                if expected == actual {
                    return Ok(());
                }
                let key = expected
                    .as_object()
                    .unwrap()
                    .keys()
                    .chain(actual.as_object().unwrap().keys())
                    .find(|k| expected.get(*k) != actual.get(*k))
                    .unwrap();
                Err(format!("{key}, Go {}, Rust {}", expected[key], actual[key]))
            }),
        );
        for (to, file) in [(from, &c.roundtrip), (c.other(), &c.converted)] {
            let expected = file.as_ref().unwrap().checked();
            results.record(
                &format!("{from:?} to {to:?}"),
                &c,
                convert(&data, from, to).and_then(|b| compare(&expected, &b)),
            )
        }
    }
    results.verify()
}

#[test]
fn variants() {
    let mut results = Results::default();
    for c in cases() {
        let data = c.input.checked();
        for (key, v) in &c.variants {
            let result = c.variant(key, &data);
            let check = match (&v.output, &v.error) {
                (None, None) => result.and_then(|out| {
                    let digest = format!("{:x}", Sha256::digest(out));
                    if Some(&digest) == v.sha256.as_ref() {
                        Ok(())
                    } else {
                        Err(format!("SHA-256 mismatch {digest}"))
                    }
                }),
                (Some(f), None) => {
                    let expected = f.checked();
                    result.and_then(|b| compare(&expected, &b))
                }
                (None, Some(e)) => match result {
                    Err(actual) if &actual == e => Ok(()),
                    Err(actual) => Err(actual),
                    Ok(_) => Err("unexpected success".into()),
                },
                _ => panic!("ambiguous variant"),
            };
            results.record(key, &c, check)
        }
    }
    results.verify()
}
#[test]
fn filenames() {
    let cases: std::collections::BTreeMap<String, String> =
        serde_json::from_slice(&manifest().filenames.checked()).unwrap();
    for (input, expected) in cases {
        assert_eq!(recipe_core::utils::sanitize_preset_name(&input), expected)
    }
}

#[test]
fn descriptions() {
    let d = manifest().descriptions;
    let recipes: Vec<recipe_core::UniversalRecipe> =
        serde_json::from_slice(&d.input.checked()).unwrap();
    let lengths = recipes
        .iter()
        .map(|r| r.description.len())
        .collect::<Vec<_>>();
    assert_eq!(lengths, [82, 83, 84, 87, 255, 256, 83, 259]);
    assert_eq!(recipes.len(), d.outputs.len());
    for (recipe, file) in recipes.iter().zip(d.outputs) {
        let actual = np3::generate(recipe).unwrap();
        compare(&file.checked(), &actual).unwrap_or_else(|err| panic!("{}: {err}", file.path));
    }
}
