//! What the XMP reader refuses and the exact text it gives, as in
//! internal/formats/xmp/xmp_test.go and camera_raw_test.go. Everything here is
//! synthetic.
#![forbid(unsafe_code)]

use recipe_core::{UniversalRecipe, xmp};

fn document(attrs: &str, children: &str) -> String {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" {attrs}>{children}</rdf:Description></rdf:RDF></x:xmpmeta>"#
    )
}
fn parse(attrs: &str, children: &str) -> Result<UniversalRecipe, String> {
    xmp::parse(document(attrs, children).as_bytes())
}

#[test]
fn values_out_of_range_name_the_setting() {
    for (key, value, field, range) in [
        ("Contrast2012", 150, "Contrast", "-100 to +100"),
        ("Contrast2012", -150, "Contrast", "-100 to +100"),
        ("Highlights2012", 150, "Highlights", "-100 to +100"),
        ("Shadows2012", -150, "Shadows", "-100 to +100"),
        ("Whites2012", 101, "Whites", "-100 to +100"),
        ("Blacks2012", -101, "Blacks", "-100 to +100"),
        ("Saturation", 150, "Saturation", "-100 to +100"),
        ("Vibrance", -150, "Vibrance", "-100 to +100"),
        ("Clarity2012", 150, "Clarity", "-100 to +100"),
        ("Sharpness", 151, "Sharpness", "0 to 150"),
        ("Sharpness", -1, "Sharpness", "0 to 150"),
        ("GrainAmount", 101, "GrainAmount", "0 to 100"),
        ("GrainFrequency", -1, "GrainFrequency", "0 to 100"),
        ("HueRed", 150, "Red Hue", "-100 to +100"),
        ("SaturationBlue", -150, "Blue Saturation", "-100 to +100"),
        ("LuminanceGreen", 150, "Green Luminance", "-100 to +100"),
        ("SplitToningShadowHue", 400, "SplitShadowHue", "0 to 360"),
        (
            "SplitToningShadowSaturation",
            -10,
            "SplitShadowSaturation",
            "0 to 100",
        ),
        (
            "SplitToningHighlightHue",
            400,
            "SplitHighlightHue",
            "0 to 360",
        ),
        (
            "SplitToningHighlightSaturation",
            150,
            "SplitHighlightSaturation",
            "0 to 100",
        ),
        ("SplitToningBalance", 101, "SplitBalance", "-100 to +100"),
    ] {
        let want = format!("validate xmp ({field}): value {value} out of range (expected {range})");
        let attribute = parse(&format!(r#"crs:{key}="{value}""#), "");
        assert_eq!(attribute.unwrap_err(), want);
        let element = parse("", &format!("<crs:{key}>{value}</crs:{key}>"));
        assert_eq!(element.unwrap_err(), want);
    }
    for value in ["10.0", "-6.0"] {
        let want = format!(
            "validate xmp (Exposure): value {:.2} out of range (expected -5.0 to +5.0)",
            value.parse::<f64>().unwrap()
        );
        let got = parse(&format!(r#"crs:Exposure2012="{value}""#), "");
        assert_eq!(got.unwrap_err(), want);
    }
}

#[test]
fn text_in_place_of_a_number_names_the_setting() {
    for (key, field, value) in [
        ("Contrast2012", "Contrast2012", "abc"),
        ("Highlights2012", "Highlights2012", "invalid"),
        ("Shadows2012", "Shadows2012", "bad-value"),
        ("Whites2012", "Whites2012", "xyz"),
        ("Blacks2012", "Blacks2012", "abc123"),
        ("Vibrance", "Vibrance", "not-number"),
        ("Clarity2012", "Clarity2012", "bad"),
        ("Sharpness", "Sharpness", "4.5"),
        ("Temperature", "Temperature", "bad"),
        ("Tint", "Tint", "xyz"),
        ("SplitToningBalance", "SplitToningBalance", "bad"),
        ("HueRed", "RedHue", "xyz"),
        ("SaturationAdjustmentBlue", "BlueSaturation", "bad"),
        ("LuminanceGreen", "GreenLuminance", "not-int"),
        ("ShadowTint", "ShadowTint", "x"),
    ] {
        assert_eq!(
            parse(&format!(r#"crs:{key}="{value}""#), "").unwrap_err(),
            format!(
                r#"parse xmp ({field}): invalid value "{value}": strconv.Atoi: parsing "{value}": invalid syntax"#
            )
        );
    }
    assert_eq!(
        parse(r#"crs:Exposure2012="not-a-number""#, "").unwrap_err(),
        r#"parse xmp (Exposure2012): invalid value "not-a-number": strconv.ParseFloat: parsing "not-a-number": invalid syntax"#
    );
}

#[test]
fn quoted_values_are_escaped_like_go() {
    for (xml, quoted) in [
        ("5&#160;x", r"5\u00a0x"),
        ("a&quot;b\\", r#"a\"b\\"#),
        ("&#9;&#10;x&#13;", r"\t\nx\r"),
        ("\u{7f}", r"\x7f"),
        ("5\u{ad}\u{200b}\u{feff}", r"5\u00ad\u200b\ufeff"),
        ("\u{e000}\u{e0001}", r"\ue000\U000e0001"),
        // Combining marks and emoji are printable.
        ("e\u{301} \u{1f600}\u{fe0f}", "e\u{301} \u{1f600}\u{fe0f}"),
    ] {
        assert_eq!(
            parse(&format!(r#"crs:Contrast2012="{xml}""#), "").unwrap_err(),
            format!(
                r#"parse xmp (Contrast2012): invalid value "{quoted}": strconv.Atoi: parsing "{quoted}": invalid syntax"#
            )
        );
    }
}

/// With several bad values, each engine must report the same one.
#[test]
fn the_first_bad_value_in_reading_order_is_reported() {
    let curve = "<crs:ToneCurvePV2012Green><rdf:Seq><rdf:li>x, 1</rdf:li></rdf:Seq></crs:ToneCurvePV2012Green>";
    // Each file lists a later setting first.
    for (attrs, children, field) in [
        (
            r#"crs:Exposure2012="x" crs:CurveRefineSaturation="101""#,
            "",
            "validate xmp (CurveRefineSaturation)",
        ),
        (
            r#"crs:SharpenRadius="x" crs:Contrast2012="x""#,
            "",
            "parse xmp (Contrast2012)",
        ),
        (
            r#"crs:Texture="x" crs:Temperature="x""#,
            "",
            "parse xmp (Temperature)",
        ),
        (
            r#"crs:HueMagenta="x" crs:SaturationRed="x""#,
            curve,
            "parse xmp (RedSaturation)",
        ),
        (
            r#"crs:SplitToningBalance="x" crs:LuminanceMagenta="x""#,
            "",
            "parse xmp (MagentaLuminance)",
        ),
        (
            r#"crs:ParametricShadows="x" crs:ColorGradeBlending="x""#,
            "",
            "parse xmp (ColorGradeBlending)",
        ),
        (
            r#"crs:RedHue="x" crs:ShadowTint="x""#,
            curve,
            "parse xmp (ToneCurvePV2012Green)",
        ),
        // Every value is read before any range is checked.
        (
            r#"crs:Contrast2012="101" crs:ShadowTint="x""#,
            "",
            "parse xmp (ShadowTint)",
        ),
        (
            r#"crs:HueRed="101" crs:GrainSize="101""#,
            "",
            "validate xmp (GrainSize)",
        ),
    ] {
        let got = parse(attrs, children).unwrap_err();
        assert!(got.starts_with(field), "{attrs}: {got}");
    }
}

#[test]
fn missing_namespaces_and_broken_xml_are_refused() {
    let whole = document(r#"crs:Contrast2012="5""#, "");
    assert_eq!(xmp::parse(whole.as_bytes()).unwrap().contrast, 5);
    for (namespace, want) in [
        ("adobe:ns:meta/", "adobe:ns:meta/"),
        (
            "http://ns.adobe.com/camera-raw-settings/1.0/",
            "camera-raw-settings",
        ),
        ("http://www.w3.org/1999/02/22-rdf-syntax-ns#", "rdf:RDF"),
    ] {
        let got = xmp::parse(whole.replace(namespace, "urn:x").as_bytes()).unwrap_err();
        assert!(got.contains("missing required namespace"), "{got}");
        assert!(got.contains(want), "{got}");
    }
    for data in [
        "",
        "no tags",
        "<x:xmpmeta><unclosed tag>",
        &whole.replace("</rdf:RDF>", ""),
        &whole.replace("Contrast2012=\"5\"", "Contrast2012=\"5"),
        &whole.replace("Contrast2012=\"5\"", "Contrast2012=\"&b;\""),
        &whole.replace("Contrast2012=\"5\"", "Contrast2012=\"\u{1}\""),
    ] {
        assert!(xmp::parse(data.as_bytes()).is_err(), "{data}");
    }
    // Every cut of the file, and UTF-16.
    for end in 0..whole.len() {
        assert!(xmp::parse(&whole.as_bytes()[..end]).is_err(), "{end}");
    }
    let utf16: Vec<u8> = whole.encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert!(xmp::parse(&utf16).is_err());
    let marked = format!("\u{feff}{whole}");
    assert_eq!(xmp::parse(marked.as_bytes()).unwrap().contrast, 5);
}

#[test]
fn absent_and_empty_settings_read_as_unset() {
    let empty = r#"crs:Exposure2012="" crs:Contrast2012="" crs:Temperature="" crs:Saturation="" crs:HueRed="" crs:SplitToningShadowHue="" crs:ColorGradeBlending="" crs:CurveRefineSaturation="""#;
    for attrs in ["", empty] {
        let want = UniversalRecipe {
            source_format: "xmp".into(),
            ..Default::default()
        };
        assert_eq!(parse(attrs, "").unwrap(), want);
    }
}

/// Go counts levels before it parses, so a file that never closes its tags
/// still gives this message.
#[test]
fn nesting_is_limited_without_end_tags() {
    let too_deep = "parse xmp: elements are nested more than 256 levels deep";
    // The document already has three levels.
    let open = |body: &str| {
        let whole = document("", body);
        whole[..whole.len() - "</rdf:Description></rdf:RDF></x:xmpmeta>".len()].to_owned()
    };
    for canonical in [false, true] {
        let error = |xml: String| xmp::parse_with_options(xml.as_bytes(), canonical).unwrap_err();
        assert_eq!(error(open(&"<a>".repeat(254))), too_deep);
        assert_eq!(error(open(&"<a>".repeat(1_000_000))), too_deep);
        assert_eq!(error(open(&("<a>".repeat(253) + "<a b='>'/>"))), too_deep);
        assert_ne!(error(open(&"<a>".repeat(253))), too_deep);
        // An unfinished tag is reported first.
        assert_ne!(
            error(open(&("<a b='".to_owned() + &"<a>".repeat(300)))),
            too_deep
        );
    }
    // None of these open a level.
    for flat in [
        "<!-- <a> -->",
        "<![CDATA[<a>]]>",
        "<?p <a> ?>",
        r#"<a b="/>"></a>"#,
        "<a b='<'/>",
        "<a/>",
    ] {
        let result = parse(r#"crs:Contrast2012="5""#, &flat.repeat(300));
        // XML does not allow "<" in a value.
        assert_eq!(result.is_ok(), !flat.contains("'<'"), "{flat}");
        assert_ne!(result.err().as_deref(), Some(too_deep), "{flat}");
    }
}

/// Every block is compared with every linked resource, so the list must not be
/// searched one by one.
#[test]
fn many_linked_resources_are_read_quickly() {
    let n = 60_000;
    let links: String = (0..n)
        .map(|i| format!(r#"<crs:A{i} rdf:resource="r{i}"/>"#))
        .collect();
    let blocks: String = (0..n)
        .map(|i| format!(r#"<rdf:Description rdf:about="s{i}"/>"#))
        .collect();
    let children = format!("{links}</rdf:Description>{blocks}<rdf:Description>");
    let started = std::time::Instant::now();
    let r = parse(r#"crs:Contrast2012="5""#, &children).unwrap();
    assert_eq!(r.contrast, 5);
    // A list needs billions of comparisons.
    assert!(started.elapsed().as_secs() < 20);
}

/// The x-default entry is matched exactly. A no-break space in the tag makes it
/// another language, and one in the text counts as blank.
#[test]
fn no_break_spaces_in_language_lists() {
    let name = |first: &str, text: &str| {
        let list = format!(
            r#"<crs:Name><rdf:Alt><rdf:li xml:lang="{first}">{text}</rdf:li><rdf:li xml:lang="fr">B</rdf:li></rdf:Alt></crs:Name>"#
        );
        parse("", &list).unwrap().name
    };
    assert_eq!(name("x-default", "A"), "A");
    assert_eq!(name("X-Default", "A"), "A");
    for tag in ["x-default\u{a0}", "\u{a0}x-default", "x\u{a0}default"] {
        assert_eq!(name(tag, "A"), "B", "{tag:?}");
    }
    assert_eq!(name("x-default", "\u{a0}"), "B");
}
