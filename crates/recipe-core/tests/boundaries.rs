#![forbid(unsafe_code)]

use recipe_core::{UniversalRecipe, np3, xmp};

#[test]
fn np3_rejects_invalid_headers_and_sizes() {
    assert!(np3::parse(&[0; 480]).is_err());
    for n in [299, 1048577] {
        let mut data = vec![0; n];
        data[..3].copy_from_slice(b"NCP");
        assert!(np3::parse(&data).is_err());
    }
}

#[test]
fn np3_tolerates_short_sections_and_retains_unknown_bytes() {
    let mut data = vec![0; 1024];
    data[..3].copy_from_slice(b"NCP");
    data[73] = 42;
    data[409..412].copy_from_slice(b"BI0");
    data[418] = 127;
    for len in 300..=data.len() {
        let mut recipe = np3::parse(&data[..len]).unwrap();
        assert!(np3::generate(&recipe).unwrap() == data[..len]);
        // Without records nothing says where contrast belongs.
        recipe.contrast = 23;
        assert!(np3::generate(&recipe).is_err());
    }
}

fn packet(attrs: &str, children: &str) -> String {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/">
 <rdf:RDF><rdf:Description {attrs}>{children}</rdf:Description></rdf:RDF></x:xmpmeta>"#
    )
}

#[test]
fn xmp_rejects_bad_namespaces_values_and_points() {
    assert!(xmp::parse(b"<xmpmeta/>").is_err());
    for attrs in [
        r#"crs:Clarity2012="101""#,
        r#"crs:Exposure2012="oops""#,
        r#"crs:Temperature="1000""#,
    ] {
        assert!(xmp::parse(packet(attrs, "").as_bytes()).is_err());
    }
    let bad_curve =
        "<crs:ToneCurvePV2012><rdf:Seq><rdf:li>1,256</rdf:li></rdf:Seq></crs:ToneCurvePV2012>";
    assert!(xmp::parse(packet("", bad_curve).as_bytes()).is_err());
}

#[test]
fn xmp_prefers_modern_hsl_and_incremental_white_balance() {
    let xml = packet(
        r#"crs:HueRed="42" crs:HueAdjustmentRed="-5" crs:HueBlue="6" crs:Tint="8" crs:Temperature="4000" crs:IncrementalTint="-3""#,
        "",
    );
    let r = xmp::parse(xml.as_bytes()).unwrap();
    assert_eq!((r.red.hue, r.blue.hue), (-5, 6));
    assert_eq!((r.temperature, r.tint), (None, -3));
}

#[test]
fn xmp_escapes_attribute_text() {
    let r = UniversalRecipe {
        name: "A & B <C>".into(),
        camera_profile_name: "Profile \"1\"".into(),
        ..Default::default()
    };
    let bytes = xmp::generate(&r).unwrap();
    let xml = std::str::from_utf8(&bytes).unwrap();
    assert!(xml.contains(r#"crs:Name="A &amp; B &lt;C&gt;""#));
    assert_eq!(
        xmp::parse(&bytes).unwrap().camera_profile_name,
        r.camera_profile_name
    );
}

const NATIVE: &[u8] = include_bytes!("../../../internal/formats/np3/testdata/bi0-curve-offset.np3");

#[test]
fn native_edits_preserve_gamma_and_reject_replacement_curves() {
    let mut r = np3::parse(NATIVE).unwrap();
    r.contrast = 17;
    r.description = "Synthetic edit".into();
    let edited = np3::generate(&r).unwrap();
    assert_eq!(np3::parse(&edited).unwrap().contrast, 17);
    let samples = |data| np3::inspect_native_curve(data).unwrap().unwrap().samples;
    assert_eq!(samples(NATIVE), samples(&edited));

    let mut changed = r.clone();
    changed
        .format_specific_binary
        .get_mut(np3::GAMMA_KEY)
        .unwrap()[0] ^= 1;
    assert!(np3::generate(&changed).is_err());
    r.point_curve.clear();
    assert!(np3::generate(&r).is_err());
}

#[test]
fn invalid_native_export_combinations_fail() {
    use recipe_core::{ConvertOptions, Format, convert_with_options};
    for options in [
        ConvertOptions {
            preserve_native_curve_points: true,
            ..Default::default()
        },
        ConvertOptions {
            disable_xmp_visual_calibration: true,
            preserve_native_curve_points: true,
            densify_curves: true,
            ..Default::default()
        },
        ConvertOptions {
            disable_xmp_visual_calibration: true,
            xmp_visual_calibration_mode: "auto",
            ..Default::default()
        },
        ConvertOptions {
            xmp_canonical_grading_import: true,
            ..Default::default()
        },
    ] {
        assert!(convert_with_options(NATIVE, Format::Np3, Format::Xmp, options).is_err());
    }
}

#[test]
fn preset_identity_rejects_bad_uuids_and_existing_identity() {
    let xml = xmp::generate(&UniversalRecipe::default()).unwrap();
    let identity = |uuid| xmp::PresetIdentity {
        name: "Test",
        group: "Recipe",
        uuid,
    };
    assert!(xmp::with_preset_identity(&xml, identity("bad")).is_err());
    let uuid = "00112233445566778899AABBCCDDEEFF";
    let once = xmp::with_preset_identity(&xml, identity(uuid)).unwrap();
    assert!(xmp::with_preset_identity(&once, identity(uuid)).is_err());
}

#[test]
fn new_np3_preserves_padded_description_and_terminator() {
    for n in 1..=256 {
        let r = UniversalRecipe {
            description: "x".repeat(n),
            ..Default::default()
        };
        let bytes = np3::generate(&r).unwrap();
        let padded = (n + 1).next_multiple_of(2);
        let len = u32::from_be_bytes(bytes[392..396].try_into().unwrap()) as usize;
        assert_eq!(len, padded, "description of {n} bytes");
        assert_eq!(&bytes[396..396 + n], r.description.as_bytes());
        assert_eq!(bytes.len(), 396 + padded + 4);
        assert!(bytes[396 + n..].iter().all(|&b| b == 0));
    }
}

#[test]
fn rebuild_independent_curves_from_points_alone() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../internal/formats/np3/testdata/ssssota");
    for name in [
        "tonecurve-black",
        "tonecurve-white",
        "tonecurve-noop",
        "tonecurve-max-point",
        "comment-a-tonecurve",
    ] {
        let original = std::fs::read(root.join(format!("{name}.NP3"))).unwrap();
        let mut r = np3::parse(&original).unwrap();
        assert_eq!(
            [r.contrast, r.highlights, r.shadows, r.whites, r.blacks],
            [0; 5]
        );
        r.format_specific_binary.clear();
        let fresh = np3::generate(&r).unwrap();
        let ends = (r.point_curve.first(), r.point_curve.last());
        let full_range = matches!(ends, (Some(a), Some(b)) if (a.input, a.output, b.input, b.output) == (0, 0, 255, 255));
        if full_range && r.point_curve.iter().all(|p| p.input == p.output) {
            // A linear curve is written as an equivalent slider-mode preset.
            assert!(!fresh.windows(2).any(|w| w == b"I0"), "{name}");
            assert_ne!(fresh[0x110], 1, "{name}");
        } else {
            assert_eq!(fresh, original, "{name}");
        }
    }
}

#[test]
fn master_curve_takes_precedence_and_preserves_unicode() {
    use recipe_core::models::ToneCurvePoint;
    let point = |input, output| ToneCurvePoint { input, output };
    let r = UniversalRecipe {
        point_curve: vec![point(255, 300), point(-1, 4), point(0, -5), point(60, 100)],
        contrast: 20,
        saturation: 7,
        description: "🌟".repeat(129),
        ..Default::default()
    };
    let output = np3::generate(&r).unwrap();
    let parsed = np3::parse(&output).unwrap();
    assert_eq!(
        parsed.point_curve,
        [point(0, 0), point(60, 100), point(255, 255)]
    );
    assert_eq!(parsed.description, "🌟".repeat(128));
    assert_eq!((parsed.contrast, parsed.saturation), (0, 7));
}

#[test]
fn generated_names_read_back_without_padding() {
    let named = |name: &str| UniversalRecipe {
        name: name.into(),
        ..Default::default()
    };
    let xml = xmp::generate(&named("Daylight Rich")).unwrap();
    assert_eq!(xmp::parse(&xml).unwrap().name, "Daylight Rich");
    // This fixture takes the legacy name path, which read a stray trailing space.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let fixture = std::fs::read(
        root.join("internal/formats/np3/testdata/curve_tests/CLI_synthetic_look.np3"),
    )
    .unwrap();
    assert_eq!(np3::parse(&fixture).unwrap().name, "Recipe synthetic 06");
}

// Shared with internal/formats/xmp/name_test.go so Go and Rust stay in step.
const NAME_CASES: [(&str, &str, &str); 7] = [
    (
        r#"xmlns:other="urn:x" other:Name="Other" crs:Name="Recipe""#,
        "",
        "Recipe",
    ),
    (
        r#"xmlns:other="urn:x" crs:Name="Recipe" other:Name="Other""#,
        "",
        "Recipe",
    ),
    (r#"xmlns:other="urn:x" other:Name="Other""#, "", ""),
    ("crs:Name=\"Foo\nBar\"", "", "Foo Bar"),
    (r#"crs:Name="Foo&#10;Bar""#, "", "Foo Bar"),
    (r#"crs:Name=" Foo&#9;Bar ""#, "", "Foo Bar"),
    (
        r#"crs:Name="Attribute""#,
        r#"<crs:Name><rdf:Alt><rdf:li xml:lang="x-default">Element</rdf:li></rdf:Alt></crs:Name>"#,
        "Element",
    ),
];

#[test]
fn xmp_name_attribute_is_bound_to_crs_and_folds_whitespace() {
    for (attrs, children, want) in NAME_CASES {
        let parsed = xmp::parse(packet(attrs, children).as_bytes()).unwrap();
        assert_eq!(parsed.name, want, "{attrs}");
    }
}
