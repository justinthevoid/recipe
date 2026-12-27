//! Every supported XMP setting over its normal range, white balance pairs and
//! random combinations. cmd/goldengen/sweep.go converts the same presets.
//! For the wide sweep, write it with `goldengen -wide-sweep FILE` and set
//! RECIPE_SWEEP to that file.
#![forbid(unsafe_code)]

mod support;

use recipe_core::{ConvertOptions, Format, convert, convert_with_options};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{fmt::Write, sync::LazyLock};
use support::Sequence;

#[derive(Deserialize)]
struct Sweep {
    settings: Vec<Setting>,
    #[serde(rename = "whiteBalance")]
    white_balance: Grid,
    combinations: Vec<String>,
    v5: Vec<String>,
    texts: Texts,
}
#[derive(Deserialize)]
struct Texts {
    words: Vec<String>,
    sha256: Vec<String>,
}
#[derive(Deserialize)]
struct Setting {
    name: String,
    min: i64,
    max: i64,
    step: i64,
    decimals: u32,
    sha256: String,
}
#[derive(Deserialize)]
struct Grid {
    step: usize,
    sha256: Vec<String>,
}

static SWEEP: LazyLock<Sweep> = LazyLock::new(|| {
    let path = std::env::var("RECIPE_SWEEP").unwrap_or_else(|_| {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../testdata/golden/sweep.json"
        )
        .into()
    });
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
});

impl Setting {
    fn text(&self, value: i64) -> String {
        if self.decimals == 0 {
            return value.to_string();
        }
        let sign = if value < 0 { "-" } else { "" };
        let value = value.abs();
        format!("{sign}{}.{:02}", value / 100, value % 100)
    }
}

#[derive(Default)]
struct Preset {
    attributes: String,
    elements: String,
}
impl Preset {
    fn set(&mut self, name: &str, value: &str, element: bool) {
        if element {
            write!(self.elements, "<crs:{name}>{value}</crs:{name}>").unwrap();
        } else {
            write!(self.attributes, " crs:{name}=\"{value}\"").unwrap();
        }
    }
    fn convert(&self) -> Result<Vec<u8>, String> {
        self.convert_to(Format::Np3)
    }
    fn convert_to(&self, format: Format) -> Result<Vec<u8>, String> {
        let xmp = format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"{}>{}</rdf:Description></rdf:RDF></x:xmpmeta>"#,
            self.attributes, self.elements
        );
        convert(xmp.as_bytes(), Format::Xmp, format)
    }
}

/// The NP3, or the error text.
fn bytes(result: Result<Vec<u8>, String>) -> Vec<u8> {
    result.unwrap_or_else(|e| (e + "\n").into())
}

/// Convert settings as attributes and as elements.
fn both(settings: &[(&str, &str)]) -> Vec<u8> {
    let [attributes, elements] = [false, true].map(|element| {
        let mut p = Preset::default();
        for (name, value) in settings {
            p.set(name, value, element);
        }
        bytes(p.convert())
    });
    assert_eq!(attributes, elements, "{settings:?}: the two forms differ");
    attributes
}

/// About a quarter of the settings, and often a tone curve.
fn random_preset(random: &mut Sequence) -> Preset {
    let mut p = Preset::default();
    for s in &SWEEP.settings {
        if random.next(4) == 0 {
            let value = s.min + s.step * random.next((s.max - s.min) / s.step + 1);
            p.set(&s.name, &s.text(value), random.next(2) == 0);
        }
    }
    random_curve(random, &mut p, "ToneCurvePV2012");
    p
}

fn random_curve(random: &mut Sequence, p: &mut Preset, name: &str) {
    if random.next(2) == 0 {
        let mut points = String::from("<rdf:Seq>");
        let mut input = 0;
        while input < 256 {
            let output = random.next(256);
            write!(points, "<rdf:li>{input}, {output}</rdf:li>").unwrap();
            input += 1 + random.next(120);
        }
        p.set(name, &(points + "</rdf:Seq>"), true);
    }
}

/// An attribute, an element or a list with two languages.
fn random_text(random: &mut Sequence, p: &mut Preset, name: &str) {
    let words = &SWEEP.texts.words;
    let mut value: String = (0..random.next(8))
        .map(|_| words[random.next(words.len() as i64) as usize].as_str())
        .collect();
    let form = random.next(3);
    if form == 2 {
        value = format!(
            r#"<rdf:Alt><rdf:li xml:lang="fr">Autre</rdf:li><rdf:li xml:lang="x-default">{value}</rdf:li></rdf:Alt>"#
        );
    }
    p.set(name, &value, form > 0);
}

fn check(failed: &mut Vec<String>, what: String, data: &[u8], sha256: &str) {
    if format!("{:x}", Sha256::digest(data)) != sha256 {
        failed.push(what);
    }
}

#[test]
fn single_settings() {
    let mut failed = vec![];
    let beyond = [
        i64::MIN,
        i64::from(i32::MIN) - 1,
        -1000,
        1000,
        i64::from(i32::MAX) + 1,
        i64::MAX,
    ];
    for s in &SWEEP.settings {
        let normal = (s.min..=s.max).step_by(s.step as usize);
        let values = (normal.map(|v| s.text(v))).chain(beyond.map(|v| v.to_string()));
        let all: Vec<u8> = values.flat_map(|v| both(&[(&s.name, &v)])).collect();
        check(&mut failed, s.name.clone(), &all, &s.sha256);
    }
    assert!(failed.is_empty(), "Go and Rust differ for {failed:?}");
}

#[test]
fn white_balance_pairs() {
    let mut failed = vec![];
    let step = SWEEP.white_balance.step;
    let mut hashes = SWEEP.white_balance.sha256.iter();
    for temperature in (-100..=100).step_by(step) {
        let all: Vec<u8> = (-100..=100)
            .step_by(step)
            .flat_map(|tint: i64| {
                both(&[
                    ("IncrementalTemperature", &i64::to_string(&temperature)),
                    ("IncrementalTint", &tint.to_string()),
                ])
            })
            .collect();
        let what = format!("temperature {temperature}");
        check(&mut failed, what, &all, hashes.next().unwrap());
    }
    assert!(failed.is_empty(), "Go and Rust differ for {failed:?}");
}

#[test]
fn random_combinations() {
    let mut failed = vec![];
    let mut random = Sequence(1);
    for (i, sha256) in SWEEP.combinations.iter().enumerate() {
        let all: Vec<u8> = (0..50)
            .flat_map(|_| bytes(random_preset(&mut random).convert()))
            .collect();
        check(&mut failed, format!("group {i}"), &all, sha256);
    }
    assert!(failed.is_empty(), "Go and Rust differ for {failed:?}");
}

/// Names, descriptions, camera profiles and red, green and blue curves, each
/// preset written as NP3 and as XMP.
#[test]
fn texts_and_color_curves() {
    let mut failed = vec![];
    let mut random = Sequence(3);
    for (i, sha256) in SWEEP.texts.sha256.iter().enumerate() {
        let mut all = vec![];
        for _ in 0..50 {
            let mut p = random_preset(&mut random);
            for name in ["Name", "Description", "CameraProfile"] {
                random_text(&mut random, &mut p, name);
            }
            for color in ["Red", "Green", "Blue"] {
                random_curve(&mut random, &mut p, &format!("ToneCurvePV2012{color}"));
            }
            for format in [Format::Np3, Format::Xmp] {
                all.extend(bytes(p.convert_to(format)));
            }
        }
        check(&mut failed, format!("group {i}"), &all, sha256);
    }
    assert!(failed.is_empty(), "Go and Rust differ for {failed:?}");
}

#[test]
fn v5_combinations() {
    let mut failed = vec![];
    let mut random = Sequence(2);
    for (i, sha256) in SWEEP.v5.iter().enumerate() {
        let preset = random_preset(&mut random);
        if cfg!(debug_assertions) && i % 4 != 0 {
            continue; // Slow without optimization. The WASM check runs them all.
        }
        let out = match preset.convert() {
            Ok(np3) => {
                let options = ConvertOptions {
                    engine: "v5",
                    ..Default::default()
                };
                convert_with_options(&np3, Format::Np3, Format::Xmp, options)
                    .unwrap_or_else(String::into_bytes)
            }
            error => bytes(error),
        };
        check(&mut failed, format!("preset {i}"), &out, sha256);
    }
    assert!(failed.is_empty(), "Go and Rust differ for {failed:?}");
}
