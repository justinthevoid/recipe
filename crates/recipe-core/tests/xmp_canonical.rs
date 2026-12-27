//! Explicit canonical color grading, as in canonical_grading_test.go of
//! internal/formats/xmp.
#![forbid(unsafe_code)]

use recipe_core::{
    UniversalRecipe,
    models::{ColorGrading, ColorGradingZone},
    xmp::{self, GenerateOptions},
};

fn fixture() -> UniversalRecipe {
    let zone = |hue, chroma, brightness| ColorGradingZone {
        hue,
        chroma,
        brightness,
    };
    UniversalRecipe {
        name: "Canonical grading fixture".into(),
        contrast: 80,
        split_balance: 23,
        color_grading: Some(ColorGrading {
            highlights: zone(200, 4, -20),
            midtone: zone(50, 10, 75),
            shadows: zone(195, 12, -15),
            blending: 0,
            balance: 23,
        }),
        ..Default::default()
    }
}
fn export(r: &UniversalRecipe) -> Result<String, String> {
    let options = GenerateOptions {
        canonical_color_grading: true,
        ..Default::default()
    };
    xmp::generate_with_options(r, options).map(|data| String::from_utf8(data).unwrap())
}
fn import(xml: &str) -> Result<UniversalRecipe, String> {
    xmp::parse_with_options(xml.as_bytes(), true)
}

const FOUR: &str = r#"crs:SplitToningHighlightHue="200" crs:SplitToningHighlightSaturation="4" crs:SplitToningShadowHue="195" crs:SplitToningShadowSaturation="12""#;

fn document(attrs: &str) -> String {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" {attrs}/></rdf:RDF></x:xmpmeta>"#
    )
}

#[test]
fn export_and_import_keep_the_wheels() {
    let r = fixture();
    let xml = export(&r).unwrap();
    assert_eq!(xml.as_bytes(), xmp::generate(&r).unwrap());
    for attr in [
        r#"SplitToningHighlightHue="200""#,
        r#"SplitToningHighlightSaturation="4""#,
        r#"SplitToningShadowHue="195""#,
        r#"SplitToningShadowSaturation="12""#,
        r#"SplitToningBalance="23""#,
        r#"ColorGradeHighlightLum="-20""#,
        r#"ColorGradeMidtoneHue="50""#,
        r#"ColorGradeMidtoneSat="10""#,
        r#"ColorGradeMidtoneLum="75""#,
        r#"ColorGradeShadowLum="-15""#,
        r#"ColorGradeBlending="0""#,
    ] {
        assert_eq!(xml.matches(&format!("crs:{attr}")).count(), 1, "{attr}");
    }
    let parsed = import(&xml).unwrap();
    assert_eq!(parsed, xmp::parse(xml.as_bytes()).unwrap());
    assert!(parsed.xmp_canonical_color_grading);
    assert_eq!(parsed.color_grading, r.color_grading);
    // The wheels own these values now.
    assert_eq!(
        [
            parsed.split_highlight_hue,
            parsed.split_highlight_saturation,
            parsed.split_shadow_hue,
            parsed.split_shadow_saturation,
            parsed.split_balance
        ],
        [0; 5]
    );
}

#[test]
fn explicit_zeros_are_kept() {
    let r = UniversalRecipe {
        color_grading: Some(Default::default()),
        ..Default::default()
    };
    let parsed = import(&export(&r).unwrap()).unwrap();
    assert_eq!(parsed.color_grading, r.color_grading);
    assert!(parsed.xmp_canonical_color_grading);
    let zeros = r#"crs:SplitToningHighlightHue="0" crs:SplitToningHighlightSaturation="0" crs:SplitToningShadowHue="0" crs:SplitToningShadowSaturation="0" crs:ColorGradeHighlightHue="0" crs:ColorGradeHighlightSat="0" crs:ColorGradeShadowHue="0" crs:ColorGradeShadowSat="0""#;
    import(&document(zeros)).unwrap();
}

#[test]
fn export_refuses_what_adobe_cannot_hold() {
    type Change = fn(&mut UniversalRecipe, &mut ColorGrading);
    let cases: [(Change, &str); 12] = [
        (
            |_, g| g.highlights.chroma = -1,
            "SplitToningHighlightSaturation): canonical grading value -1 out of range [0, 100]",
        ),
        (
            |_, g| g.shadows.chroma = -1,
            "SplitToningShadowSaturation): canonical grading value -1 out of range [0, 100]",
        ),
        (
            |_, g| g.midtone.chroma = -1,
            "ColorGradeMidtoneSat): canonical grading value -1 out of range [0, 100]",
        ),
        (
            |_, g| g.shadows.chroma = 101,
            "SplitToningShadowSaturation): canonical grading value 101 out of range [0, 100]",
        ),
        (
            |_, g| g.highlights.hue = 361,
            "SplitToningHighlightHue): canonical grading value 361 out of range [0, 360]",
        ),
        (
            |_, g| g.midtone.brightness = -101,
            "ColorGradeMidtoneLum): canonical grading value -101 out of range [-100, 100]",
        ),
        (
            |_, g| g.blending = 101,
            "ColorGradeBlending): canonical grading value 101 out of range [0, 100]",
        ),
        (
            |r, _| r.split_balance = -9,
            "SplitToningBalance): independent balance conflicts with ColorGrading",
        ),
        (
            |r, _| r.split_highlight_hue = 201,
            "SplitToningHighlightHue): independent SplitToning value 201 conflicts with canonical ColorGrading value 200",
        ),
        // One value makes the other three zeros count.
        (
            |r, _| r.split_highlight_saturation = 4,
            "SplitToningHighlightHue): independent SplitToning value 0 conflicts with canonical ColorGrading value 200",
        ),
        // Ranges come before conflicts, and the refinement range before both.
        (
            |r, g| (r.split_balance, g.blending) = (-9, 101),
            "ColorGradeBlending): canonical grading value 101 out of range [0, 100]",
        ),
        (
            |r, g| (r.xmp_point_curve_refine_saturation, g.blending) = (Some(101), 101),
            "CurveRefineSaturation): value 101 out of range [0, 100]",
        ),
    ];
    for (change, want) in cases {
        let mut r = fixture();
        let mut grading = r.color_grading.unwrap();
        change(&mut r, &mut grading);
        r.color_grading = Some(grading);
        assert_eq!(export(&r).unwrap_err(), format!("generate xmp ({want}"));
    }
    let mut r = fixture();
    (r.split_highlight_hue, r.split_highlight_saturation) = (200, 4);
    (r.split_shadow_hue, r.split_shadow_saturation) = (195, 12);
    export(&r).unwrap();
    r = fixture();
    r.color_grading = None;
    assert_eq!(
        export(&r).unwrap_err(),
        "generate xmp (ColorGrading): explicit canonical grading requires ColorGrading"
    );
    // Without the option, Nikon's signed chroma is written as it is.
    for zone in 0..3 {
        let mut r = fixture();
        let g = r.color_grading.as_mut().unwrap();
        [&mut g.highlights, &mut g.midtone, &mut g.shadows][zone].chroma = -10;
        xmp::generate(&r).unwrap();
    }
}

#[test]
fn import_names_the_setting_it_refuses() {
    let missing = "explicit canonical grading import requires all four";
    let plain = "must be nonempty, unique and in the Camera Raw namespace";
    for (attrs, field, want) in [
        ("".into(), "SplitToningHighlightHue", missing),
        (
            FOUR.replace(r#"crs:SplitToningShadowHue="195" "#, ""),
            "SplitToningShadowHue",
            missing,
        ),
        (
            format!(r#"{FOUR} crs:ColorGradeHighlightSat="0""#),
            "SplitToningHighlightSaturation",
            "4 conflicts with ColorGradeHighlightSat value 0",
        ),
        (
            format!(r#"{FOUR} crs:ColorGradeShadowHue="196""#),
            "SplitToningShadowHue",
            "195 conflicts with ColorGradeShadowHue value 196",
        ),
        (
            FOUR.replace(r#""4""#, r#""0""#) + r#" crs:ColorGradeHighlightSat="4""#,
            "SplitToningHighlightSaturation",
            "0 conflicts with ColorGradeHighlightSat value 4",
        ),
        (
            FOUR.replace(r#""4""#, r#""-1""#),
            "SplitHighlightSaturation",
            "out of range",
        ),
        (
            FOUR.replace(r#""195""#, r#""361""#),
            "SplitShadowHue",
            "out of range",
        ),
        (
            FOUR.replace(r#""4""#, r#""4.5""#),
            "SplitToningHighlightSaturation",
            "invalid syntax",
        ),
        (
            format!(r#"{FOUR} crs:ColorGradeShadowSat="bad""#),
            "ColorGradeShadowSat",
            "invalid syntax",
        ),
        (
            format!(r#"{FOUR} crs:ColorGradeMidtoneSat="-1""#),
            "ColorGradeMidtoneSat",
            "out of range",
        ),
        (
            format!(r#"{FOUR} crs:ColorGradeHighlightLum="101""#),
            "ColorGradeHighlightLum",
            "out of range",
        ),
        (
            format!(r#"{FOUR} crs:ColorGradeBlending="101""#),
            "ColorGradeBlending",
            "out of range",
        ),
        (
            format!(r#"{FOUR} crs:ColorGradeHighlightHue="""#),
            "ColorGradeHighlightHue",
            plain,
        ),
        (
            format!(r#"{FOUR} xmlns:o="urn:other" o:ColorGradeHighlightHue="200""#),
            "ColorGradeHighlightHue",
            plain,
        ),
    ] {
        let got = import(&document(&attrs)).unwrap_err();
        assert!(got.contains(&format!("xmp ({field}): ")), "{attrs}: {got}");
        assert!(got.contains(want), "{attrs}: {got}");
    }
    // Rust's XML parser refuses a repeated attribute itself.
    for repeated in ["SplitToningHighlightHue", "ColorGradeShadowSat"] {
        let attrs = format!(r#"{FOUR} crs:{repeated}="0" crs:{repeated}="0""#);
        assert!(import(&document(&attrs)).is_err());
    }
}

#[test]
fn aliases_may_agree() {
    let only = document(FOUR);
    let r = import(&only).unwrap();
    let g = r.color_grading.unwrap();
    assert_eq!((g.highlights.chroma, g.shadows.chroma), (4, 12));
    assert_eq!(r, xmp::parse(only.as_bytes()).unwrap());
    import(&document(&format!(
        r#"{FOUR} crs:ColorGradeHighlightHue="200" crs:ColorGradeHighlightSat="004" crs:ColorGradeShadowHue="195" crs:ColorGradeShadowSat="12""#
    )))
    .unwrap();
    // By default the Split Toning slots win over zeros in the aliases.
    let zeros = document(&format!(
        r#"{FOUR} crs:ColorGradeHighlightHue="0" crs:ColorGradeHighlightSat="0" crs:ColorGradeShadowHue="0" crs:ColorGradeShadowSat="0""#
    ));
    let g = xmp::parse(zeros.as_bytes()).unwrap().color_grading.unwrap();
    assert_eq!((g.highlights.chroma, g.shadows.chroma), (4, 12));
}

#[test]
fn one_rdf_description_must_own_the_wheels() {
    let base = document(FOUR);
    let other = |xml: &str| {
        xml.replacen(
            "<rdf:Description",
            r#"<other:Description xmlns:other="urn:other""#,
            1,
        )
    };
    let (highlights, shadows) = FOUR.split_once(" crs:SplitToningShadowHue").unwrap();
    for (what, xml) in [
        (
            "two owners",
            document(&format!(r#"{highlights} rdf:about="A""#)).replace(
                "</rdf:RDF>",
                &format!(
                    r#"<rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" rdf:about="B" crs:SplitToningShadowHue{shadows}/></rdf:RDF>"#
                ),
            ),
        ),
        ("foreign description", other(&base)),
        (
            "foreign RDF",
            base.replace("<rdf:RDF ", r#"<other:RDF xmlns:other="urn:other" "#)
                .replace("</rdf:RDF>", "</other:RDF>")
                // Declared outside for the description.
                .replace("<x:xmpmeta ", r#"<x:xmpmeta xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" "#),
        ),
        (
            "foreign metadata",
            base.replace(
                r#"xmlns:x="adobe:ns:meta/""#,
                r#"xmlns:x="urn:other" xmlns:original="adobe:ns:meta/""#,
            ),
        ),
        (
            "another resource",
            base.replace(
                "</rdf:RDF>",
                r#"<rdf:Description rdf:about="other"/></rdf:RDF>"#,
            ),
        ),
        (
            "wrapped",
            base.replace("<rdf:Description", "<wrapper><rdf:Description")
                .replace("</rdf:RDF>", "</wrapper></rdf:RDF>"),
        ),
    ] {
        assert_eq!(
            import(&xml).unwrap_err(),
            "parse xmp (rdf:Description): explicit canonical grading requires one RDF Description inside the XMP metadata/RDF container",
            "{what}"
        );
    }
    let renamed = base
        .replace("x:xmpmeta", "m:xmpmeta")
        .replace("xmlns:x=", "xmlns:m=")
        .replace("xmlns:rdf=", "xmlns:r=")
        .replace("rdf:", "r:")
        .replace("xmlns:crs=", "xmlns:c=")
        .replace("crs:", "c:");
    assert_eq!(import(&renamed), import(&base));
}
