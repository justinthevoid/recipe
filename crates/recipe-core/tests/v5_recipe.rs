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
fn reject_grading_before_encoding() {
    for n in [101, 516222, i32::MAX as i64, i64::MAX, i64::MIN] {
        let mut r = UniversalRecipe::default();
        r.color_grading.get_or_insert_default().shadows.brightness = n;
        assert_eq!(
            generate_v5(&r).unwrap_err(),
            format!("generate np3: shadows: color grading brightness must be -100 to 100, got {n}")
        );
        let split = UniversalRecipe {
            split_highlight_saturation: n,
            ..Default::default()
        };
        assert!(generate_v5(&split).is_err());
        let packet = format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:RDF><rdf:Description crs:SplitToningHighlightHue="0" crs:SplitToningHighlightSaturation="0" crs:SplitToningShadowHue="0" crs:SplitToningShadowSaturation="0" crs:ColorGradeShadowLum="{n}"/></rdf:RDF></x:xmpmeta>"#
        );
        assert_eq!(
            generate_v5_from_canonical_xmp(packet.as_bytes()).unwrap_err(),
            format!(
                "parse xmp: parse xmp (ColorGradeShadowLum): canonical grading value {n} out of range [-100, 100]"
            )
        );
    }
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
