#![forbid(unsafe_code)]
use recipe_core::{
    ConvertOptions, Format, UniversalRecipe, convert_with_options, generate_v5,
    generate_v5_from_canonical_xmp, np3, xmp,
};

const CANONICAL: &[u8] = include_bytes!("../../../cmd/goldengen/testdata/canonical.xmp");

fn explicit(r: &UniversalRecipe) -> Vec<u8> {
    let np3 = np3::generate(r).unwrap();
    convert_with_options(
        &np3,
        Format::Np3,
        Format::Xmp,
        ConvertOptions {
            engine: "v5",
            ..Default::default()
        },
    )
    .unwrap()
}

#[test]
fn canonical_and_recipe_use_the_stored_curve_writer() {
    let mut r = xmp::parse_with_options(CANONICAL, true).unwrap();
    let expected = explicit(&r);
    let packet = generate_v5_from_canonical_xmp(CANONICAL).unwrap();
    assert!(packet == expected);
    assert!(
        std::str::from_utf8(&packet)
            .unwrap()
            .contains("Synthetic &amp;")
    );
    r.contrast = 85;
    r.exposure = 1.2;
    r.grain_amount = 45;
    r.texture = 25;
    r.tint = 10;
    r.point_curve_red.clone_from(&r.point_curve);
    assert!(generate_v5(&r).unwrap() == expected);
}

#[test]
fn compact_recipe_quantizes_detail_and_escapes_names() {
    let r = UniversalRecipe {
        name: "Dawn's <sky> & lake".into(),
        contrast: 17,
        clarity: -17,
        sharpness: 82,
        mid_range_sharpening: 1.37,
        vibrance: 10,
        ..Default::default()
    };
    let packet = generate_v5(&r).unwrap();
    assert!(packet == explicit(&r));
    assert!(
        std::str::from_utf8(&packet)
            .unwrap()
            .contains("Dawn&#39;s &lt;sky&gt; &amp;")
    );
}

#[test]
fn recipe_reports_parse_and_writer_failures() {
    let bad = std::str::from_utf8(CANONICAL)
        .unwrap()
        .replace("crs:SplitToningShadowSaturation=\"0\"", "");
    assert!(
        generate_v5_from_canonical_xmp(bad.as_bytes())
            .unwrap_err()
            .contains("requires all four")
    );
    for r in [
        UniversalRecipe {
            xmp_canonical_color_grading: true,
            ..Default::default()
        },
        UniversalRecipe {
            description: "bad\0comment".into(),
            ..Default::default()
        },
    ] {
        assert!(generate_v5(&r).unwrap_err().starts_with("generate np3:"));
    }
}
