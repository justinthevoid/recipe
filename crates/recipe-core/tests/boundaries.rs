#![forbid(unsafe_code)]

use recipe_core::{UniversalRecipe, np3, xmp};

#[test]
fn np3_rejects_invalid_headers_and_sizes() {
    assert!(np3::parse(&[0; 480]).is_err());
    for n in [299, 1048577] {
        let mut data = vec![0; n];
        data[..3].copy_from_slice(b"NCP");
        assert!(np3::parse(&data).is_err());
    }
}

#[test]
fn np3_tolerates_short_sections_and_retains_unknown_bytes() {
    let mut data = vec![0; 1024];
    data[..3].copy_from_slice(b"NCP");
    data[73] = 42;
    data[409..412].copy_from_slice(b"BI0");
    data[418] = 127;
    for len in 300..=data.len() {
        let mut recipe = np3::parse(&data[..len]).unwrap();
        recipe.contrast = 23;
        let output = np3::generate(&recipe).unwrap();
        assert_eq!(output.len(), len);
        assert_eq!(output[73], 42);
        assert_eq!(output[0x110], 151);
    }
}

fn packet(attrs: &str, children: &str) -> String {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/">
 <rdf:RDF><rdf:Description {attrs}>{children}</rdf:Description></rdf:RDF></x:xmpmeta>"#
    )
}

#[test]
fn xmp_rejects_bad_namespaces_values_and_points() {
    assert!(xmp::parse(b"<xmpmeta/>").is_err());
    for attrs in [
        r#"crs:Clarity2012="101""#,
        r#"crs:Exposure2012="oops""#,
        r#"crs:Temperature="1000""#,
    ] {
        assert!(xmp::parse(packet(attrs, "").as_bytes()).is_err());
    }
    let bad_curve =
        "<crs:ToneCurvePV2012><rdf:Seq><rdf:li>1,256</rdf:li></rdf:Seq></crs:ToneCurvePV2012>";
    assert!(xmp::parse(packet("", bad_curve).as_bytes()).is_err());
}

#[test]
fn xmp_prefers_modern_hsl_and_incremental_white_balance() {
    let xml = packet(
        r#"crs:HueRed="42" crs:HueAdjustmentRed="-5" crs:HueBlue="6" crs:Tint="8" crs:Temperature="4000" crs:IncrementalTint="-3""#,
        "",
    );
    let r = xmp::parse(xml.as_bytes()).unwrap();
    assert_eq!((r.red.hue, r.blue.hue), (-5, 6));
    assert_eq!((r.temperature, r.tint), (None, -3));
}

#[test]
fn xmp_escapes_attribute_text() {
    let r = UniversalRecipe {
        name: "A & B <C>".into(),
        camera_profile_name: "Profile \"1\"".into(),
        ..Default::default()
    };
    let bytes = xmp::generate(&r).unwrap();
    let xml = std::str::from_utf8(&bytes).unwrap();
    assert!(xml.contains(r#"crs:Name="A &amp; B &lt;C&gt;""#));
    assert_eq!(
        xmp::parse(&bytes).unwrap().camera_profile_name,
        r.camera_profile_name
    );
}
