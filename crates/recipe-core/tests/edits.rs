//! Generated single edits of NP3 files. Go's np3/edits_test.go makes the same
//! files and edits and expects the same digest, so Go and Rust agree on every
//! saved byte and error.
#![forbid(unsafe_code)]

mod support;

use recipe_core::{UniversalRecipe, models::ToneCurvePoint, np3};
use support::Sequence;

const CASES: usize = 4000;
const DIGEST: u64 = 0x5c1cee96038f237;
const FILE_EDITS: usize = 60;
const FILE_DIGEST: u64 = 0xd2d4b6698bf1013f;

trait Generate {
    fn between(&mut self, low: i64, high: i64) -> i64;
    fn value(&mut self, low: i64, high: i64) -> u8;
    fn file(&mut self) -> File;
    fn edit(&mut self, r: &mut UniversalRecipe) -> u32;
}
impl Generate for Sequence {
    /// A number from low to high.
    fn between(&mut self, low: i64, high: i64) -> i64 {
        low + self.next(high - low + 1)
    }
    fn value(&mut self, low: i64, high: i64) -> u8 {
        if self.next(12) == 0 {
            return [0xff, 1, 0][self.next(3) as usize];
        }
        (128 + self.between(low, high)) as u8
    }

    /// A readable file: any stored values, some records missing, some unknown
    /// ones added, and one of several endings.
    fn file(&mut self) -> File {
        let mut f = File::default();
        f.data.extend(b"NCP\0");
        f.add(0x100, b"0310");
        f.add(0x200, b"Generated\0\0\0\0\0\0\0\0\0\0\0");
        for tag in (0x300..=0x2000).step_by(0x100) {
            if self.next(30) == 0 {
                let len = self.next(9);
                let payload: Vec<u8> = (0..len).map(|_| self.next(256) as u8).collect();
                f.unknown(tag + 0x80, &payload);
            }
            let mut payload = vec![self.value(-100, 100), 1];
            match tag {
                0x600 => payload = vec![self.value(-12, 36), 4],
                0x700 | 0x1600 => payload = vec![self.value(-20, 20), 4],
                0x1f00 => {
                    payload = (0..24).map(|_| self.value(-100, 100)).collect();
                    payload.resize(28, 0);
                }
                0x2000 => {
                    payload.clear();
                    for _ in 0..3 {
                        let hue = self.next(400);
                        // An unset wheel in files from other software.
                        let unset = self.next(4) == 0;
                        let hue = if unset { 0 } else { 0x8000 | hue as u16 }.to_be_bytes();
                        let brightness = self.value(-100, 100);
                        let chroma = match self.next(2) {
                            0 => self.value(0, 100),
                            _ => 128,
                        };
                        payload.extend([hue[0], hue[1], chroma, brightness]);
                    }
                    payload.resize(20, 0);
                    payload[16] = self.value(0, 100);
                    payload[18] = self.value(-100, 100);
                }
                _ => {}
            }
            if self.next(40) != 0 {
                f.add(tag, &payload);
            }
        }
        let comment = b"Note\0\0";
        let len = f.data.len();
        match self.next(9) {
            0 => {} // Nothing follows the records.
            1 => f.data.resize(len + 4, 0),
            2 => f.data.resize(len.max(392), 0),
            3 => f.data.resize(len + 92, 0),
            4 | 5 => {
                f.add(0x10100, comment);
                f.zeros(4 * self.next(20));
            }
            6 => {
                f.add(0x10100, comment);
                f.unknown(0x10200, &[7, 8]);
                f.zeros(40);
            }
            // The payload holds what looks like a comment at the standard position.
            7 => {
                let mut fake = vec![0; 380_usize.saturating_sub(len)];
                fake.extend(record(0x10100, comment));
                f.unknown(0x10200, &fake);
                f.zeros(4);
            }
            // Something unreadable follows.
            _ => {
                if self.next(2) == 0 {
                    f.add(0x10100, comment);
                }
                f.zeros(4 * self.next(2));
                f.data.extend([0xff; 60]);
            }
        }
        f
    }

    /// Change one setting and return the tag of its record.
    fn edit(&mut self, r: &mut UniversalRecipe) -> u32 {
        let percent = self.between(-100, 100);
        let field = self.next(47) as usize;
        match field {
            0 => {
                r.sharpness = self.next(49) * 25 / 8;
                0x600
            }
            1 => {
                r.clarity = 5 * self.between(-20, 20);
                0x700
            }
            2 => {
                r.mid_range_sharpening = self.between(-20, 20) as f64 / 4.;
                0x1600
            }
            3..9 => {
                *[
                    &mut r.contrast,
                    &mut r.highlights,
                    &mut r.shadows,
                    &mut r.whites,
                    &mut r.blacks,
                    &mut r.saturation,
                ][field - 3] = percent;
                0x1900 + 0x100 * (field as u32 - 3)
            }
            9..33 => {
                let color = [
                    &mut r.red,
                    &mut r.orange,
                    &mut r.yellow,
                    &mut r.green,
                    &mut r.aqua,
                    &mut r.blue,
                    &mut r.purple,
                    &mut r.magenta,
                ]
                .into_iter()
                .nth((field - 9) / 3)
                .unwrap();
                *[&mut color.hue, &mut color.saturation, &mut color.luminance][(field - 9) % 3] =
                    percent;
                0x1f00
            }
            33..44 => {
                let grading = r.color_grading.get_or_insert_default();
                let zone = match (field - 33) / 3 {
                    0 => &mut grading.shadows,
                    1 => &mut grading.midtone,
                    _ => &mut grading.highlights,
                };
                match (field, (field - 33) % 3) {
                    (42, _) => grading.blending = self.next(101),
                    (43, _) => grading.balance = percent,
                    (_, 0) => zone.hue = self.next(361),
                    (_, 1) => zone.chroma = self.next(101),
                    _ => zone.brightness = percent,
                }
                0x2000
            }
            44 => {
                let long = "long ".repeat(40) + "end";
                r.description =
                    ["", "New", "Caf\u{e9} at night", &long][self.next(4) as usize].into();
                0x10100
            }
            45 => {
                r.name = ["", "Renamed", "Twenty characters ok"][self.next(3) as usize].into();
                0x200
            }
            _ if self.next(2) == 0 => {
                r.exposure = 0.5;
                0
            }
            _ => {
                r.point_curve = [(0, 10), (255, 250)]
                    .map(|(input, output)| ToneCurvePoint { input, output })
                    .into();
                0
            }
        }
    }
}

#[derive(Default)]
struct File {
    data: Vec<u8>,
    tags: Vec<u32>,
    unknown: Vec<Vec<u8>>,
}
impl File {
    fn add(&mut self, tag: u32, payload: &[u8]) {
        self.data.extend(record(tag, payload));
        self.tags.push(tag);
    }
    fn unknown(&mut self, tag: u32, payload: &[u8]) {
        self.add(tag, payload);
        self.unknown.push(record(tag, payload));
    }
    fn zeros(&mut self, n: i64) {
        self.data.resize(self.data.len() + n as usize, 0);
    }
}

fn record(tag: u32, payload: &[u8]) -> Vec<u8> {
    let len = payload.len() as u32;
    [&tag.to_be_bytes(), &len.to_be_bytes(), payload].concat()
}

fn settings_only(mut r: UniversalRecipe) -> UniversalRecipe {
    r.format_specific_binary.clear();
    r
}

struct Digest(u64);
impl Digest {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x100000001b3);
        }
    }
}

/// Reread an edited file: the edited setting has its new value and nothing
/// else changed. Go also checks which bytes changed.
fn check_saved(i: usize, tag: u32, saved: &[u8], mut want: UniversalRecipe) {
    let after = np3::parse(saved).unwrap();
    if want.description.is_empty() && after.description == "Imported preset." {
        // The writer's stand-in for no comment.
        want.description = after.description.clone();
    }
    assert_eq!(
        settings_only(after),
        settings_only(want),
        "case {i}, record 0x{tag:x}"
    );
}

#[test]
fn generated_single_edits() {
    let mut s = Sequence(1);
    let mut digest = Digest(0xcbf29ce484222325);
    for i in 0..CASES {
        let f = s.file();
        let before = np3::parse(&f.data).unwrap();
        assert_eq!(np3::generate(&before).as_ref(), Ok(&f.data), "case {i}");
        let mut want = before.clone();
        let tag = s.edit(&mut want);
        match np3::generate(&want) {
            Ok(saved) => {
                digest.write(&saved);
                check_saved(i, tag, &saved, want);
                for record in f.unknown.iter().filter(|_| tag == 0x10100) {
                    let kept = saved.windows(record.len()).any(|w| w == record);
                    assert!(kept, "case {i}: lost an unknown record");
                }
            }
            Err(e) => {
                digest.write(e.as_bytes());
                assert!(e.contains("unsupported native NP3 edit"), "case {i}: {e}");
                let fits = match tag {
                    0x10100 => false,
                    0x200 => want.name.len() < 20,
                    _ => f.tags.contains(&tag),
                };
                assert!(!fits, "case {i}: refused an edit of record 0x{tag:x}: {e}");
            }
        }
    }
    assert_eq!(digest.0, DIGEST, "digest {:#x}", digest.0);
}

#[test]
fn single_edits_of_repository_files() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let read = |path: &str| std::fs::read(format!("{root}{path}")).unwrap();
    let manifest: serde_json::Value =
        serde_json::from_slice(&read("testdata/golden/manifest.json")).unwrap();
    let mut s = Sequence(2);
    let mut digest = Digest(0xcbf29ce484222325);
    let files = (manifest["fixtures"].as_array().unwrap().iter())
        .filter(|f| f.get("error").is_none())
        .map(|f| f["input"]["path"].as_str().unwrap())
        .filter(|path| path.to_ascii_lowercase().ends_with(".np3"));
    for (i, path) in files.enumerate() {
        let before = np3::parse(&read(path)).unwrap();
        for _ in 0..FILE_EDITS {
            let mut want = before.clone();
            let tag = s.edit(&mut want);
            match np3::generate(&want) {
                Ok(saved) => {
                    digest.write(&saved);
                    check_saved(i, tag, &saved, want);
                }
                Err(e) => {
                    digest.write(b"refused");
                    let long = want.name.len() > 19;
                    assert!(
                        long || e.contains("unsupported native NP3 edit"),
                        "{path}: {e}"
                    );
                }
            }
        }
    }
    assert_eq!(digest.0, FILE_DIGEST, "digest {:#x}", digest.0);
}
