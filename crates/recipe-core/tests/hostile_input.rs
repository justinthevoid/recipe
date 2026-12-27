//! Odd files on which Rust once differed from Go, found by crates/parity/fuzz.
//! Every expected value is what Go gives.
#![forbid(unsafe_code)]

use recipe_core::{ConvertOptions, Format, UniversalRecipe, convert_with_options_report, np3};

/// The diagnostics say when the color stage changed nothing.
#[test]
fn color_stage_that_does_not_apply_is_reported() {
    let convert = |contrast, mode| {
        let file = np3::generate(&UniversalRecipe {
            contrast,
            ..Default::default()
        });
        let options = ConvertOptions {
            xmp_visual_calibration_mode: mode,
            ..Default::default()
        };
        convert_with_options_report(&file.unwrap(), Format::Np3, Format::Xmp, options)
            .unwrap()
            .1
    };
    let notice = "XMP color-stage-soft selector did not match; current auto calibration retained";
    for mode in ["color-stage-soft", "color-stage-balanced"] {
        assert_eq!(convert(0, mode), notice);
        assert_eq!(convert(50, mode), "");
    }
    assert_eq!(convert(0, "auto"), "");
}

/// Contrast below -100 takes black past white, and unset sliders leave it there.
#[test]
fn preview_of_extreme_contrast() {
    let recipe = UniversalRecipe {
        contrast: -223,
        ..Default::default()
    };
    let cube = recipe_core::lut::preview(&recipe, 2).unwrap();
    assert_eq!(cube[..4], 1.115f32.to_le_bytes());
}
