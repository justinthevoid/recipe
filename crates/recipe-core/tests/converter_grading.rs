//! Canonical color grading, visual calibration and round trips.
//! Ported from internal/converter: canonical_grading_options_test.go,
//! color_stage_test.go, color_stage_balanced_test.go, converter_test.go, roundtrip_test.go.
#![forbid(unsafe_code)]
#[path = "support/native.rs"]
mod native;

use native::{colors, curved, graded, zone};
use recipe_core::{
    ConvertOptions,
    Format::{Np3, Xmp},
    UniversalRecipe, convert, convert_with_options as with, convert_with_options_report as report,
    models::ColorGrading,
    np3, xmp,
};

fn mode(name: &str) -> ConvertOptions<'_> {
    ConvertOptions {
        xmp_visual_calibration_mode: name,
        ..Default::default()
    }
}
fn raw() -> ConvertOptions<'static> {
    ConvertOptions {
        disable_xmp_visual_calibration: true,
        ..Default::default()
    }
}
fn grade(data: &[u8]) -> ColorGrading {
    np3::parse(data).unwrap().color_grading.unwrap()
}

#[test]
fn canonical_grading_survives_both_directions() {
    let write = |cg: ColorGrading| {
        np3::generate(&UniversalRecipe {
            color_grading: Some(cg),
            xmp_canonical_color_grading: true,
            ..Default::default()
        })
        .unwrap()
    };
    let bright = ColorGrading {
        highlights: zone(200, 0, -20),
        midtone: zone(50, 0, 75),
        shadows: zone(195, 0, -15),
        ..Default::default()
    };
    let wheels = ColorGrading {
        highlights: zone(200, 4, 0),
        shadows: zone(195, 12, 0),
        balance: 10,
        ..Default::default()
    };
    for (input, want) in [
        (graded(false), wheels),
        (write(Default::default()), Default::default()),
        (write(bright), bright),
    ] {
        assert_eq!(grade(&input), want);
        let options = ConvertOptions {
            xmp_canonical_grading_export: true,
            ..raw()
        };
        let (packet, notes) = report(&input, Np3, Xmp, options).unwrap();
        assert_eq!(
            notes,
            "Experimental canonical Adobe color-grading export; rendered Nikon/Adobe parity is not established. XMP visual calibration is disabled for this export."
        );
        let r = xmp::parse_with_options(&packet, true).unwrap();
        assert_eq!(r.color_grading, Some(want));
        assert!(r.xmp_canonical_color_grading);
        assert_eq!(
            [
                r.split_highlight_hue,
                r.split_highlight_saturation,
                r.split_shadow_hue,
                r.split_shadow_saturation
            ],
            [0; 4]
        );
        let options = ConvertOptions {
            xmp_canonical_grading_import: true,
            ..Default::default()
        };
        let (back, notes) = report(&packet, Xmp, Np3, options).unwrap();
        assert_eq!(grade(&back), want);
        assert_eq!(
            notes,
            "Experimental canonical Adobe color-grading import; rendered Nikon/Adobe parity is not established."
        );
    }
}

#[test]
fn canonical_export_changes_only_the_report() {
    let input = graded(false);
    let optics = || ConvertOptions {
        xmp_auto_lateral_ca: Some(true),
        xmp_lens_profile_enable: Some(true),
        ..mode("color-stage-balanced")
    };
    for (plain, strict, note) in [
        (mode(""), mode(""), r#"selection "auto" is unchanged."#),
        (raw(), raw(), "calibration is disabled for this export."),
        (
            optics(),
            optics(),
            r#"selection "color-stage-balanced" is unchanged."#,
        ),
    ] {
        let expected = with(&input, Np3, Xmp, plain).unwrap();
        let strict = ConvertOptions {
            xmp_canonical_grading_export: true,
            ..strict
        };
        let (bytes, notes) = report(&input, Np3, Xmp, strict).unwrap();
        assert!(bytes == expected);
        assert!(notes.ends_with(note), "{notes}");
        let text = String::from_utf8(bytes).unwrap();
        assert!(!text.contains("crs:ColorGradeHighlightHue="));
        assert!(!text.contains("crs:ColorGradeShadowHue="));
    }
    let direct = xmp::generate(&np3::parse(&input).unwrap()).unwrap();
    assert!(with(&input, Np3, Xmp, raw()).unwrap() == direct);
}

#[test]
fn canonical_failures_name_their_step() {
    let packet = |attrs: &str| {
        format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:SplitToningHighlightHue="200" crs:SplitToningHighlightSaturation="4" crs:SplitToningShadowSaturation="12" {attrs}/></rdf:RDF></x:xmpmeta>"#
        )
    };
    let import = |attrs: &str| {
        let options = ConvertOptions {
            xmp_canonical_grading_import: true,
            ..Default::default()
        };
        with(packet(attrs).as_bytes(), Xmp, Np3, options)
    };
    let hue = r#"crs:SplitToningShadowHue="195""#;
    import(hue).unwrap();
    for bad in [
        String::new(),
        format!("{hue} {hue}"),
        format!(r#"{hue} crs:ColorGradeHighlightSat="0""#),
    ] {
        let e = import(&bad).unwrap_err();
        assert!(e.starts_with("parse xmp: "), "{e}");
    }
    // Adobe's wheels have no negative saturation.
    for i in 0..3 {
        let mut cg = ColorGrading::default();
        *[&mut cg.highlights, &mut cg.midtone, &mut cg.shadows][i] = zone(50, -1, 0);
        let source = np3::generate(&UniversalRecipe {
            color_grading: Some(cg),
            ..Default::default()
        })
        .unwrap();
        let strict = ConvertOptions {
            xmp_canonical_grading_export: true,
            ..raw()
        };
        let e = with(&source, Np3, Xmp, strict).unwrap_err();
        assert!(e.starts_with("generate xmp: "), "{e}");
        with(&source, Np3, Xmp, raw()).unwrap();
    }
}

#[test]
fn auto_calibration_is_the_default() {
    let mut inputs = vec![
        (graded(true), "basic-soft"),
        (graded(false), "tone-hsl-soft"),
    ];
    inputs.extend(
        curved()
            .into_iter()
            .map(|(_, data)| (data, "tone-hsl-soft")),
    );
    for (input, expected) in &inputs {
        let default = convert(input, Np3, Xmp).unwrap();
        let apply = ConvertOptions {
            apply_xmp_visual_calibration: true,
            ..Default::default()
        };
        for options in [apply, mode("auto"), mode(expected)] {
            let (bytes, notes) = report(input, Np3, Xmp, options).unwrap();
            assert!(bytes == default);
            assert_eq!(notes, "");
        }
    }
    let heavy = convert(&inputs[0].0, Np3, Xmp).unwrap();
    assert!(heavy != with(&inputs[0].0, Np3, Xmp, mode("tone-hsl-soft")).unwrap());
    assert!(heavy != with(&inputs[0].0, Np3, Xmp, raw()).unwrap());
    // Six and nine authored points no longer meet the pointcurve-soft selectors.
    for i in [2, 6] {
        let input = &inputs[i].0;
        let soft = with(input, Np3, Xmp, mode("pointcurve-soft")).unwrap();
        assert!(convert(input, Np3, Xmp).unwrap() != soft);
    }
}

#[test]
fn calibration_that_does_not_fit_is_reported() {
    let input = graded(false);
    let plain = with(&input, Np3, Xmp, raw()).unwrap();
    for (name, note) in [
        (
            "heavy-flexible-color",
            "heavy-flexible-color selector did not match recipe traits",
        ),
        (
            "hsl-color-restore",
            "hsl-color-restore selector did not match recipe traits",
        ),
        ("mystery", r#"unknown mode "mystery""#),
    ] {
        let (bytes, notes) = report(&input, Np3, Xmp, mode(name)).unwrap();
        assert!(bytes == plain);
        assert_eq!(notes, format!("XMP visual calibration skipped: {note}"));
    }
}

#[test]
fn color_stage_halves_hues_and_balanced_halves_luminance() {
    let parse = |input: &[u8], options| {
        let (bytes, notes) = report(input, Np3, Xmp, options).unwrap();
        assert_eq!(notes, "");
        xmp::parse(&bytes).unwrap()
    };
    // Rounds halves away from zero.
    let half = |n: i64| (n + n.signum()) / 2;
    for heavy in [false, true] {
        let input = graded(heavy);
        let mut want = parse(&input, mode(""));
        for c in colors(&mut want) {
            c.hue = half(c.hue)
        }
        assert_eq!(parse(&input, mode("color-stage-soft")), want);
        for c in colors(&mut want) {
            c.luminance = half(c.luminance)
        }
        assert_eq!(parse(&input, mode("color-stage-balanced")), want);
    }
    let (_, input) = &curved()[0];
    let mut want = parse(input, mode(""));
    want.xmp_point_curve_refine_saturation = Some(0);
    for name in ["color-stage-soft", "color-stage-balanced"] {
        assert_eq!(parse(input, mode(name)), want);
    }
}

#[test]
fn np3_presets_survive_the_trip_through_xmp() {
    for data in [
        &include_bytes!("../../../internal/converter/testdata/np3/preset-1.np3")[..],
        include_bytes!("../../../internal/converter/testdata/np3/preset-2.np3"),
        include_bytes!("../../../internal/converter/testdata/np3/preset-3.np3"),
        include_bytes!("../../../internal/converter/testdata/np3/preset-4.np3"),
    ] {
        let mut first = np3::parse(data).unwrap();
        let packet = xmp::parse(&with(data, Np3, Xmp, raw()).unwrap()).unwrap();
        let mut last = np3::parse(&np3::generate(&packet).unwrap()).unwrap();
        let near = |a: i64, b: i64, limit: i64| assert!((a - b).abs() <= limit, "{a} {b}");
        near(first.saturation, last.saturation, 1);
        near(first.clarity, last.clarity, 3);
        for (a, b) in colors(&mut first).into_iter().zip(colors(&mut last)) {
            near(a.hue, b.hue, 1);
            near(a.saturation, b.saturation, 1);
            near(a.luminance, b.luminance, 1);
        }
        let tone = |r: &UniversalRecipe| [r.contrast, r.highlights, r.shadows, r.whites, r.blacks];
        if last.point_curve.is_empty() {
            for (a, b) in tone(&first).into_iter().zip(tone(&last)) {
                near(a, b, 1)
            }
        } else {
            // A master curve replaces the five tone sliders.
            assert_eq!(last.point_curve, packet.point_curve);
            assert_eq!(tone(&last), [0; 5]);
        }
    }
}

#[test]
fn xmp_presets_keep_what_np3_can_store() {
    for data in [
        &include_bytes!("../../../internal/converter/testdata/xmp/preset-1.xmp")[..],
        include_bytes!("../../../internal/converter/testdata/xmp/preset-2.xmp"),
        include_bytes!("../../../internal/converter/testdata/xmp/preset-3.xmp"),
    ] {
        let mut first = xmp::parse(data).unwrap();
        let stored = np3::parse(&convert(data, Xmp, Np3).unwrap()).unwrap();
        let mut last =
            xmp::parse(&with(&np3::generate(&stored).unwrap(), Np3, Xmp, raw()).unwrap()).unwrap();
        // Tolerances of the Go test.
        let near = |a: i64, b: i64, limit: i64| assert!((a - b).abs() <= limit, "{a} {b}");
        assert_eq!(last.exposure, 0.);
        if first.is_gray() {
            assert_eq!(last.saturation, -100);
        } else {
            near(first.saturation, last.saturation, 20);
        }
        if first.clarity.abs() <= 70 {
            near(first.clarity, last.clarity, 3)
        }
        if (0..=90).contains(&first.sharpness) {
            near(first.sharpness, last.sharpness, 10)
        }
        if stored.point_curve.is_empty() {
            near(first.contrast, last.contrast, 35);
            near(first.highlights, last.highlights, 1);
            near(first.shadows, last.shadows, 1);
            near(first.whites, last.whites, 1);
            near(first.blacks, last.blacks, 10);
        } else {
            assert_eq!(stored.point_curve, first.point_curve);
            assert_eq!(last.point_curve, first.point_curve);
            assert_eq!(
                [
                    last.contrast,
                    last.highlights,
                    last.shadows,
                    last.whites,
                    last.blacks
                ],
                [0; 5]
            );
        }
        for (a, b) in colors(&mut first).into_iter().zip(colors(&mut last)) {
            near(a.hue, b.hue, 50);
            near(a.saturation, b.saturation, 25);
            near(a.luminance, b.luminance, 5);
        }
    }
}
