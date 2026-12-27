//! Reading and writing of new NP3 files. Same cases as Go's np3_test.go,
//! edge_cases_test.go, offsets_test.go, records_test.go and
//! canonical_color_grading_test.go.
#![forbid(unsafe_code)]

mod support;
use recipe_core::{
    UniversalRecipe,
    models::{CameraProfile, ColorAdjustment, ColorGrading, ColorGradingZone, ToneCurvePoint},
    np3,
};
use support::Sequence;

const CONTRAST: usize = 272;
const SHADOWS_HUE: usize = 368;

fn blank(len: usize) -> Vec<u8> {
    let mut data = vec![0; len];
    data[..3.min(len)].copy_from_slice(&b"NCP"[..3.min(len)]);
    data
}
fn save(r: &UniversalRecipe) -> UniversalRecipe {
    np3::parse(&np3::generate(r).unwrap()).unwrap()
}
fn has(data: &[u8], text: &[u8]) -> bool {
    data.windows(text.len()).any(|w| w == text)
}
fn point(input: i64, output: i64) -> ToneCurvePoint {
    ToneCurvePoint { input, output }
}

#[test]
fn header_errors_match_go() {
    let small = "parse NP3: np3: file too small or truncated";
    let magic = "parse NP3: np3: invalid magic bytes or corrupted header";
    let large = "parse NP3: np3: file exceeds 1MB capacity limit";
    for (len, want) in [
        (0, Some(small)),
        (2, Some(small)),
        (299, Some(small)),
        (300, None),
        (1 << 20, None),
        ((1 << 20) + 1, Some(large)),
    ] {
        assert_eq!(np3::parse(&blank(len)).err().as_deref(), want, "{len}");
    }
    for i in 0..3 {
        let mut data = blank(480);
        data[i] ^= 1;
        assert_eq!(np3::parse(&data).unwrap_err(), magic);
    }
}

#[test]
fn sliders_keep_their_limits() {
    let r = save(&UniversalRecipe {
        sharpness: 150,
        contrast: 100,
        saturation: -100,
        clarity: -100,
        mid_range_sharpening: 5.,
        // NP3 has no exposure.
        exposure: 1.,
        ..Default::default()
    });
    assert_eq!((r.sharpness, r.contrast, r.saturation), (150, 100, -100));
    assert_eq!(
        (r.clarity, r.mid_range_sharpening, r.exposure),
        (-100, 5., 0.)
    );
    // Beyond the limits, and far beyond them.
    for (n, f) in [(1000, 1e300), (i64::MAX, f64::INFINITY)] {
        let r = |n, f| UniversalRecipe {
            sharpness: n,
            contrast: n,
            blacks: n,
            saturation: n,
            clarity: n,
            dehaze: n,
            vibrance: n,
            mid_range_sharpening: f,
            red: ColorAdjustment {
                hue: n,
                ..Default::default()
            },
            ..Default::default()
        };
        let high = save(&r(n, f));
        assert_eq!((high.sharpness, high.contrast), (150, 100));
        assert_eq!((high.blacks, high.saturation), (-100, 100));
        assert_eq!((high.clarity, high.mid_range_sharpening), (100, 5.));
        let low = save(&r(-n, -f));
        assert_eq!((low.sharpness, low.contrast), (0, -100));
        assert_eq!((low.blacks, low.saturation), (100, -100));
        assert_eq!((low.clarity, low.mid_range_sharpening), (-100, -5.));
    }
}

#[test]
fn every_quarter_step_and_hue_reads_back() {
    for i in -20..=20 {
        let value = f64::from(i) / 4.;
        let r = save(&UniversalRecipe {
            mid_range_sharpening: value,
            ..Default::default()
        });
        assert_eq!(r.mid_range_sharpening, value);
    }
    for hue in -10..=500 {
        let mut r = UniversalRecipe::default();
        r.color_grading.get_or_insert_default().shadows = ColorGradingZone {
            hue,
            chroma: 20,
            brightness: 0,
        };
        let mut data = np3::generate(&r).unwrap();
        let want = hue.clamp(0, 360);
        let bytes = [128 | (want >> 8) as u8, want as u8];
        assert_eq!(data[SHADOWS_HUE..SHADOWS_HUE + 2], bytes);
        // The top four bits are not part of the hue.
        data[SHADOWS_HUE] |= 0xf0;
        let got = np3::parse(&data).unwrap().color_grading.unwrap();
        assert_eq!(got.shadows.hue, want);
    }
}

#[test]
fn a_new_file_has_the_standard_size_and_profile() {
    let r = UniversalRecipe::default();
    let data = np3::generate(&r).unwrap();
    assert_eq!(data.len(), 480);
    assert!(has(&data, b"Imported preset."));
    let r = UniversalRecipe {
        camera_profile_name: "Nikon Z f".into(),
        ..r
    };
    assert_eq!(save(&r).camera_profile_name, "Camera Flexible Color");
}

#[test]
fn camera_calibration_moves_the_nearest_colors() {
    let color = |hue, saturation, luminance| ColorAdjustment {
        hue,
        saturation,
        luminance,
    };
    let r = save(&UniversalRecipe {
        red: color(-5, -3, 5),
        blue: color(0, -3, 3),
        green: color(0, 95, 0),
        camera_profile: CameraProfile {
            red_hue: 10,
            green_saturation: 20,
            blue_hue: 20,
            blue_saturation: -9,
            ..Default::default()
        },
        ..Default::default()
    });
    // Half for the primary, a quarter for its neighbor, rounded towards zero.
    assert_eq!((r.red, r.orange), (color(0, -3, 5), color(2, 0, 0)));
    assert_eq!((r.green, r.yellow), (color(0, 100, 0), color(0, 5, 0)));
    assert_eq!((r.blue, r.aqua), (color(10, -7, 3), color(5, -2, 0)));
    assert_eq!((r.purple, r.magenta), Default::default());
}

#[test]
fn names_fill_nineteen_bytes_at_most() {
    let star = "\u{1f31f}";
    for (name, want) in [
        ("", ""),
        ("abcdefghijklmnopqrs", "abcdefghijklmnopqrs"),
        ("abcdefghijklmnopqrstuvwxyz", "abcdefghijklmnopqrs"),
        // A character that does not fit is left out whole.
        (&star.repeat(6), &star.repeat(4)),
        ("abcdefghijklmnopqr\u{e9}", "abcdefghijklmnopqr"),
        ("abcdefghijklmnopq\u{4e2d}", "abcdefghijklmnopq"),
        ("abcdefghijklmnop\u{4e2d}", "abcdefghijklmnop\u{4e2d}"),
    ] {
        let data = np3::generate(&UniversalRecipe {
            name: name.into(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(np3::parse(&data).unwrap().name, want);
        assert_eq!(data[43], 0, "{name}");
    }
    // Without records the name still ends at a NUL.
    let mut data = blank(500);
    data[3..7].copy_from_slice(&[2, 0x10, 0, 0]);
    data[20..29].copy_from_slice(b"Test\0More");
    assert_eq!(np3::parse(&data).unwrap().name, "Test");
}

#[test]
fn curves_replace_the_five_tone_sliders() {
    let mut r = UniversalRecipe {
        contrast: 17,
        saturation: 23,
        point_curve: vec![
            point(300, 260),
            point(0, 10),
            point(-5, -1),
            point(128, 180),
        ],
        ..Default::default()
    };
    let data = np3::generate(&r).unwrap();
    assert_eq!([272, 282, 292, 302, 312].map(|i| data[i]), [1; 5]);
    let got = np3::parse(&data).unwrap();
    assert_eq!(
        got.point_curve,
        [point(0, 0), point(128, 180), point(255, 255)]
    );
    assert_eq!(got.saturation, 23);

    // 256 points become 20, with both ends and the peak.
    r.point_curve = (0..256).map(|i| point(i, i)).collect();
    r.point_curve[127].output = 220;
    let got = save(&r).point_curve;
    assert_eq!(got.len(), 20);
    assert_eq!((got[0], got[19]), (point(0, 0), point(255, 255)));
    assert!(got.contains(&point(127, 220)));

    // One input is no curve, and neither is the linear default.
    for points in [
        vec![point(0, 0), point(0, 150)],
        vec![point(0, 0), point(128, 128), point(255, 255)],
    ] {
        r.point_curve = points;
        let data = np3::generate(&r).unwrap();
        assert_eq!(data[CONTRAST], 145);
        assert!(!has(&data, b"I0"));
    }
}

#[test]
fn text_is_never_read_as_a_curve() {
    let text = "BI0".repeat(85);
    let r = save(&UniversalRecipe {
        name: "Neutral".into(),
        sharpness: 38,
        description: text.clone(),
        ..Default::default()
    });
    assert_eq!(r.description, text);
    assert_eq!((r.contrast, r.saturation), (0, 0));
    assert!(r.point_curve.is_empty());
    let preset = include_bytes!("../../../internal/formats/np3/testdata/preset-1.np3");
    assert!(np3::parse(preset).unwrap().point_curve.is_empty());
}

fn wheels(chroma: [i64; 3]) -> ColorGrading {
    let zone = |hue, chroma, brightness| ColorGradingZone {
        hue,
        chroma,
        brightness,
    };
    ColorGrading {
        highlights: zone(200, chroma[0], -20),
        midtone: zone(50, chroma[1], 75),
        shadows: zone(195, chroma[2], -15),
        ..Default::default()
    }
}
fn graded(grading: ColorGrading, canonical: bool, split: [i64; 4]) -> UniversalRecipe {
    UniversalRecipe {
        color_grading: Some(grading),
        xmp_canonical_color_grading: canonical,
        split_highlight_hue: split[0],
        split_highlight_saturation: split[1],
        split_shadow_hue: split[2],
        split_shadow_saturation: split[3],
        ..Default::default()
    }
}

#[test]
fn canonical_grading_is_written_as_declared() {
    let synthetic = wheels([4, 10, 12]);
    let split = [200, 4, 195, 12];
    for (grading, split) in [
        (ColorGrading::default(), [0; 4]),
        (wheels([0; 3]), [0; 4]),
        (synthetic, [0; 4]),
        // The same values as Split Toning are neither scaled nor blended.
        (synthetic, split),
    ] {
        let r = graded(grading, true, split);
        assert_eq!(save(&r).color_grading, Some(grading));
    }
    for (grading, split) in [
        (None, [0; 4]),
        (Some(synthetic), [200, 0, 0, 0]),
        (Some(synthetic), [201, 4, 195, 12]),
        (Some(synthetic), [200, 4, 195, 11]),
    ] {
        let mut r = graded(synthetic, true, split);
        r.color_grading = grading;
        // This is checked before the stored file is.
        r.format_specific_binary
            .insert("np3_raw".into(), b"invalid".to_vec());
        let error = np3::generate(&r).unwrap_err();
        assert!(error.contains("canonical XMP color grading"), "{error}");
    }
    for (balance, want) in [(0, 25), (-10, -10)] {
        let mut r = graded(
            ColorGrading {
                balance,
                ..synthetic
            },
            true,
            [0; 4],
        );
        r.split_balance = 25;
        let got = save(&r).color_grading.unwrap();
        assert_eq!((got.balance, got.blending), (want, 0));
    }
}

#[test]
fn other_grading_keeps_the_older_rules() {
    let split = [200, 4, 195, 12];
    let zone = |hue, chroma| ColorGradingZone {
        hue,
        chroma,
        brightness: 0,
    };
    for (grading, split, want) in [
        // Without chroma a wheel is unset.
        (wheels([0; 3]), [0; 4], ColorGrading::default()),
        // Split Toning is scaled by 0.32.
        (
            wheels([0; 3]),
            split,
            ColorGrading {
                highlights: zone(200, 1),
                shadows: zone(195, 3),
                blending: 50,
                ..Default::default()
            },
        ),
        (
            wheels([4, 10, 12]),
            split,
            ColorGrading {
                blending: 50,
                ..wheels([4, 10, 12])
            },
        ),
    ] {
        let r = graded(grading, false, split);
        assert_eq!(save(&r).color_grading, Some(want));
    }
}

#[test]
fn incremental_white_balance_tints_both_kinds_of_grading() {
    // The hue is the direction of the shift, the chroma half of it.
    for (temperature, tint, hue, chroma) in [(20, 0, 40, 10), (0, -15, 120, 7)] {
        for canonical in [true, false] {
            let mut r = graded(ColorGrading::default(), canonical, [0; 4]);
            (r.incremental_temperature, r.incremental_tint) = (temperature, tint);
            let got = save(&r).color_grading.unwrap();
            for zone in [got.highlights, got.midtone, got.shadows] {
                // Cutting off the angle can lose a degree.
                assert!((hue - 1..=hue).contains(&zone.hue), "{zone:?}");
                assert!((chroma - 1..=chroma).contains(&zone.chroma), "{zone:?}");
            }
            assert_eq!(got.blending, 50);
        }
    }
    let both = [true, false].map(|canonical| {
        let mut r = graded(ColorGrading::default(), canonical, [0; 4]);
        (r.incremental_temperature, r.incremental_tint) = (-12, 9);
        save(&r).color_grading.unwrap()
    });
    assert_eq!(both[0], both[1]);
}

/// Damaged files are refused or read, and an unedited save returns them as they
/// were. This never panics.
#[test]
fn damaged_files_are_safe() {
    let files = [
        &include_bytes!("../../../internal/formats/np3/testdata/preset-1.np3")[..],
        include_bytes!("../../../internal/formats/np3/testdata/preset-4.NP3"),
        include_bytes!("../../../internal/formats/np3/testdata/grading-84.np3"),
        include_bytes!("../../../internal/formats/np3/testdata/history/8d9b2c7-full.np3"),
        include_bytes!("../../../internal/formats/np3/testdata/ssssota/comment-a-tonecurve.NP3"),
    ];
    let mut random = Sequence(9);
    let mut read = 0;
    for _ in 0..20_000 {
        let mut data = files[random.next(files.len() as i64) as usize].to_vec();
        for _ in 0..=random.next(3) {
            let at = random.next(data.len() as i64) as usize;
            match random.next(5) {
                0 => data.truncate(at.max(300)),
                1 => drop(data.splice(at..at, [0; 3])),
                2 => drop(data.drain(at..(at + 5).min(data.len()))),
                3 if at + 4 <= data.len() => {
                    let word = [0, 2, 0x10100, 700, 0x7fff_ffff, u32::MAX];
                    let word = word[random.next(6) as usize];
                    data[at..at + 4].copy_from_slice(&word.to_be_bytes());
                }
                _ => data[at] = random.next(256) as u8,
            }
        }
        let Ok(mut r) = np3::parse(&data) else {
            continue;
        };
        read += 1;
        assert!(np3::generate(&r).unwrap() == data);
        r.contrast = 23;
        r.description = "Edited \u{1f31f}".into();
        if let Ok(saved) = np3::generate(&r) {
            let got = np3::parse(&saved).unwrap();
            assert_eq!((got.contrast, got.description), (23, r.description));
        }
    }
    assert!(read > 5_000, "{read}");
}
