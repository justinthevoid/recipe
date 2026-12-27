//! What the XMP writer produces and refuses, as in the Go tests of
//! internal/formats/xmp.
#![forbid(unsafe_code)]

use recipe_core::{
    UniversalRecipe,
    models::{ColorAdjustment, ColorGrading, ColorGradingZone, ToneCurvePoint},
    xmp::{self, GenerateOptions, PresetIdentity, with_preset_identity},
};
use std::collections::HashMap;

const CRS: &str = "http://ns.adobe.com/camera-raw-settings/1.0/";

fn text(data: Vec<u8>) -> String {
    String::from_utf8(data).unwrap()
}
fn points(values: &[(i64, i64)]) -> Vec<ToneCurvePoint> {
    values
        .iter()
        .map(|&(input, output)| ToneCurvePoint { input, output })
        .collect()
}
/// Camera Raw attributes anywhere in the packet. The XML parser refuses duplicates.
fn attributes(xml: &str) -> HashMap<String, String> {
    let doc = roxmltree::Document::parse(xml).unwrap();
    doc.descendants()
        .flat_map(|n| n.attributes())
        .filter(|a| a.namespace() == Some(CRS))
        .map(|a| (a.name().to_owned(), a.value().to_owned()))
        .collect()
}

#[test]
fn settings_survive_a_round_trip() {
    let zone = |hue, chroma, brightness| ColorGradingZone {
        hue,
        chroma,
        brightness,
    };
    let mut r = UniversalRecipe {
        source_format: "xmp".into(),
        name: "Daylight Rich".into(),
        camera_profile_name: "Camera Standard".into(),
        exposure: 1.5,
        contrast: 25,
        highlights: -30,
        shadows: 40,
        whites: 10,
        blacks: -15,
        saturation: 20,
        vibrance: 15,
        clarity: 35,
        sharpness: 40,
        temperature: Some(5600),
        tint: 5,
        color_grading: Some(ColorGrading {
            highlights: zone(50, 20, 1),
            midtone: zone(90, 5, -2),
            shadows: zone(240, 15, 3),
            blending: 60,
            balance: -7,
        }),
        xmp_canonical_color_grading: true,
        point_curve: points(&[(0, 0), (64, 70), (255, 255)]),
        point_curve_red: points(&[(0, 5), (255, 250)]),
        point_curve_green: points(&[(0, 6), (255, 251)]),
        point_curve_blue: points(&[(0, 7), (255, 252)]),
        ..Default::default()
    };
    for (i, c) in (1..).zip([
        &mut r.red,
        &mut r.orange,
        &mut r.yellow,
        &mut r.green,
        &mut r.aqua,
        &mut r.blue,
        &mut r.purple,
        &mut r.magenta,
    ]) {
        *c = ColorAdjustment {
            hue: i,
            saturation: -i,
            luminance: i * 2,
        };
    }
    // Grain off, typical and at its limit.
    for grain in [(0, 0, 0), (25, 30, 50), (100, 100, 100)] {
        (r.grain_amount, r.grain_size, r.grain_roughness) = grain;
        assert_eq!(xmp::parse(&xmp::generate(&r).unwrap()).unwrap(), r);
    }
    // No temperature is not a temperature of zero.
    r.temperature = None;
    let xml = xmp::generate(&r).unwrap();
    assert!(!attributes(&text(xml.clone())).contains_key("Temperature"));
    assert_eq!(xmp::parse(&xml).unwrap(), r);

    let sample = include_bytes!("../../../internal/formats/xmp/testdata/preset-4.xmp");
    let mut first = xmp::parse(sample).unwrap();
    let again = xmp::parse(&xmp::generate(&first).unwrap()).unwrap();
    // Neither engine writes these.
    first.texture = 0;
    first.sharpness_radius = 0.;
    first.sharpness_detail = 0;
    first.camera_profile = Default::default();
    assert_ne!(first.red, ColorAdjustment::default());
    assert!(first.color_grading.is_some());
    assert_eq!(first, again);
}

#[test]
fn values_out_of_range_are_not_written() {
    type Change = fn(&mut UniversalRecipe);
    let cases: [(Change, &str); 24] = [
        (
            |r| r.exposure = 6.,
            "Exposure): value 6.00 out of range [-5.0, +5.0]",
        ),
        (
            |r| r.exposure = -6.,
            "Exposure): value -6.00 out of range [-5.0, +5.0]",
        ),
        (
            |r| r.contrast = 150,
            "Contrast): value 150 out of range [-100, 100]",
        ),
        (
            |r| r.highlights = 200,
            "Highlights): value 200 out of range [-100, 100]",
        ),
        (
            |r| r.shadows = -200,
            "Shadows): value -200 out of range [-100, 100]",
        ),
        (
            |r| r.whites = 150,
            "Whites): value 150 out of range [-100, 100]",
        ),
        (
            |r| r.blacks = -150,
            "Blacks): value -150 out of range [-100, 100]",
        ),
        (
            |r| r.saturation = 200,
            "Saturation): value 200 out of range [-100, 100]",
        ),
        (
            |r| r.vibrance = -150,
            "Vibrance): value -150 out of range [-100, 100]",
        ),
        (
            |r| r.clarity = 200,
            "Clarity): value 200 out of range [-100, 100]",
        ),
        (
            |r| r.sharpness = 200,
            "Sharpness): value 200 out of range [0, 150]",
        ),
        (
            |r| r.grain_roughness = 101,
            "GrainRoughness): value 101 out of range [0, 100]",
        ),
        (
            |r| r.temperature = Some(1999),
            "Temperature): value 1999 out of range [2000, 50000]",
        ),
        (
            |r| r.temperature = Some(50001),
            "Temperature): value 50001 out of range [2000, 50000]",
        ),
        (
            |r| r.tint = 200,
            "Tint): value 200 out of range [-150, 150]",
        ),
        (
            |r| r.red.hue = 200,
            "HueRed): value 200 out of range [-100, 100]",
        ),
        (
            |r| r.blue.saturation = -200,
            "SaturationBlue): value -200 out of range [-100, 100]",
        ),
        (
            |r| r.green.luminance = 200,
            "LuminanceGreen): value 200 out of range [-100, 100]",
        ),
        (
            |r| r.split_shadow_hue = 400,
            "SplitShadowHue): value 400 out of range [0, 360]",
        ),
        (
            |r| r.split_shadow_saturation = 150,
            "SplitShadowSaturation): value 150 out of range [0, 100]",
        ),
        (
            |r| r.split_highlight_hue = -10,
            "SplitHighlightHue): value -10 out of range [0, 360]",
        ),
        (
            |r| r.split_highlight_saturation = -5,
            "SplitHighlightSaturation): value -5 out of range [0, 100]",
        ),
        (
            |r| r.split_balance = 150,
            "SplitBalance): value 150 out of range [-100, 100]",
        ),
        // Go checks the tint before the colors.
        (
            |r| (r.red.hue, r.tint) = (200, 151),
            "Tint): value 151 out of range [-150, 150]",
        ),
    ];
    for (change, want) in cases {
        let mut r = UniversalRecipe::default();
        change(&mut r);
        let want = Err(format!("generate xmp ({want}"));
        assert_eq!(xmp::generate(&r), want);
        assert_eq!(xmp::generate_with_lut(&r), want);
        assert_eq!(xmp::generate_profile_with_lut(&r, "", 0), want);
    }
    for exposure in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let r = UniversalRecipe {
            exposure,
            ..Default::default()
        };
        assert!(xmp::generate(&r).is_err());
        assert!(xmp::generate_with_lut(&r).is_err());
        assert!(xmp::generate_profile_with_lut(&r, "", 0).is_err());
    }
}

#[test]
fn only_a_valid_curve_is_written() {
    for (curve, written) in [
        (vec![], false),
        (points(&[(0, 0)]), false),
        (points(&[(58, 32), (107, 111), (73, 109)]), false),
        (points(&[(5, 5), (5, 9)]), false),
        (points(&[(0, 0), (256, 255)]), false),
        (points(&[(0, 0), (128, 140), (255, 255)]), true),
    ] {
        let r = UniversalRecipe {
            point_curve: curve.clone(),
            ..Default::default()
        };
        let xml = text(xmp::generate(&r).unwrap());
        assert_eq!(xml.contains("<crs:ToneCurvePV2012>"), written, "{curve:?}");
        assert_eq!(xml.contains(r#"crs:ToneCurveName2012="Custom""#), written);
        assert!(!xml.contains("crs:ToneCurve="));
        for p in curve.iter().filter(|_| written) {
            assert!(xml.contains(&format!("<rdf:li>{}, {}</rdf:li>", p.input, p.output)));
        }
    }
}

#[test]
fn curve_refinement_is_explicit() {
    let r = UniversalRecipe {
        point_curve: points(&[(0, 8), (128, 140), (255, 255)]),
        ..Default::default()
    };
    let with = |r: &UniversalRecipe, value| {
        let options = GenerateOptions {
            curve_refine_saturation: Some(value),
            ..Default::default()
        };
        xmp::generate_with_options(r, options)
    };
    let plain = text(xmp::generate(&r).unwrap());
    assert!(!plain.contains("CurveRefineSaturation"));
    let zero = text(with(&r, 0).unwrap());
    let line = "     crs:CurveRefineSaturation=\"0\"\n";
    assert_eq!(zero.matches(line).count(), 1);
    assert_eq!(zero.replace(line, ""), plain);

    let parsed = xmp::parse(zero.as_bytes()).unwrap();
    assert_eq!(parsed.xmp_point_curve_refine_saturation, Some(0));
    let json = serde_json::to_string(&parsed).unwrap();
    let restored: UniversalRecipe = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, parsed);
    assert!(text(xmp::generate(&restored).unwrap()).contains(line));
    // The option wins over the recipe.
    let hundred = text(with(&restored, 100).unwrap());
    assert!(hundred.contains(r#"crs:CurveRefineSaturation="100""#));

    for value in ["-1", "101", "bad"] {
        let changed = zero.replace(
            r#"Saturation="0"
     crs:Exp"#,
            &format!("Saturation=\"{value}\"\n     crs:Exp"),
        );
        assert_ne!(changed, zero);
        assert!(xmp::parse(changed.as_bytes()).is_err(), "{value}");
    }
    for value in [-1, 101] {
        assert_eq!(
            with(&r, value).unwrap_err(),
            format!("generate xmp (CurveRefineSaturation): value {value} out of range [0, 100]")
        );
    }
    for r in [
        UniversalRecipe::default(),
        UniversalRecipe {
            point_curve: points(&[(60, 60), (30, 20)]),
            ..Default::default()
        },
        UniversalRecipe {
            tone_curve_shadows: 10,
            point_curve: points(&[(0, 0), (255, 255)]),
            ..Default::default()
        },
    ] {
        let want = "generate xmp: curve refinement requires a master point curve";
        assert_eq!(with(&r, 0).unwrap_err(), want);
        let stored = UniversalRecipe {
            xmp_point_curve_refine_saturation: Some(0),
            ..r
        };
        assert_eq!(xmp::generate(&stored).unwrap_err(), want);
    }
}

#[test]
fn optics_flags_are_explicit_and_change_nothing_else() {
    let r = UniversalRecipe {
        name: "Native Nikon source".into(),
        contrast: 25,
        sharpness: 30,
        ..Default::default()
    };
    let plain = text(xmp::generate(&r).unwrap());
    for auto_lateral_ca in [None, Some(false), Some(true)] {
        for lens_profile_enable in [None, Some(false), Some(true)] {
            let options = GenerateOptions {
                auto_lateral_ca,
                lens_profile_enable,
                ..Default::default()
            };
            let mut xml = text(xmp::generate_with_options(&r, options).unwrap());
            xmp::parse(xml.as_bytes()).unwrap();
            for (key, flag) in [
                ("AutoLateralCA", auto_lateral_ca),
                ("LensProfileEnable", lens_profile_enable),
            ] {
                assert_eq!(xml.matches(key).count(), flag.is_some() as usize);
                if let Some(flag) = flag {
                    let line = format!("     crs:{key}=\"{}\"\n", flag as u8);
                    assert!(xml.contains(&line), "{line}");
                    xml = xml.replace(&line, "");
                }
            }
            assert_eq!(xml, plain);
        }
    }
}

fn sample() -> UniversalRecipe {
    UniversalRecipe {
        name: "Owned <look> & \"quoted\"".into(),
        camera_profile_name: "Camera Neutral".into(),
        exposure: 0.3,
        contrast: 12,
        saturation: 9,
        sharpness: 17,
        grain_amount: 10,
        red: ColorAdjustment {
            hue: 9,
            saturation: 12,
            luminance: 3,
        },
        ..Default::default()
    }
}

#[test]
fn table_presets_reset_what_the_table_holds() {
    let r = sample();
    let preset = text(xmp::generate_with_lut(&r).unwrap());
    let profile = text(xmp::generate_profile_with_lut(&r, "Camera Standard", 0).unwrap());
    let hex = |s: &str| s.len() == 32 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'A'..=b'F'));
    for xml in [&preset, &profile] {
        let a = attributes(xml);
        let id = &a["RGBTable"];
        let table = &a[&format!("Table_{id}")];
        assert!(hex(id) && hex(&a["UUID"]), "{id} {}", a["UUID"]);
        // Whole Base85 words, with literal apostrophes.
        assert_eq!(table.len() % 5, 0);
        assert!(table.contains('\''));
        assert!(xml.contains(&format!(r#" crs:Table_{id}="{table}""#)));
        assert_eq!(a["SupportsHighDynamicRange"], "False");
        assert_eq!(a["SupportsNormalDynamicRange"], "True");
        assert_eq!(a["Name"], r.name);
    }
    let a = attributes(&preset);
    for (key, value) in [
        ("Exposure2012", "0.00"),
        ("Contrast2012", "0"),
        ("Saturation", "0"),
        ("HueAdjustmentRed", "0"),
        ("LuminanceAdjustmentRed", "0"),
        ("CameraProfile", "Camera Neutral"),
        // The table cannot hold these.
        ("Sharpness", "17"),
        ("GrainAmount", "10"),
    ] {
        assert_eq!(a[key], value, "{key}");
    }
    let a = attributes(&profile);
    assert_eq!(a["CameraProfile"], "Camera Standard");
    assert_eq!(a["PresetType"], "Look");

    let a = attributes(&text(xmp::generate(&r).unwrap()));
    assert!(!a.contains_key("RGBTable"));
    assert_eq!(a["Contrast2012"], "12");
}

#[test]
fn profile_temperature_is_explicit() {
    let mut r = sample();
    let a = |r: &UniversalRecipe, base, offset| {
        attributes(&text(
            xmp::generate_profile_with_lut(r, base, offset).unwrap(),
        ))
    };
    let plain = a(&r, "", 0);
    assert_eq!(plain["CameraProfile"], "Camera Neutral");
    assert!(!plain.contains_key("Temperature"));
    // Without a temperature the offset starts from 5500.
    let warmer = a(&r, "", 500);
    assert_eq!(warmer["Temperature"], "6000");
    assert_ne!(warmer["UUID"], plain["UUID"]);
    for offset in [i64::MAX, i64::MIN, 50000, -5500] {
        assert_eq!(
            xmp::generate_profile_with_lut(&r, "", offset).unwrap_err(),
            "generate xmp-profile (Temperature): explicit offset gives temperature outside [2000,50000]"
        );
    }
    r.temperature = Some(4000);
    assert_eq!(a(&r, "", -2000)["Temperature"], "2000");
}

/// The UUIDs that Go gives. Its hash covers the quoted name.
#[test]
fn table_uuids_of_unusual_names_match_go() {
    let r = UniversalRecipe {
        name: "caf\u{e9}\u{a0}\u{7f}".into(),
        ..Default::default()
    };
    let preset = attributes(&text(xmp::generate_with_lut(&r).unwrap()));
    assert_eq!(preset["UUID"], "A157741A03F6006CC4334397AA55912E");
    let profile = xmp::generate_profile_with_lut(&r, "", 500).unwrap();
    assert_eq!(
        attributes(&text(profile))["UUID"],
        "633175DF249F01E94B9F86886B921E93"
    );
}

const IDENTITY: PresetIdentity<'static> = PresetIdentity {
    name: r#"Recipe <DEV> "test" & comparison"#,
    group: "Recipe - development only",
    uuid: "5CC658C264ED537B925AC80D207E142D",
};
const LABELLED: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:Name="Old &amp; Preset" crs:CameraProfile="Camera Flexible Color" crs:Contrast2012="72"><crs:ToneCurvePV2012><rdf:Seq><rdf:li>0, 3</rdf:li><rdf:li>255, 252</rdf:li></rdf:Seq></crs:ToneCurvePV2012></rdf:Description></rdf:RDF></x:xmpmeta>"#;

/// Undo the two insertions. What is left must be the source.
fn without_identity(xml: &str) -> String {
    let start = xml.rfind("\n      <crs:Name>").unwrap();
    let end = xml.rfind("</rdf:Description>").unwrap();
    assert_eq!(
        &xml[start..end],
        "\n      <crs:Name><rdf:Alt><rdf:li xml:lang=\"x-default\">Recipe &lt;DEV&gt; &#34;test&#34; &amp; comparison</rdf:li></rdf:Alt></crs:Name>\n      <crs:Group><rdf:Alt><rdf:li xml:lang=\"x-default\">Recipe - development only</rdf:li></rdf:Alt></crs:Group>\n    "
    );
    xml[..start].to_owned() + &xml[end..]
}

#[test]
fn preset_identity_changes_only_the_label() {
    let uuid = r#"crs:UUID="5CC658C264ED537B925AC80D207E142D""#;
    let named = text(with_preset_identity(LABELLED.as_bytes(), IDENTITY).unwrap());
    assert_eq!(
        without_identity(&named),
        LABELLED.replace(r#"crs:Name="Old &amp; Preset""#, uuid)
    );
    assert_eq!(xmp::parse(named.as_bytes()).unwrap().name, IDENTITY.name);

    // The writer leaves out an empty name, so the UUID goes at the end of the tag.
    let r = UniversalRecipe {
        contrast: 21,
        ..Default::default()
    };
    let unnamed = text(xmp::generate(&r).unwrap());
    for source in [
        unnamed.clone(),
        // A value may hold a literal ">".
        unnamed.replace("Camera Flexible Color", "Camera > Color"),
    ] {
        let out = text(with_preset_identity(source.as_bytes(), IDENTITY).unwrap());
        assert_eq!(
            without_identity(&out),
            source.replace(
                "></rdf:Description>",
                &format!(" {uuid}></rdf:Description>")
            )
        );
    }
}

#[test]
fn preset_identity_refuses_other_files() {
    let end = "</rdf:Description>";
    let inside = |extra: &str| LABELLED.replace(end, &format!("{extra}{end}"));
    let attribute = |extra: &str| LABELLED.replace("crs:Name=", &format!("{extra} crs:Name="));
    for (what, source) in [
        ("empty", String::new()),
        ("malformed", "<broken>".into()),
        (
            "existing UUID",
            attribute(r#"crs:UUID="00000000000000000000000000000000""#),
        ),
        ("two names", attribute(r#"crs:Name="Other""#)),
        ("group attribute", attribute(r#"crs:Group="Other""#)),
        ("group", inside("<crs:Group>Old</crs:Group>")),
        ("name element", inside("<crs:Name>Old</crs:Name>")),
        (
            "nested description",
            inside("<rdf:Description></rdf:Description>"),
        ),
        ("namespace", LABELLED.replace(CRS, "urn:wrong")),
        ("document type", format!("<!DOCTYPE data>{LABELLED}")),
        ("two roots", LABELLED.repeat(2)),
        ("trailing data", format!("{LABELLED}unsafe")),
        ("too large", " ".repeat((1 << 20) + 1)),
    ] {
        assert!(
            with_preset_identity(source.as_bytes(), IDENTITY).is_err(),
            "{what}"
        );
    }
    assert!(with_preset_identity(b"\xff", IDENTITY).is_err());
}

#[test]
fn preset_identity_refuses_bad_labels() {
    let long = "x".repeat(201);
    let refused = |name, group, uuid| {
        with_preset_identity(LABELLED.as_bytes(), PresetIdentity { name, group, uuid }).is_err()
    };
    for bad in ["", " ", "name\0", "line\nbreak", "\u{85}x", &long] {
        assert!(refused(bad, IDENTITY.group, IDENTITY.uuid), "{bad:?}");
        assert!(refused(IDENTITY.name, bad, IDENTITY.uuid), "{bad:?}");
    }
    let [lower, short, letters] = ["a".repeat(32), "0".repeat(31), "G".repeat(32)];
    for bad in ["", "not-a-uuid", &lower, &short, &letters] {
        assert!(refused(IDENTITY.name, IDENTITY.group, bad), "{bad}");
    }
    assert!(!refused(&long[..200], IDENTITY.group, IDENTITY.uuid));
}
