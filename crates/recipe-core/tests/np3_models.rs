//! The recipe as JSON and the install folder. Same cases as Go's models and
//! utils tests.
#![forbid(unsafe_code)]

use recipe_core::{
    UniversalRecipe,
    models::{ColorAdjustment, ColorGrading, ColorGradingZone, ToneCurvePoint},
    utils, wire,
};
use serde_json::json;

const EMPTY_COLORS: &str = r#""red":{"hue":0,"saturation":0,"luminance":0},"orange":{"hue":0,"saturation":0,"luminance":0},"yellow":{"hue":0,"saturation":0,"luminance":0},"green":{"hue":0,"saturation":0,"luminance":0},"aqua":{"hue":0,"saturation":0,"luminance":0},"blue":{"hue":0,"saturation":0,"luminance":0},"purple":{"hue":0,"saturation":0,"luminance":0},"magenta":{"hue":0,"saturation":0,"luminance":0}"#;

fn encode(r: &UniversalRecipe) -> String {
    wire::json(r, false).unwrap()
}

#[test]
fn unset_fields_are_left_out() {
    let empty = UniversalRecipe::default();
    assert_eq!(
        encode(&empty),
        format!("{{{EMPTY_COLORS},\"cameraProfile\":{{}}}}")
    );
    assert_eq!(
        serde_json::from_str::<UniversalRecipe>("{}").unwrap(),
        empty
    );
}

#[test]
fn json_keeps_every_kind_of_field() {
    let mut r = UniversalRecipe {
        name: "Round <trip> & \"quotes\"".into(),
        source_format: "xmp".into(),
        exposure: -2.,
        contrast: -50,
        temperature: Some(5500),
        xmp_point_curve_refine_saturation: Some(0),
        red: ColorAdjustment {
            hue: 10,
            saturation: 20,
            luminance: -15,
        },
        point_curve: [(0, 0), (128, 140), (255, 255)]
            .map(|(input, output)| ToneCurvePoint { input, output })
            .into(),
        ..Default::default()
    };
    r.camera_profile.blue_hue = -7;
    let metadata = json!({
        "text": "value", "number": 42, "fraction": 3.25, "off": false,
        "nested": {"list": [1, "two", [3], {"four": null}]},
    });
    r.metadata = metadata.as_object().unwrap().clone();
    let text = encode(&r);
    // Go writes whole numbers without a fraction and escapes HTML.
    assert!(text.starts_with(
        r#"{"name":"Round \u003ctrip\u003e \u0026 \"quotes\"","sourceFormat":"xmp","exposure":-2,"contrast":-50,"temperature":5500,"red""#
    ), "{text}");
    assert!(text.contains(r#""xmpPointCurveRefineSaturation":0"#));
    assert_eq!(serde_json::from_str::<UniversalRecipe>(&text).unwrap(), r);

    // The stored file is not part of the JSON.
    let mut raw = r.clone();
    raw.format_specific_binary
        .insert("np3_raw".into(), vec![1, 2, 3]);
    raw.skip_curve_simplification = true;
    assert_eq!(encode(&raw), text);
    r.metadata.clear();
    assert!(!encode(&r).contains("metadata"));
}

#[test]
fn canonical_grading_marker_survives_json() {
    let zone = |hue, chroma, brightness| ColorGradingZone {
        hue,
        chroma,
        brightness,
    };
    for grading in [
        ColorGrading::default(),
        ColorGrading {
            highlights: zone(200, 0, -20),
            midtone: zone(50, 10, 75),
            shadows: zone(195, 0, -15),
            ..Default::default()
        },
    ] {
        let r = UniversalRecipe {
            color_grading: Some(grading),
            xmp_canonical_color_grading: true,
            ..Default::default()
        };
        let text = encode(&r);
        assert!(text.contains(r#""xmpCanonicalColorGrading":true"#));
        assert_eq!(serde_json::from_str::<UniversalRecipe>(&text).unwrap(), r);
    }
}

#[test]
fn install_folder_follows_the_platform() {
    let dir = utils::lightroom_profiles_dir("../Day's End");
    if cfg!(any(windows, target_os = "macos")) {
        let dir = dir.unwrap();
        assert!(dir.ends_with("Adobe/CameraRaw/CameraProfiles/Recipe/.._Day_s_End"));
    } else {
        assert!(dir.is_err());
    }
}
