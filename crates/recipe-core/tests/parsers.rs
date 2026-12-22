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
fn every_historical_writer_still_reads() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../internal/formats/np3/testdata/history");
    let expected = std::fs::read(dir.join("expected.json")).unwrap();
    let files: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(&expected).unwrap();
    for (name, want) in files {
        let data = std::fs::read(dir.join(&name)).unwrap();
        if let Some(error) = want.get("error") {
            assert_eq!(np3::parse(&data).unwrap_err(), *error, "{name}");
            continue;
        }
        let r = np3::parse(&data).unwrap();
        assert!(np3::generate(&r).unwrap() == data, "{name}");
        // The same holds for a damaged file that still reads.
        for i in 3..data.len() {
            let mut damaged = data.clone();
            damaged[i] ^= (1 + i % 255) as u8;
            if let Ok(r) = np3::parse(&damaged) {
                keeps_bytes(&r, &damaged);
            }
        }
        let mut edited = r.clone();
        (edited.contrast, edited.sharpness) = (-31, 75);
        if name.starts_with("275ff1b") {
            refuses(&edited);
        } else {
            let e = np3::parse(&np3::generate(&edited).unwrap()).unwrap();
            assert_eq!((e.contrast, e.sharpness, e.clarity), (-31, 75, r.clarity));
            assert_eq!(e.color_grading, r.color_grading, "{name}");
        }
        let got: UniversalRecipe = serde_json::from_value(want["recipe"].clone()).unwrap();
        let mut r = r;
        r.format_specific_binary.clear();
        r.metadata.clear();
        assert_eq!(r, got, "{name}");
    }
}

fn refuses(r: &UniversalRecipe) {
    let error = np3::generate(r).unwrap_err();
    assert!(error.contains("unsupported native NP3 edit"), "{error}");
}
fn keeps_bytes(r: &UniversalRecipe, data: &[u8]) {
    assert!(np3::generate(r).unwrap() == data);
}

#[test]
fn controls_before_an_unreadable_tail() {
    let controls = controls(&adjusted());
    let unknown = record(0x480, &[1, 2, 3, 4, 5, 6]);
    let junk = [vec![0xff; 8], vec![0; 84]].concat();
    let data = [
        &controls[..CONTRAST - 8],
        &record(0x1900, &[0x8b, 1, 0, 0]),
        &controls[CONTRAST + 2..],
        &junk,
    ]
    .concat();
    assert!(np3::parse(&data).is_err());

    let data = [&controls[..], &junk].concat();
    let mut r = np3::parse(&data).unwrap();
    keeps_bytes(&r, &data);
    r.contrast = 19;
    let saved = np3::generate(&r).unwrap();
    assert_eq!(np3::parse(&saved).unwrap().contrast, 19);

    // Shifted controls are read by tag here too.
    let data = [&controls[..AT], &unknown, &controls[AT..], &junk].concat();
    let mut r = np3::parse(&data).unwrap();
    keeps_bytes(&r, &data);
    assert_eq!((r.contrast, r.sharpness, r.red.hue), (11, 62, 21));
    r.description = "Changed".into();
    refuses(&r);

    let data = [&controls[..CONTRAST - 8], &junk].concat();
    let mut r = np3::parse(&data).unwrap();
    keeps_bytes(&r, &data);
    r.saturation = 40;
    refuses(&r);
}

#[test]
fn save_keeps_unedited_bytes() {
    let mut data = controls(&adjusted());
    data.resize(480, 0);
    // An unset highlights value, a stray blending value and a hue out of range.
    (data[282], data[384]) = (0xff, 5);
    data[368..370].copy_from_slice(&[0x0f, 0xff]);
    let mut r = np3::parse(&data).unwrap();
    keeps_bytes(&r, &data);
    r.contrast = 19;
    data[CONTRAST] = 128 + 19;
    keeps_bytes(&r, &data);
    r.color_grading.as_mut().unwrap().shadows.hue = 5;
    data[368..370].copy_from_slice(&[0x80, 5]);
    keeps_bytes(&r, &data);
}

#[test]
fn description_edits() {
    let controls = controls(&adjusted());
    let (head, body) = controls.split_at(AT);
    let unknown = record(0x480, &[1, 2, 3, 4, 5, 6]);
    let later = record(0x10200, &[7, 8]);
    let comment = record(DESCRIPTION_TAG, b"Note\0\0");
    let mut fixed = vec![0; 92];
    fixed[4..12].copy_from_slice(b"\0\0\0\x06Note");
    for (data, old) in [
        ([head, &unknown, body, &comment, &[0; 4]].concat(), "Note"),
        (
            [head, &unknown, body, &comment, &later, &[0; 40]].concat(),
            "Note",
        ),
        ([head, &unknown, body, &[0; 92]].concat(), ""),
        ([head, &unknown, body].concat(), ""),
        ([head, body, &[0; 92]].concat(), ""),
        ([head, body, &fixed].concat(), "Note"),
    ] {
        let mut r = np3::parse(&data).unwrap();
        assert_eq!(r.description, old);
        keeps_bytes(&r, &data);
        (r.description, r.contrast) = ("Changed".into(), 19);
        let saved = np3::generate(&r).unwrap();
        let got = np3::parse(&saved).unwrap();
        assert_eq!((&*got.description, got.contrast), ("Changed", 19));
        assert_eq!((got.red.hue, got.color_grading.unwrap().balance), (21, -41));
        let holds = |file: &[u8], record: &[u8]| file.windows(record.len()).any(|w| w == record);
        for record in [&unknown, &later] {
            assert_eq!(holds(&saved, record), holds(&data, record));
        }
    }
    // Something unknown follows the footer, so there is no safe place.
    let mut tail = [0; 92];
    tail[60] = 1;
    let mut r = np3::parse(&[head, &unknown, body, &tail].concat()).unwrap();
    r.description = "Changed".into();
    refuses(&r);
}

#[test]
fn names_come_from_their_record() {
    let controls = controls(&adjusted());
    // A record in front of the name, and no record 0x1400: the footer lands at 388.
    let moved = [
        &controls[..16],
        &record(0x150, &[1, 2]),
        &controls[16..214],
        &controls[224..],
        &[0; 4],
    ]
    .concat();
    assert_eq!(moved.len(), 392);
    let r = np3::parse(&moved).unwrap();
    assert_eq!((&*r.name, r.contrast), ("Shifted", 11));
    for (raw, want) in [
        ("Café".as_bytes(), "Café"),
        (b"\0OldPreset", ""),
        (b"A\x01\tB\xff\xe2\x82C\xc2\x85", "ABC"),
    ] {
        for size in [392, 480] {
            let mut data = controls.clone();
            data[24..44].fill(0);
            data[24..24 + raw.len()].copy_from_slice(raw);
            data.resize(size, 0);
            assert_eq!(np3::parse(&data).unwrap().name, want);
        }
    }
    let missing = [&controls[..16], &controls[44..], &[0; 92]].concat();
    let r = np3::parse(&missing).unwrap();
    assert_eq!((&*r.name, r.contrast), ("", 11));
}

/// Record 0x800 is contrast in older Picture Controls and 0x1400 belongs to
/// Quick Sharp. Neither is film grain.
#[test]
fn sharpening_records_are_not_grain() {
    let controls = controls(&adjusted());
    let unknown = record(0x480, &[1, 2, 3, 4, 5, 6]);
    let native =
        include_bytes!("../../../internal/formats/np3/testdata/bi0-curve-offset.np3").to_vec();
    for mut data in [
        [&controls[..], &[0; 92]].concat(),
        [&controls[..AT], &unknown, &controls[AT..], &[0; 92]].concat(),
        native,
    ] {
        for quick_sharp in [0x81, 0x82] {
            for (tag, value) in [(0x800u64, [0x84, 4]), (0x1400, [quick_sharp, 1])] {
                let header = (tag << 32 | 2).to_be_bytes();
                let i = data.windows(8).position(|w| w == header).unwrap();
                data[i + 8..i + 10].copy_from_slice(&value);
            }
            let r = np3::parse(&data).unwrap();
            assert_eq!((r.grain_amount, r.grain_size), (0, 0));
            keeps_bytes(&r, &data);
        }
    }
    let mut untagged = vec![0x80; 380];
    untagged[..3].copy_from_slice(b"NCP");
    (untagged[0x66], untagged[0xde]) = (0x84, 0x81);
    let r = np3::parse(&untagged).unwrap();
    assert_eq!((r.grain_amount, r.grain_size), (0, 0));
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

/// XML 1.0 cannot hold these characters, not even escaped.
#[test]
fn control_characters_never_reach_xml() {
    let r = UniversalRecipe {
        name: "A\u{1}B\u{b}\u{fffe}\u{1f600}".into(),
        camera_profile_name: "C\u{2}".into(),
        ..Default::default()
    };
    let out = String::from_utf8(xmp::generate(&r).unwrap()).unwrap();
    assert!(out.contains("A\u{fffd}B\u{fffd}\u{fffd}\u{1f600}"));
    assert!(!out.contains(|c: char| c < ' ' && c != '\n'));
    xmp::parse(out.as_bytes()).unwrap();
}

/// One odd value of a setting NP3 cannot hold must not cost the whole preset.
#[test]
fn unused_settings_are_not_limited() {
    let r = parse(&description(r#"crs:Contrast2012="7" crs:Texture="105" crs:PostCropVignetteAmount="-101" crs:PostCropVignetteMidpoint="-5" crs:PostCropVignetteFeather="105" crs:PostCropVignetteRoundness="101""#, "")).unwrap();
    assert_eq!((r.contrast, r.texture), (7, 105));
    assert_eq!((r.vignette_amount, r.vignette_midpoint), (-101, -5));
    assert_eq!((r.vignette_feather, r.vignette_roundness), (105, 101));
}

#[test]
fn midtone_hue_is_limited_when_written() {
    for (value, want) in [(-1, 0), (0, 0), (54, 54), (360, 360), (361, 360)] {
        let body = description(
            &format!(r#"crs:ColorGradeMidtoneSat="10" crs:ColorGradeMidtoneHue="{value}""#),
            "",
        );
        let out = xmp::generate(&parse(&body).unwrap()).unwrap();
        let r = xmp::parse(&out).unwrap();
        assert_eq!(r.color_grading.unwrap().midtone.hue, want, "{value}");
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

#[test]
fn only_rdf_containers_count() {
    let seq =
        |p: &str, y| format!("<{p}:Seq><{p}:li>0, {y}</{p}:li><{p}:li>255, 255</{p}:li></{p}:Seq>");
    let r = parse(&format!(
        r#"<rdf:Description crs:Contrast2012="12"><crs:ToneCurvePV2012>{}{}</crs:ToneCurvePV2012>
<crs:ToneCurvePV2012Red>{}</crs:ToneCurvePV2012Red><crs:Name><rdf:Alt><rdf:li>Mine</rdf:li><o:li>Not mine</o:li></rdf:Alt><o:Alt><rdf:li>Other</rdf:li></o:Alt></crs:Name></rdf:Description>
<o:Description crs:Shadows2012="98"><crs:Contrast2012>99</crs:Contrast2012></o:Description>"#,
        seq("rdf", 9),
        seq("o", 7),
        seq("o", 9)
    ))
    .unwrap();
    assert_eq!((r.contrast, r.shadows, &*r.name), (12, 0, "Mine"));
    assert_eq!((r.point_curve.len(), r.point_curve[0].output), (2, 9));
    assert!(r.point_curve_red.is_empty());
    for body in ["", r#"<o:Description crs:Contrast2012="12"/>"#] {
        // A preset without any settings is neutral.
        assert_eq!(parse(body).unwrap().contrast, 0);
        let canonical = xmp::parse_with_options(document(body).as_bytes(), true);
        assert!(canonical.is_err());
    }
}

#[test]
fn last_name_and_description_win() {
    for field in ["Name", "Description"] {
        let alt =
            |text| format!("<crs:{field}><rdf:Alt><rdf:li>{text}</rdf:li></rdf:Alt></crs:{field}>");
        let plain = |text| format!("<crs:{field}>{text}</crs:{field}>");
        let attr = |text| format!(r#"crs:{field}="{text}""#);
        for (body, want) in [
            (
                description("", &alt("Old")) + &description(&attr("New"), ""),
                "New",
            ),
            (description("", &(alt("Old") + &plain(" New "))), "New"),
            (description(&attr("Old"), &alt("New")), "New"),
            (description(&attr("Old"), &alt("")), "Old"),
            (description("", &plain("Note")), "Note"),
            (description(&attr("A\tnote"), ""), "A note"),
        ] {
            let r = parse(&body).unwrap();
            let got = if field == "Name" {
                r.name
            } else {
                r.description
            };
            assert_eq!(got, want, "{body}");
        }
    }
}

#[test]
fn only_decimal_numbers_count() {
    let read = |value: &str| parse(&description(&format!(r#"crs:Exposure2012="{value}""#), ""));
    for (value, want) in [
        ("1.25", 1.25),
        ("+0.50", 0.5),
        ("-1", -1.),
        (".5", 0.5),
        ("1.", 1.),
        ("1e-1", 0.1),
        ("+1.5E+0", 1.5),
    ] {
        assert_eq!(read(value).unwrap().exposure, want, "{value}");
    }
    let error = |value, reason: &str| {
        let want = format!("parse xmp (Exposure2012): invalid value \"{value}\": {reason}");
        assert_eq!(read(value).unwrap_err(), want);
    };
    for value in ["-NaN", "+inf"] {
        error(value, "not a finite number");
    }
    for value in [
        "0x1p0", "1_0e-1", "1_0", ".", "e1", "1e", "+", "1,5", " 1", "--1",
    ] {
        error(
            value,
            &format!("strconv.ParseFloat: parsing \"{value}\": invalid syntax"),
        );
    }
}

#[test]
fn canonical_grading_checks_ranges_first() {
    let body = document(&description(r#"crs:Contrast2012="101""#, ""));
    let options = ConvertOptions {
        xmp_canonical_grading_import: true,
        ..Default::default()
    };
    let error = convert_with_options(body.as_bytes(), Format::Xmp, Format::Np3, options);
    let want = "validate xmp (Contrast): value 101 out of range (expected -100 to +100)";
    assert!(error.unwrap_err().to_string().ends_with(want));
}
