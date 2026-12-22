//! Synthetic parser cases shared with Go's np3/tagged_controls_test.go and
//! xmp/camera_raw_test.go.
#![forbid(unsafe_code)]

use recipe_core::{ConvertOptions, Format, UniversalRecipe, convert_with_options, np3, xmp};

const DESCRIPTION_TAG: u32 = 0x10100;
const CONTRAST: usize = 272;
/// Header of record 0x500, right after the version, name and base records.
const AT: usize = 64;

fn controls(r: &UniversalRecipe) -> Vec<u8> {
    np3::generate(r).unwrap()[..388].to_vec()
}
fn adjusted() -> UniversalRecipe {
    let mut r = UniversalRecipe {
        name: "Shifted".into(),
        sharpness: 62,
        clarity: 10,
        mid_range_sharpening: 1.,
        contrast: 11,
        highlights: -12,
        shadows: 13,
        whites: -14,
        blacks: 15,
        saturation: 16,
        ..Default::default()
    };
    (r.red.hue, r.red.saturation, r.red.luminance) = (21, -22, 23);
    let cg = r.color_grading.get_or_insert_default();
    (cg.shadows.hue, cg.shadows.chroma, cg.shadows.brightness) = (210, 31, -32);
    (cg.blending, cg.balance) = (40, -41);
    r
}
fn record(tag: u32, payload: &[u8]) -> Vec<u8> {
    let len = payload.len() as u32;
    [&tag.to_be_bytes(), &len.to_be_bytes(), payload].concat()
}

#[test]
fn zero_padded_neutral_parses_as_neutral() {
    let base = controls(&UniversalRecipe {
        name: "Neutral".into(),
        sharpness: 38,
        ..Default::default()
    });
    for size in [392, 393, 480, 978, 1200] {
        let mut data = base.clone();
        data.resize(size, 0);
        let r = np3::parse(&data).unwrap();
        assert_eq!(r.name, "Neutral");
        assert_eq!(
            (r.contrast, r.saturation, r.sharpness),
            (0, 0, 37),
            "{size}"
        );
        assert!(r.point_curve.is_empty());
        let zones = [r.tone_curve_shadows, r.tone_curve_darks];
        assert_eq!(zones, [0; 2]);
        assert_eq!((r.tone_curve_lights, r.tone_curve_highlights), (0, 0));
    }
}

#[test]
fn untagged_files_keep_the_estimate() {
    let mut data = vec![0x80; 380];
    data[..3].copy_from_slice(b"NCP");
    let r = np3::parse(&data).unwrap();
    assert_eq!((r.contrast, r.saturation), (3, 99));
}

#[test]
fn unknown_record_does_not_shift_curveless_controls() {
    let controls = controls(&adjusted());
    let unknown = record(0x480, &[1, 2, 3, 4, 5, 6]);
    let comment = [record(DESCRIPTION_TAG, b"Note\0\0"), vec![0; 4]].concat();
    for tail in [vec![0; 4], vec![0; 92], comment] {
        let mut want = np3::parse(&[&controls[..], &tail].concat()).unwrap();
        let data = [&controls[..AT], &unknown, &controls[AT..], &tail].concat();
        let mut got = np3::parse(&data).unwrap();
        assert_eq!(np3::generate(&got).unwrap(), data);

        let mut edited = got.clone();
        (edited.contrast, edited.red.hue) = (23, -24);
        let saved = np3::generate(&edited).unwrap();
        let r = np3::parse(&saved).unwrap();
        assert_eq!((r.contrast, r.red.hue, r.highlights), (23, -24, -12));
        assert_eq!(saved[AT..AT + unknown.len()], unknown);

        want.format_specific_binary.clear();
        got.format_specific_binary.clear();
        assert_eq!(got, want);
    }
}

#[test]
fn missing_control_record_is_neutral_and_cannot_be_edited() {
    let controls = controls(&adjusted());
    // Without the ten-byte contrast record, highlights sit where contrast was.
    let data = [
        &controls[..CONTRAST - 8],
        &controls[CONTRAST + 2..],
        &[0; 92],
    ]
    .concat();
    let mut r = np3::parse(&data).unwrap();
    assert_eq!(
        (r.contrast, r.highlights, r.saturation, r.red.hue),
        (0, -12, 16, 21)
    );
    assert_eq!(np3::generate(&r).unwrap(), data);
    r.contrast = 5;
    let error = np3::generate(&r).unwrap_err();
    assert!(error.contains("unsupported native NP3 edit"), "{error}");
}

#[test]
fn control_record_size_is_checked() {
    let controls = controls(&adjusted());
    let data = [
        &controls[..CONTRAST - 8],
        &record(0x1900, &[0x80, 1, 0, 0]),
        &controls[CONTRAST + 2..],
        &[0; 92],
    ]
    .concat();
    assert!(np3::parse(&data).is_err());
}

fn document(body: &str) -> String {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" xmlns:cr="http://ns.adobe.com/camera-raw-settings/1.0/" xmlns:o="urn:other"><rdf:RDF>{body}</rdf:RDF></x:xmpmeta>"#
    )
}
fn description(attrs: &str, children: &str) -> String {
    format!("<rdf:Description {attrs}>{children}</rdf:Description>")
}
fn parse(body: &str) -> Result<UniversalRecipe, String> {
    xmp::parse(document(body).as_bytes())
}

#[test]
fn element_form_is_read_like_attributes() {
    let r = parse(&description(
        "",
        r#"<crs:Exposure2012>1.5</crs:Exposure2012>
<crs:Contrast2012> 2<!-- note -->5
</crs:Contrast2012><crs:HueAdjustmentRed>-7</crs:HueAdjustmentRed><crs:SplitToningShadowHue>210</crs:SplitToningShadowHue>
<crs:CameraProfile>Camera &amp; Standard</crs:CameraProfile><crs:Name>Element name</crs:Name>
<crs:Look><rdf:Description crs:Contrast2012="90"><crs:Exposure2012>4</crs:Exposure2012></rdf:Description></crs:Look>"#,
    ))
    .unwrap();
    assert_eq!((r.exposure, r.contrast, r.red.hue), (1.5, 25, -7));
    assert_eq!(r.camera_profile_name, "Camera & Standard");
    assert_eq!(r.name, "Element name");
    assert_eq!(r.color_grading.unwrap().shadows.hue, 210);
    let high = "<crs:Contrast2012>101</crs:Contrast2012>";
    assert!(parse(&description("", high)).is_err());
}

#[test]
fn only_camera_raw_namespace_counts() {
    let r = parse(&description(
        r#"cr:Exposure2012="1.5" o:Contrast2012="20" Shadows2012="30" crs:Whites2012="4" o:Whites2012="40""#,
        "<cr:Vibrance>6</cr:Vibrance>
<o:Saturation>50</o:Saturation><o:Name><rdf:Alt><rdf:li>Other</rdf:li></rdf:Alt></o:Name>
<o:ToneCurvePV2012><rdf:Seq><rdf:li>0, 9</rdf:li><rdf:li>255, 255</rdf:li></rdf:Seq></o:ToneCurvePV2012>",
    ))
    .unwrap();
    assert_eq!((r.exposure, r.vibrance, r.whites), (1.5, 6, 4));
    assert_eq!((r.contrast, r.shadows, r.saturation), (0, 0, 0));
    assert_eq!(r.name, "");
    assert!(r.point_curve.is_empty());
}

#[test]
fn description_blocks_merge() {
    let curve = |y| {
        format!(
            "<crs:ToneCurvePV2012><rdf:Seq><rdf:li>0, {y}</rdf:li><rdf:li>255, 255</rdf:li></rdf:Seq></crs:ToneCurvePV2012>"
        )
    };
    let first = description(r#"crs:Exposure2012="1.5" crs:Contrast2012="5""#, &curve(3));
    let second = description(
        r#"crs:Contrast2012="7" crs:Texture="8""#,
        &format!("<crs:Shadows2012>9</crs:Shadows2012>{}", curve(4)),
    );
    let r = parse(&(first + &second)).unwrap();
    // A repeated setting takes its last value, for a curve as for a slider.
    assert_eq!((r.exposure, r.contrast), (1.5, 7));
    assert_eq!((r.texture, r.shadows), (8, 9));
    assert_eq!((r.point_curve.len(), r.point_curve[0].output), (2, 4));
}

#[test]
fn nonfinite_numbers_are_rejected() {
    for field in ["Exposure2012", "SharpenRadius"] {
        for value in ["NaN", "nan", "Inf", "-Inf", "infinity", "1e999"] {
            let want =
                format!("parse xmp ({field}): invalid value \"{value}\": not a finite number");
            for body in [
                description(&format!(r#"crs:{field}="{value}""#), ""),
                description("", &format!("<crs:{field}>{value}</crs:{field}>")),
            ] {
                assert_eq!(parse(&body).unwrap_err(), want);
            }
        }
    }
}

#[test]
fn default_language_name_comes_first() {
    let li = |lang, text| format!(r#"<rdf:li xml:lang="{lang}">{text}</rdf:li>"#);
    let default = li("x-default", "Default");
    let (fr, de) = (li("fr", "Francais"), li("de", "Deutsch"));
    for (items, want) in [
        (format!("{default}{fr}"), "Default"),
        (format!("{fr}{default}"), "Default"),
        (format!("{fr}{}{de}", li("X-Default", "Default")), "Default"),
        (format!("{}{fr}", li("x-default", "")), "Francais"),
        (format!("{fr}{de}"), "Deutsch"),
        ("<rdf:li>Plain</rdf:li>".into(), "Plain"),
    ] {
        let alt = format!("<rdf:Alt>{items}</rdf:Alt>");
        let r = parse(&description(
            "",
            &format!("<crs:Name>{alt}</crs:Name><crs:Description>{alt}</crs:Description>"),
        ))
        .unwrap();
        assert_eq!((&*r.name, &*r.description), (want, want), "{items}");
    }
}

#[test]
fn texture_vignette_and_midtone_hue_ranges() {
    for (field, min, max, limits) in [
        ("Texture", -100, 100, "-100 to +100"),
        ("PostCropVignetteAmount", -100, 100, "-100 to +100"),
        ("PostCropVignetteMidpoint", 0, 100, "0 to 100"),
        ("PostCropVignetteFeather", 0, 100, "0 to 100"),
        ("PostCropVignetteRoundness", -100, 100, "-100 to +100"),
        ("ColorGradeMidtoneHue", 0, 360, "0 to 360"),
    ] {
        let set = |n: i32| parse(&description(&format!(r#"crs:{field}="{n}""#), ""));
        assert!(set(min).is_ok() && set(max).is_ok());
        for n in [min - 1, max + 1] {
            assert_eq!(
                set(n).unwrap_err(),
                format!("validate xmp ({field}): value {n} out of range (expected {limits})")
            );
        }
    }
}

#[test]
fn canonical_grading_accepts_elements_once() {
    let elements = "<crs:SplitToningHighlightHue>200</crs:SplitToningHighlightHue><crs:SplitToningHighlightSaturation>4</crs:SplitToningHighlightSaturation>
<crs:SplitToningShadowHue>195</crs:SplitToningShadowHue><crs:SplitToningShadowSaturation>12</crs:SplitToningShadowSaturation>";
    let convert = |body: String| {
        let options = ConvertOptions {
            xmp_canonical_grading_import: true,
            ..Default::default()
        };
        convert_with_options(
            document(&body).as_bytes(),
            Format::Xmp,
            Format::Np3,
            options,
        )
    };
    let r = np3::parse(&convert(description("", elements)).unwrap()).unwrap();
    let cg = r.color_grading.unwrap();
    assert_eq!((cg.highlights.hue, cg.shadows.chroma), (200, 12));
    for body in [
        description(r#"crs:SplitToningShadowHue="195""#, elements),
        description("", &format!("{elements}<crs:ColorGradeShadowHue/>")),
        description(
            "",
            &format!(
                "{}<crs:ColorGradeHighlightHue>200</crs:ColorGradeHighlightHue>",
                elements.replace("200", "201")
            ),
        ),
    ] {
        assert!(convert(body).is_err());
    }
}
