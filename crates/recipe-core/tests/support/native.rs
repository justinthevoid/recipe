//! Synthetic NP3 inputs shared by the converter tests, built like the Go ones.
#![allow(dead_code)]
use recipe_core::{UniversalRecipe, models::*, np3};

pub fn point(input: i64, output: i64) -> ToneCurvePoint {
    ToneCurvePoint { input, output }
}
pub fn hsl(hue: i64, saturation: i64, luminance: i64) -> ColorAdjustment {
    ColorAdjustment {
        hue,
        saturation,
        luminance,
    }
}
pub fn zone(hue: i64, chroma: i64, brightness: i64) -> ColorGradingZone {
    ColorGradingZone {
        hue,
        chroma,
        brightness,
    }
}

/// A graded preset. The heavy one meets the "basic-soft" selector.
pub fn graded(heavy: bool) -> Vec<u8> {
    let mut r = UniversalRecipe {
        name: "Synthetic".into(),
        contrast: 24,
        red: hsl(-13, 7, 15),
        xmp_canonical_color_grading: true,
        color_grading: Some(ColorGrading {
            highlights: zone(200, 4, 0),
            shadows: zone(195, 12, 0),
            balance: 10,
            ..Default::default()
        }),
        ..Default::default()
    };
    if heavy {
        (r.contrast, r.highlights) = (65, 60);
        r.red.saturation = 92;
        r.green = hsl(0, 93, 42);
        r.blue = hsl(0, 94, -43);
    }
    np3::generate(&r).unwrap()
}

macro_rules! np3_fixture {
    ($name:literal) => {
        (
            $name,
            include_bytes!(concat!("../../../../internal/formats/np3/testdata/", $name)),
        )
    };
}
const FIXTURES: [(&str, &[u8]); 5] = [
    np3_fixture!("preset-3.np3"),
    np3_fixture!("bi0-curve-offset.np3"),
    np3_fixture!("preset-2.np3"),
    np3_fixture!("preset-4.NP3"),
    np3_fixture!("densify-curves-input.np3"),
];

const RED: usize = 0x14c;
const BLUE: usize = 0x15b;

/// Start of the 578-byte gamma record, the last one in each fixture.
pub fn gamma(data: &[u8]) -> usize {
    data.len() - 4 - 578
}

/// Presets with a native graphical curve. The first has six points, the last
/// nine, and four of them have range or scalar bytes that are not neutral.
pub fn curved() -> Vec<(&'static str, Vec<u8>)> {
    let basic = graded(false);
    FIXTURES
        .into_iter()
        .map(|(name, bytes)| {
            let mut data = bytes.to_vec();
            let g = gamma(&data);
            if name != "preset-2.np3" {
                data[g + 4] = 3
            }
            let points: &[u8] = match name {
                "preset-3.np3" => &[6, 1, 8, 40, 30, 80, 76, 120, 130, 180, 187, 255, 255],
                "densify-curves-input.np3" => &[
                    9, 0, 5, 24, 14, 48, 25, 76, 60, 98, 90, 123, 130, 154, 170, 220, 236, 255, 255,
                ],
                _ => return (name, data),
            };
            data[g + 8..][..points.len()].copy_from_slice(points);
            data[62..64].fill(0);
            // Contrast, highlights, shadows, white level and black level.
            for at in [0x110, 0x11a, 0x124, 0x12e, 0x138] {
                data[at] = 128
            }
            data[332..360].fill(128);
            data[368..388].copy_from_slice(&basic[368..388]);
            if name == "preset-3.np3" {
                (data[RED + 1], data[BLUE + 1]) = (183, 183);
                data[368..388].copy_from_slice(&[
                    0, 0, 128, 128, 0, 0, 128, 128, 0, 0, 128, 128, 0, 0, 0, 0, 128, 128, 0, 0,
                ])
            } else {
                (data[RED + 1], data[RED + 2]) = (208, 178)
            }
            (name, data)
        })
        .collect()
}

pub fn colors(r: &mut UniversalRecipe) -> [&mut ColorAdjustment; 8] {
    [
        &mut r.red,
        &mut r.orange,
        &mut r.yellow,
        &mut r.green,
        &mut r.aqua,
        &mut r.blue,
        &mut r.purple,
        &mut r.magenta,
    ]
}
