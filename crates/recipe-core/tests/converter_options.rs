//! Format detection, option conflicts, errors and warnings of the converter.
//! Ported from internal/converter: converter_test.go, optics_options_test.go,
//! canonical_grading_options_test.go, conversion_report_warnings_test.go, v5_test.go.
#![forbid(unsafe_code)]
#[path = "support/native.rs"]
mod native;

use native::graded;
use recipe_core::{
    ConvertOptions,
    Format::{self, Np3, Xmp},
    convert, convert_with_options as with, convert_with_options_report as report, np3, xmp,
};

fn packet(attrs: &str, body: &str) -> String {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" {attrs}>{body}</rdf:Description></rdf:RDF></x:xmpmeta>"#
    )
}
fn curve(channel: &str, middle: i64) -> String {
    format!(
        "<crs:ToneCurvePV2012{channel}><rdf:Seq><rdf:li>0, 0</rdf:li><rdf:li>128, {middle}</rdf:li><rdf:li>255, 255</rdf:li></rdf:Seq></crs:ToneCurvePV2012{channel}>"
    )
}
const IMPORT: ConvertOptions = ConvertOptions {
    xmp_canonical_grading_import: true,
    ..DEFAULT
};
const EXPORT: ConvertOptions = ConvertOptions {
    xmp_canonical_grading_export: true,
    ..DEFAULT
};
const V5: ConvertOptions = ConvertOptions {
    engine: "v5",
    ..DEFAULT
};
const DEFAULT: ConvertOptions = ConvertOptions {
    engine: "",
    flatten_curves: false,
    densify_curves: false,
    preserve_native_curve_points: false,
    apply_xmp_visual_calibration: false,
    disable_xmp_visual_calibration: false,
    xmp_visual_calibration_mode: "",
    xmp_canonical_grading_import: false,
    xmp_canonical_grading_export: false,
    xmp_auto_lateral_ca: None,
    xmp_lens_profile_enable: None,
};

#[test]
fn detects_formats_from_content() {
    let mut np3 = vec![0; 300];
    np3[..3].copy_from_slice(b"NCP");
    assert_eq!(Format::detect(&np3), Ok(Np3));
    assert_eq!(Format::detect(packet("", "").as_bytes()), Ok(Xmp));
    for bad in [
        &b""[..],
        b"random data that matches no format",
        b"NCP0",
        &np3[..299],
        b"<?xml version=\"1.0\"?><root/>",
    ] {
        assert_eq!(
            Format::detect(bad).unwrap_err(),
            format!(
                "unknown format: unable to detect from file content (size: {} bytes)",
                bad.len()
            )
        );
    }
    for (name, format) in [("np3", Np3), ("xmp", Xmp)] {
        assert_eq!(name.parse(), Ok(format));
        assert_eq!(format.name(), name);
    }
    assert_eq!(
        "NP3".parse::<Format>().unwrap_err(),
        r#"unsupported format: "NP3" (must be "np3" or "xmp")"#
    );
}

#[test]
fn damaged_input_names_the_parser() {
    let e = convert(b"NCP", Np3, Xmp).unwrap_err();
    assert!(e.starts_with("parse np3: "), "{e}");
    let e = convert(b"<?xml this is not valid xml", Xmp, Np3).unwrap_err();
    assert!(e.starts_with("parse xmp: "), "{e}");
    for to in [Np3, Xmp] {
        assert!(convert(b"", Np3, to).is_err());
        assert!(convert(b"", Xmp, to).is_err());
    }
}

// The input is not a preset, so the options must be refused before parsing.
#[test]
fn conflicting_options_fail_before_parsing() {
    let import = "canonical Adobe color-grading import requires XMP→NP3";
    let export = "canonical Adobe color-grading export requires NP3→XMP";
    let optics = "explicit Adobe optical corrections require NP3→XMP output";
    let raw = "raw parameter transfer cannot be combined with explicit visual calibration";
    let v5 = "engine v5 requires NP3→XMP without other conversion options";
    let raw_transfer = ConvertOptions {
        disable_xmp_visual_calibration: true,
        ..DEFAULT
    };
    let both = ConvertOptions {
        xmp_canonical_grading_export: true,
        ..IMPORT
    };
    for (from, to, options, message) in [
        (Np3, Xmp, IMPORT, import),
        (Np3, Np3, IMPORT, import),
        (Xmp, Xmp, IMPORT, import),
        (Xmp, Np3, EXPORT, export),
        (Np3, Np3, EXPORT, export),
        (Xmp, Xmp, EXPORT, export),
        (Np3, Xmp, both, import),
        (
            Xmp,
            Np3,
            ConvertOptions {
                xmp_canonical_grading_export: true,
                ..IMPORT
            },
            export,
        ),
        (
            Xmp,
            Np3,
            ConvertOptions {
                xmp_lens_profile_enable: Some(true),
                ..DEFAULT
            },
            optics,
        ),
        // An explicit "off" is a request too.
        (
            Np3,
            Np3,
            ConvertOptions {
                xmp_auto_lateral_ca: Some(false),
                ..DEFAULT
            },
            optics,
        ),
        // Go checks the optics first.
        (
            Xmp,
            Np3,
            ConvertOptions {
                xmp_auto_lateral_ca: Some(true),
                ..EXPORT
            },
            optics,
        ),
        (
            Np3,
            Xmp,
            ConvertOptions {
                apply_xmp_visual_calibration: true,
                disable_xmp_visual_calibration: true,
                ..DEFAULT
            },
            raw,
        ),
        (
            Np3,
            Xmp,
            ConvertOptions {
                xmp_visual_calibration_mode: "tone-soft",
                disable_xmp_visual_calibration: true,
                ..DEFAULT
            },
            raw,
        ),
        (
            Np3,
            Xmp,
            ConvertOptions {
                engine: "other",
                ..DEFAULT
            },
            r#"unknown engine "other""#,
        ),
        (
            Xmp,
            Np3,
            ConvertOptions {
                engine: "v3",
                ..DEFAULT
            },
            "engine v3 requires ConvertWithCard and a reverse model",
        ),
        (Xmp, Np3, V5, v5),
        (Np3, Np3, V5, v5),
        (
            Np3,
            Xmp,
            ConvertOptions {
                engine: "v5",
                ..raw_transfer
            },
            v5,
        ),
        (
            Np3,
            Xmp,
            ConvertOptions {
                densify_curves: true,
                ..V5
            },
            v5,
        ),
        (
            Np3,
            Xmp,
            ConvertOptions {
                flatten_curves: true,
                ..V5
            },
            v5,
        ),
        (
            Np3,
            Xmp,
            ConvertOptions {
                xmp_auto_lateral_ca: Some(false),
                ..V5
            },
            v5,
        ),
    ] {
        assert_eq!(
            report(b"malformed", from, to, options).unwrap_err(),
            format!("validate {}: {message}", to.name())
        );
    }
}

#[test]
fn source_curve_reference_refuses_other_modes() {
    let ok = || ConvertOptions {
        preserve_native_curve_points: true,
        disable_xmp_visual_calibration: true,
        ..DEFAULT
    };
    for (from, to, options) in [
        (
            Np3,
            Xmp,
            ConvertOptions {
                disable_xmp_visual_calibration: false,
                ..ok()
            },
        ),
        (
            Np3,
            Xmp,
            ConvertOptions {
                flatten_curves: true,
                ..ok()
            },
        ),
        (
            Np3,
            Xmp,
            ConvertOptions {
                densify_curves: true,
                ..ok()
            },
        ),
        (Xmp, Np3, ok()),
        (Np3, Np3, ok()),
    ] {
        let e = with(b"malformed", from, to, options).unwrap_err();
        assert!(
            e.starts_with("validate np3: source-curve reference export requires native NP3→XMP"),
            "{e}"
        );
    }
    for options in [
        ConvertOptions {
            xmp_visual_calibration_mode: "auto",
            ..ok()
        },
        ConvertOptions {
            apply_xmp_visual_calibration: true,
            ..ok()
        },
    ] {
        let e = with(b"malformed", Np3, Xmp, options).unwrap_err();
        assert!(e.starts_with("validate xmp: raw parameter transfer"), "{e}");
    }
    // A preset without a graphical curve has nothing to preserve.
    let e = with(&graded(false), Np3, Xmp, ok()).unwrap_err();
    assert!(
        e.contains("requires a tagged native graphical curve with 2..16 points"),
        "{e}"
    );
}

#[test]
fn v5_is_opt_in_and_rejects_unknown_records() {
    let mixed = include_bytes!("../../../internal/converter/testdata/v5/mixed.np3");
    let ordinary = convert(mixed, Np3, Xmp).unwrap();
    let explicit = ConvertOptions {
        engine: "default",
        ..DEFAULT
    };
    assert!(with(mixed, Np3, Xmp, explicit).unwrap() == ordinary);
    assert!(!String::from_utf8(ordinary).unwrap().contains("crs:Table_"));
    let v5 = String::from_utf8(with(mixed, Np3, Xmp, V5).unwrap()).unwrap();
    assert!(v5.contains("crs:Table_"));

    assert!(with(&mixed[..359], Np3, Xmp, V5).is_err());
    let byte = |at, value| (at, value);
    for (at, value) in [
        byte(15, b'1'),
        byte(53, 1),
        byte(0x52, 0),
        byte(0x110, 0),
        byte(0x14c, 0),
        byte(0x170, 0),
        byte(0x172, 0),
        byte(0x180, 0),
    ] {
        let mut bad = mixed.to_vec();
        bad[at] = value;
        let e = with(&bad, Np3, Xmp, V5).unwrap_err();
        assert!(
            e.starts_with("validate np3: ") || e.starts_with("parse np3: "),
            "{at:#x}: {e}"
        );
    }
    let mut bad = include_bytes!("../../../internal/converter/testdata/v5/matte.np3").to_vec();
    let at = bad.len() - 6;
    bad[at] = 255;
    assert!(with(&bad, Np3, Xmp, V5).is_err());
}

#[test]
fn optics_add_only_the_requested_attributes() {
    let input = graded(false);
    let options = |ca, lens| ConvertOptions {
        xmp_visual_calibration_mode: "color-stage-balanced",
        xmp_auto_lateral_ca: ca,
        xmp_lens_profile_enable: lens,
        ..DEFAULT
    };
    let run = |ca, lens| {
        let (bytes, notes) = report(&input, Np3, Xmp, options(ca, lens)).unwrap();
        assert_eq!(notes, "");
        xmp::parse(&bytes).unwrap();
        String::from_utf8(bytes).unwrap()
    };
    let baseline = run(None, None);
    for (ca, lens) in [
        (None, Some(true)),
        (Some(true), None),
        (Some(true), Some(true)),
        (Some(false), Some(false)),
    ] {
        let result = run(ca, lens);
        for (key, value) in [("AutoLateralCA", ca), ("LensProfileEnable", lens)] {
            let want = value.map(|on| format!("crs:{key}=\"{}\"", on as u8));
            assert_eq!(result.contains(key), want.is_some());
            assert!(want.is_none_or(|attr| result.contains(&attr)));
        }
        let rest: String = result
            .split_inclusive('\n')
            .filter(|l| !l.contains("crs:AutoLateralCA") && !l.contains("crs:LensProfileEnable"))
            .collect();
        assert_eq!(rest, baseline);
    }
}

fn lossy(attrs: &str) -> String {
    packet(
        &format!(
            r#"{attrs} crs:Exposure2012="0.25" crs:Contrast2012="12" crs:Clarity2012="15" crs:Texture="10" crs:Dehaze="5" crs:ParametricShadows="9""#
        ),
        &[("", 145), ("Red", 140), ("Green", 120), ("Blue", 150)]
            .map(|(channel, y)| curve(channel, y))
            .concat(),
    )
}
const LOSSES: &str = "\
NP3 conversion warning [Advisory] Clarity (15): Clarity affects mid-tone contrast via frequency separation
NP3 conversion warning [Advisory] Texture (10): Texture affects fine detail enhancement
NP3 conversion warning [Advisory] Dehaze (5): Dehaze removes atmospheric haze
NP3 conversion warning [Critical] PointCurveRed (3 points): NP3 only supports master tone curve, not per-channel curves
NP3 conversion warning [Critical] PointCurveGreen (3 points): NP3 only supports master tone curve, not per-channel curves
NP3 conversion warning [Critical] PointCurveBlue (3 points): NP3 only supports master tone curve, not per-channel curves
NP3 conversion warning [Critical] Basic tone adjustments (Contrast:12 Highlights:0 Shadows:0 Whites:0 Blacks:0 Dehaze:5): NP3 master curve replaces the five tone sliders. These adjustments and the Dehaze approximation were omitted.
NP3 conversion warning [Advisory] Parametric Curve Sliders (Shadows:9 Darks:0 Lights:0 Highlights:0): XMP parametric curve zone sliders are not supported in NP3";

#[test]
fn losses_are_reported_without_changing_the_preset() {
    let source = lossy("");
    let want = np3::generate(&xmp::parse(source.as_bytes()).unwrap()).unwrap();
    let auto = ConvertOptions {
        xmp_visual_calibration_mode: "auto",
        ..DEFAULT
    };
    let skipped = "XMP visual calibration skipped: requires NP3→XMP";
    for (options, notes) in [
        (DEFAULT, LOSSES.to_string()),
        (auto, format!("{skipped}\n{LOSSES}")),
    ] {
        let (bytes, actual) = report(source.as_bytes(), Xmp, Np3, options).unwrap();
        assert!(bytes == want);
        assert_eq!(actual, notes);
    }
    let clean = packet(r#"crs:Exposure2012="0.25""#, "");
    let (bytes, notes) = report(clean.as_bytes(), Xmp, Np3, DEFAULT).unwrap();
    assert!(!bytes.is_empty());
    assert_eq!(notes, "");
}

#[test]
fn canonical_import_adds_its_note_after_the_warnings() {
    // Neutral wheels, so both imports write the same bytes.
    let source = lossy(
        r#"crs:SplitToningHighlightHue="0" crs:SplitToningHighlightSaturation="0" crs:SplitToningShadowHue="0" crs:SplitToningShadowSaturation="0""#,
    );
    let plain = convert(source.as_bytes(), Xmp, Np3).unwrap();
    let (bytes, notes) = report(source.as_bytes(), Xmp, Np3, IMPORT).unwrap();
    assert!(bytes == plain);
    assert_eq!(
        notes,
        format!(
            "{LOSSES}\nExperimental canonical Adobe color-grading import; rendered Nikon/Adobe parity is not established."
        )
    );
}

#[test]
fn master_curves_keep_their_points() {
    for (source, points, description, warning) in [
        (
            &include_bytes!("../../../cmd/goldengen/testdata/curve-master.xmp")[..],
            5,
            "",
            "",
        ),
        (
            include_bytes!("../../../cmd/goldengen/testdata/curve-dense.xmp"),
            20,
            "",
            "Master curve reduced",
        ),
        (
            include_bytes!("../../../cmd/goldengen/testdata/curve-comment.xmp"),
            3,
            "Sunrise & 朝",
            "Basic tone adjustments",
        ),
    ] {
        let (bytes, notes) = report(source, Xmp, Np3, DEFAULT).unwrap();
        assert_eq!(notes.is_empty(), warning.is_empty(), "{notes}");
        assert!(notes.contains(warning), "{notes}");
        let r = np3::parse(&bytes).unwrap();
        assert_eq!(r.point_curve.len(), points);
        assert_eq!(r.description, description);
        if points == 3 {
            assert_eq!((r.saturation, r.contrast, r.highlights), (8, 0, 0));
            assert!(notes.contains("Parametric Curve Sliders"));
        }
    }
}

#[test]
fn concurrent_conversions_are_independent() {
    let graded = graded(true);
    let source = lossy("");
    let forward = convert(&graded, Np3, Xmp).unwrap();
    let back = convert(source.as_bytes(), Xmp, Np3).unwrap();
    std::thread::scope(|scope| {
        for i in 0..32 {
            let (graded, source, forward, back) = (&graded, &source, &forward, &back);
            scope.spawn(move || {
                if i % 2 == 0 {
                    assert!(convert(graded, Np3, Xmp).unwrap() == *forward)
                } else {
                    assert!(convert(source.as_bytes(), Xmp, Np3).unwrap() == *back)
                }
            });
        }
    });
}
