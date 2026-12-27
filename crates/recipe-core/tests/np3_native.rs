//! Tagged NCP0310 documents that hold a curve. Same cases as Go's
//! np3/native_*_test.go.
#![forbid(unsafe_code)]

use recipe_core::{UniversalRecipe, np3, xmp};
use std::collections::BTreeMap;

const GAMMA: u32 = 2;
const DESCRIPTION: u32 = 0x10100;
const CONTRAST: u32 = 0x1900;
/// Where the curve record of `FIXTURES[0]` starts.
const AT: usize = 388;

/// File, offset of "BI0" and number of curve points.
const FIXTURES: [(&str, usize, usize); 5] = [
    ("preset-3.np3", 395, 8),
    ("bi0-curve-offset.np3", 429, 8),
    ("preset-2.np3", 467, 8),
    ("densify-curves-input.np3", 479, 6),
    ("preset-4.NP3", 557, 6),
];

fn fixture(index: usize) -> Vec<u8> {
    let root = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../internal/formats/np3/testdata/"
    );
    std::fs::read(format!("{root}{}", FIXTURES[index].0)).unwrap()
}
fn fixtures() -> impl Iterator<Item = (&'static str, Vec<u8>)> {
    FIXTURES.iter().enumerate().map(|(i, f)| (f.0, fixture(i)))
}
fn word(data: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(data[at..at + 4].try_into().unwrap())
}
/// Walk the records without the parser under test.
fn records(data: &[u8]) -> BTreeMap<u32, &[u8]> {
    let end = data.len() - 4;
    assert_eq!((&data[..4], &data[end..]), (&b"NCP\0"[..], &[0; 4][..]));
    let mut out = BTreeMap::new();
    let mut at = 4;
    while at < end {
        let next = at + 8 + word(data, at + 4) as usize;
        assert!(out.insert(word(data, at), &data[at + 8..next]).is_none());
        at = next;
    }
    assert_eq!(at, end, "footer is not at a record boundary");
    out
}
fn without(data: &[u8], tag: u32) -> BTreeMap<u32, &[u8]> {
    let mut all = records(data);
    all.remove(&tag);
    all
}
fn insert(data: &[u8], at: usize, tag: u32, payload: &[u8]) -> Vec<u8> {
    let len = payload.len() as u32;
    let record = [&tag.to_be_bytes(), &len.to_be_bytes(), payload].concat();
    [&data[..at], &record, &data[at..]].concat()
}
fn refusal(r: &UniversalRecipe) -> String {
    np3::generate(r).unwrap_err()
}

#[test]
fn points_and_samples_are_read_as_stored() {
    for (i, &(name, offset, count)) in FIXTURES.iter().enumerate() {
        let data = fixture(i);
        assert_eq!(
            data.windows(3).position(|w| w == b"BI0"),
            Some(offset),
            "{name}"
        );
        let gamma = records(&data)[&GAMMA];
        let r = np3::parse(&data).unwrap();
        let points: Vec<_> = r.point_curve.iter().map(|p| [p.input, p.output]).collect();
        let stored: Vec<_> = (gamma[9..9 + 2 * count].as_chunks::<2>().0.iter())
            .map(|p| p.map(i64::from))
            .collect();
        assert_eq!(points, stored, "{name}");
        assert_eq!(r.format_specific_binary[np3::GAMMA_KEY], gamma[64..]);
        assert_eq!(gamma.len(), 578);
        // The samples are not a parametric curve.
        let parametric = [
            r.tone_curve_shadows,
            r.tone_curve_darks,
            r.tone_curve_lights,
            r.tone_curve_highlights,
        ];
        assert_eq!(parametric, [0; 4], "{name}");
        assert_eq!(np3::generate(&r).unwrap(), data, "{name}");

        // Both ends also reach Lightroom.
        let adobe = xmp::parse(&xmp::generate(&r).unwrap()).unwrap();
        assert!(adobe.point_curve.len() >= 2, "{name}");
        assert_eq!(adobe.point_curve.first(), r.point_curve.first(), "{name}");
        assert_eq!(adobe.point_curve.last(), r.point_curve.last(), "{name}");
    }
    let r = np3::parse(&fixture(1)).unwrap();
    let points: Vec<_> = r.point_curve.iter().map(|p| (p.input, p.output)).collect();
    assert_eq!(points[..2], [(0, 0), (19, 7)]);
    assert_eq!(points[7], (255, 255));
}

#[test]
fn text_edits_leave_other_records_alone() {
    let long = ["x".repeat(64), "y".repeat(256)];
    for (file, data) in fixtures() {
        for text in ["", "A", &long[0], &long[1], "こんにちは"] {
            let mut r = np3::parse(&data).unwrap();
            r.description = text.into();
            let saved = np3::generate(&r).unwrap();
            assert_eq!(
                without(&saved, DESCRIPTION),
                without(&data, DESCRIPTION),
                "{file}: {text}"
            );
            let got = np3::parse(&saved).unwrap();
            assert_eq!(got.description, text, "{file}");
            assert_eq!(got.point_curve, r.point_curve, "{file}");
        }
    }
    let data = fixture(0);
    for name in ["", "Synthetic", "NNNNNNNNNNNNNNNNNNN"] {
        let mut r = np3::parse(&data).unwrap();
        r.name = name.into();
        let saved = np3::generate(&r).unwrap();
        assert_eq!(np3::parse(&saved).unwrap().name, name);
        assert_eq!(without(&saved, 0x200), without(&data, 0x200));
    }
}

#[test]
fn a_scalar_edit_changes_only_its_record() {
    let data = fixture(1);
    let mut r = np3::parse(&data).unwrap();
    r.contrast = 23;
    let saved = np3::generate(&r).unwrap();
    assert_eq!(
        records(&saved)[&CONTRAST],
        [151, records(&data)[&CONTRAST][1]]
    );
    assert_eq!(without(&saved, CONTRAST), without(&data, CONTRAST));
    assert_eq!(np3::parse(&saved).unwrap().contrast, 23);
}

/// Go returns the same texts.
#[test]
fn refused_edits_say_why() {
    let data = fixture(1);
    let prefix = "generate NP3: ";
    let edit = "generate NP3: unsupported native NP3 edit: ";
    let other = "curve, color or other unsupported changes cannot be saved safely";
    type Edit = fn(&mut UniversalRecipe);
    let cases: [(Edit, &str, &str); 17] = [
        (|r| r.point_curve[0].output ^= 1, edit, other),
        (|r| r.point_curve.clear(), edit, other),
        (|r| r.red.hue += 1, edit, other),
        (|r| r.tone_curve_lights = 1, edit, other),
        (|r| r.exposure = f64::NAN, edit, other),
        (
            |r| r.format_specific_binary.get_mut(np3::GAMMA_KEY).unwrap()[0] ^= 1,
            edit,
            "sampled gamma edits are unsupported",
        ),
        (
            |r| r.contrast = 101,
            prefix,
            "native scalar tag 0x1900 outside -100..100",
        ),
        (
            |r| r.saturation = -101,
            prefix,
            "native scalar tag 0x1e00 outside -100..100",
        ),
        (
            |r| r.sharpness = 151,
            prefix,
            "native sharpness outside 0..150",
        ),
        (
            |r| r.clarity = -101,
            prefix,
            "native clarity outside -100..100",
        ),
        (
            |r| r.mid_range_sharpening = 5.25,
            prefix,
            "native mid-range sharpening outside -5..5",
        ),
        (
            |r| r.mid_range_sharpening = f64::NAN,
            prefix,
            "native mid-range sharpening outside -5..5",
        ),
        (
            |r| r.name = "Twenty characters ok".into(),
            prefix,
            "native text exceeds 19 bytes",
        ),
        (
            |r| r.name = "Caf\u{e9}".into(),
            prefix,
            "native text edits currently require printable ASCII without NUL",
        ),
        (
            |r| r.description = "bad\0value".into(),
            prefix,
            "NP3 description must be valid UTF-8 without NUL",
        ),
        // The first problem in Go's order is the one that is reported.
        (
            |r| (r.contrast, r.red.hue) = (101, 101),
            prefix,
            "native scalar tag 0x1900 outside -100..100",
        ),
        (
            |r| (r.name, r.red.hue) = ("Caf\u{e9}".into(), 99),
            edit,
            other,
        ),
    ];
    for (change, prefix, reason) in cases {
        let mut r = np3::parse(&data).unwrap();
        change(&mut r);
        assert_eq!(refusal(&r), format!("{prefix}{reason}"));
    }

    // Record 0x1900 becomes an unknown one, so contrast has no place.
    let at = (0..data.len())
        .find(|&i| data[i..].starts_with(&[0, 0, 0x19, 0, 0, 0, 0, 2]))
        .unwrap();
    let mut missing = data.clone();
    missing[at + 1] = 0x77;
    let mut r = np3::parse(&missing).unwrap();
    r.contrast = 23;
    assert_eq!(
        refusal(&r),
        format!("{edit}scalar tag 0x1900 has no supported two-byte representation")
    );
    let mut nameless = data;
    nameless[17] = 0x77;
    let mut r = np3::parse(&nameless).unwrap();
    r.name = "New".into();
    assert_eq!(
        refusal(&r),
        format!("{edit}name field is not a 20-byte slot")
    );
}

#[test]
fn malformed_documents_do_not_fall_back_to_guessing() {
    let data = fixture(0);
    let change = |edit: fn(&mut Vec<u8>)| {
        let mut b = data.clone();
        edit(&mut b);
        b
    };
    for (bad, reason) in [
        (
            data[..data.len() - 1].to_vec(),
            "truncated or excessive tag headers",
        ),
        (data[..data.len() - 4].to_vec(), "missing zero footer"),
        (change(|b| b.push(0)), "trailing bytes after footer"),
        (
            change(|b| b[AT + 4..AT + 8].fill(255)),
            "tag length exceeds remaining bytes",
        ),
        (
            change(|b| b[AT + 8] = b'X'),
            "unsupported native gamma record",
        ),
        (
            change(|b| b[AT + 16] = 21),
            "graphical point count outside 2..20",
        ),
        (
            change(|b| b[AT + 16] = 1),
            "graphical point count outside 2..20",
        ),
        (
            change(|b| b[AT + 19] = b[AT + 17]),
            "graphical X coordinates must increase strictly",
        ),
        (insert(&data, AT, 0x1900, &[128, 1]), "duplicate tag"),
    ] {
        let want = format!("parse NP3: native NCP0310: {reason}");
        assert_eq!(np3::parse(&bad).unwrap_err(), want);
        assert_eq!(np3::inspect_native_curve(&bad).err(), Some(want));
    }
}

#[test]
fn unknown_records_move_and_survive() {
    let data = fixture(0);
    let extra = insert(&data, AT, 0xfeed, &[9, 8, 7, 6]);
    let mut r = np3::parse(&extra).unwrap();
    r.description = "Synthetic".into();
    let saved = np3::generate(&r).unwrap();
    assert_eq!(records(&saved)[&0xfeed], [9, 8, 7, 6]);
    assert_eq!(records(&saved)[&GAMMA], records(&data)[&GAMMA]);

    // Before every setting, which defeats reading at fixed positions.
    let data = fixture(1);
    let moved = insert(&data, 44, 0xfeed, &[1, 2, 3, 4]);
    let (mut before, mut after) = (np3::parse(&data).unwrap(), np3::parse(&moved).unwrap());
    let mut edited = after.clone();
    assert_eq!(np3::generate(&after).unwrap(), moved);
    before.format_specific_binary.clear();
    after.format_specific_binary.clear();
    assert_eq!(before, after);
    edited.contrast = 23;
    let saved = np3::generate(&edited).unwrap();
    assert_eq!(np3::parse(&saved).unwrap().contrast, 23);
}

#[test]
fn curve_settings_and_samples_are_inspected_raw() {
    for (i, &(name, _, count)) in FIXTURES.iter().enumerate() {
        let data = fixture(i);
        let g = records(&data)[&GAMMA];
        let c = np3::inspect_native_curve(&data).unwrap().unwrap();
        assert_eq!(usize::from(c.point_count), count, "{name}");
        assert_eq!([c.input, c.output, c.scalar].concat(), g[2..8], "{name}");
        let stored: Vec<_> = (g[64..].as_chunks::<2>().0.iter())
            .map(|w| u16::from_be_bytes(*w))
            .collect();
        assert_eq!(c.samples[..], stored, "{name}");
    }
    let mut data = fixture(0);
    data[AT + 10..AT + 16].copy_from_slice(&[0, 255, 64, 192, 2, 50]);
    // Samples can use all 16 bits.
    data[AT + 72..AT + 76].copy_from_slice(&[0x12, 0x34, 0xfe, 0xdc]);
    data[AT + 584..AT + 586].fill(255);
    let c = np3::inspect_native_curve(&data).unwrap().unwrap();
    let want = [0., 1., 64. / 255., 192. / 255., 2.5];
    for (got, want) in c.requested_settings().into_iter().zip(want) {
        assert!((got - want).abs() < 1e-12, "{got} {want}");
    }
    assert_eq!(
        [c.samples[0], c.samples[1], c.samples[256]],
        [0x1234, 0xfedc, 0xffff]
    );
}

#[test]
fn files_without_a_curve_record_are_not_native() {
    let mut untagged = vec![0; 480];
    untagged[..3].copy_from_slice(b"NCP");
    assert!(np3::inspect_native_curve(&untagged).unwrap().is_none());
    // Long enough to hold a curve, but only a comment.
    for size in [0, 254, 255, 256] {
        let data = np3::generate(&UniversalRecipe {
            description: "x".repeat(size),
            ..Default::default()
        })
        .unwrap();
        assert!(np3::inspect_native_curve(&data).unwrap().is_none());
        assert!(np3::parse(&data).unwrap().point_curve.is_empty());
    }
}
