#![forbid(unsafe_code)]

use recipe_core::{
    Format::{Np3, Xmp},
    convert, np3, xmp,
};

#[test]
fn default_export_uses_adobe_wheels_and_round_trips_balance() {
    let mut source = *include_bytes!("../../../internal/formats/np3/testdata/grading-84.np3");
    let xml = String::from_utf8(convert(&source, Np3, Xmp).unwrap()).unwrap();
    for attr in [
        r#"SplitToningShadowHue="342""#,
        r#"SplitToningShadowSaturation="7""#,
        r#"SplitToningHighlightHue="36""#,
        r#"SplitToningHighlightSaturation="7""#,
        r#"ColorGradeMidtoneHue="54""#,
        r#"ColorGradeMidtoneSat="5""#,
        r#"SplitToningBalance="84""#,
        r#"ColorGradeBlending="0""#,
    ] {
        assert!(xml.contains(attr), "{attr}");
    }
    for alias in [
        "ColorGradeShadowHue",
        "ColorGradeShadowSat",
        "ColorGradeHighlightHue",
        "ColorGradeHighlightSat",
    ] {
        assert!(!xml.contains(alias));
    }
    for balance in [84, -100, 0, 100] {
        source[0x182] = (128 + balance) as u8;
        let packet = convert(&source, Np3, Xmp).unwrap();
        let result = convert(&packet, Xmp, Np3).unwrap();
        assert_eq!(
            np3::parse(&result).unwrap().color_grading,
            np3::parse(&source).unwrap().color_grading
        );
        source[0x172] = 128;
        source[0x173] = 111;
    }
}

#[test]
fn partial_adobe_wheels_override_aliases_and_ignore_global_saturation() {
    let packet = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
      <rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:SplitToningShadowHue="0"
      crs:ColorGradeShadowHue="250" crs:SplitToningShadowSaturation="31" crs:ColorGradeHighlightHue="31"
      crs:ColorGradeGlobalSat="27" crs:SplitToningBalance="-84" /></rdf:RDF></x:xmpmeta>"#;
    let grade = xmp::parse(packet).unwrap().color_grading.unwrap();
    assert_eq!(
        (
            grade.shadows.hue,
            grade.shadows.chroma,
            grade.highlights.hue,
            grade.balance
        ),
        (0, 31, 31, -84)
    );
    let result = convert(packet, Xmp, Np3).unwrap();
    assert_eq!(np3::parse(&result).unwrap().color_grading, Some(grade));
}

#[test]
fn old_recipe_wheels_survive_default_import_but_conflict_in_strict_mode() {
    let packet = include_bytes!("../../../cmd/goldengen/testdata/legacy-recipe.xmp");
    let output = convert(packet, Xmp, Np3).unwrap();
    assert_eq!(
        &output[0x170..0x17c],
        &[
            0x80, 0xff, 0x87, 0x80, 0x80, 0x2d, 0x8f, 0x80, 0x80, 0x50, 0x8a, 0x80
        ]
    );
    assert_eq!(output[0x180], 128 + 45);
    assert!(
        xmp::parse_with_options(packet, true)
            .unwrap_err()
            .contains("conflicts with ColorGradeHighlightHue")
    );
}

#[test]
fn split_toning_only_uses_default_blending_and_unscaled_saturation() {
    let packet = include_bytes!("../../../cmd/goldengen/testdata/split-toning-only.xmp");
    let output = convert(packet, Xmp, Np3).unwrap();
    let grade = np3::parse(&output).unwrap().color_grading.unwrap();
    assert_eq!((grade.shadows.hue, grade.shadows.chroma), (208, 11));
    assert_eq!((grade.highlights.hue, grade.highlights.chroma), (42, 7));
    assert_eq!((grade.balance, grade.blending), (-14, 50));
    assert_eq!(
        xmp::parse_with_options(packet, true).unwrap().color_grading,
        Some(grade)
    );
}
