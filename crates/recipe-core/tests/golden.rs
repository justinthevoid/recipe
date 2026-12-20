#![forbid(unsafe_code)]
use recipe_core::{Format, convert, np3, xmp};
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
    model: File,
    roundtrip: File,
    converted: File,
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
fn run(from: Format, to: Option<Format>) {
    let cases: Vec<Case> = serde_json::from_slice(&read("testdata/golden/manifest.json")).unwrap();
    let mut count = 0;
    let mut failures = vec![];
    for c in cases {
        let format = if c.input.path.to_ascii_lowercase().ends_with(".np3") {
            Format::Np3
        } else {
            Format::Xmp
        };
        if format != from {
            continue;
        }
        count += 1;
        let input = c.input.checked();
        let result = if let Some(to) = to {
            let expected = if from == to {
                c.roundtrip.checked()
            } else {
                c.converted.checked()
            };
            convert(&input, from, to).and_then(|b| compare(&expected, &b))
        } else {
            let expected: Value = serde_json::from_slice(&c.model.checked()).unwrap();
            let parsed = match from {
                Format::Np3 => np3::parse(&input),
                Format::Xmp => xmp::parse(&input),
            };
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
            })
        };
        if let Err(err) = result {
            failures.push(format!("{}: {err}", c.input.path))
        }
    }
    assert!(count > 0);
    println!("{from:?} -> {to:?}: {}/{count}", count - failures.len());
    if let Some(first) = failures.first() {
        panic!(
            "{} of {count} failed, first mismatch {first}",
            failures.len()
        )
    }
}
#[test]
fn np3_model() {
    run(Format::Np3, None)
}
#[test]
fn xmp_model() {
    run(Format::Xmp, None)
}
#[test]
fn np3_roundtrip() {
    run(Format::Np3, Some(Format::Np3))
}
#[test]
fn xmp_roundtrip() {
    run(Format::Xmp, Some(Format::Xmp))
}
#[test]
fn np3_to_xmp() {
    run(Format::Np3, Some(Format::Xmp))
}
#[test]
fn xmp_to_np3() {
    run(Format::Xmp, Some(Format::Np3))
}
