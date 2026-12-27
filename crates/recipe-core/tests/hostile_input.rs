//! Odd files on which Rust once differed from Go, found by crates/parity/fuzz.
//! Every expected value is what Go gives.
#![forbid(unsafe_code)]

use recipe_core::{ConvertOptions, Format, UniversalRecipe, convert_with_options_report, np3, xmp};

fn settings(attributes: &str) -> String {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" {attributes}/></rdf:RDF></x:xmpmeta>"#
    )
}

/// A blank first line, or the padding of a file cut out of a photo.
#[test]
fn text_around_the_document() {
    let document = settings(r#"crs:Contrast2012="12""#);
    for (before, after) in [
        ("\n<?xml version=\"1.0\"?>\n", ""),
        (
            "\u{feff}\r\n <?xml version=\"1.0\" encoding=\"UTF-8\"?>",
            "\n",
        ),
        ("", "\0\0\0\0"),
        ("preset: ", " end"),
    ] {
        let file = format!("{before}{document}{after}");
        let recipe = xmp::parse(file.as_bytes());
        assert_eq!(recipe.map(|r| r.contrast), Ok(12), "{file:?}");
    }
    // Only the document itself is read, but it must be whole.
    let cut = &document[..document.len() - 1];
    assert!(xmp::parse(cut.as_bytes()).is_err());
}

#[test]
fn values_in_errors_are_quoted_like_go() {
    for (value, quoted) in [
        ("\u{200f}5", r"\u200f5"),
        ("٧\u{301}", "٧\u{301}"),
        ("❤\u{fe0f}", "❤\u{fe0f}"),
        ("\u{a0}1", r"\u00a01"),
        ("\u{e0041}", r"\U000e0041"),
        ("\u{7f}'", r"\x7f'"),
    ] {
        let file = settings(&format!("crs:Contrast2012=\"{value}\""));
        let expected = format!(
            r#"parse xmp (Contrast2012): invalid value "{quoted}": strconv.Atoi: parsing "{quoted}": invalid syntax"#
        );
        assert_eq!(xmp::parse(file.as_bytes()).unwrap_err(), expected);
    }
}

#[test]
fn curve_refinement_without_a_curve_says_why() {
    let file = settings(r#"crs:CurveRefineSaturation="7""#);
    let recipe = xmp::parse(file.as_bytes()).unwrap();
    assert_eq!(
        xmp::generate(&recipe).unwrap_err(),
        "generate xmp: curve refinement requires a master point curve"
    );
}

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

/// The last of several points at the end of a curve counts.
#[test]
fn flattened_curve_ends_in_two_points() {
    let options = ConvertOptions {
        flatten_curves: true,
        ..Default::default()
    };
    let source = settings("").replace(
        "/></rdf:RDF>",
        "><crs:ToneCurvePV2012><rdf:Seq><rdf:li>0, 0</rdf:li><rdf:li>192, 3</rdf:li><rdf:li>192, 9</rdf:li></rdf:Seq></crs:ToneCurvePV2012></rdf:Description></rdf:RDF>",
    );
    let (out, _) =
        convert_with_options_report(source.as_bytes(), Format::Xmp, Format::Np3, options).unwrap();
    // Counting the first of the two gives -49.
    assert_eq!(np3::parse(&out).unwrap().contrast, -46);
}

#[test]
fn camera_match_names_the_curve_it_cannot_use() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../models/reverse-v5.bin");
    let model = recipe_core::reverse::Model::load(&std::fs::read(path).unwrap()).unwrap();
    let file = settings("").replace(
        "/></rdf:RDF>",
        "><crs:ToneCurvePV2012Red><rdf:Seq><rdf:li>0, 0</rdf:li></rdf:Seq></crs:ToneCurvePV2012Red></rdf:Description></rdf:RDF>",
    );
    let result = model.convert(file.as_bytes());
    assert_eq!(
        result.err().unwrap(),
        "curve 1: expected 2..256 curve points"
    );
}
