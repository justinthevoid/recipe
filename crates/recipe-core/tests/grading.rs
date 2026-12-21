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
