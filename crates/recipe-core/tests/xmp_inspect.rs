//! Limits and refusals of preset inspection that the golden files do not
//! reach, as in internal/presetinspect/inspect_test.go.
#![forbid(unsafe_code)]

use recipe_core::{UniversalRecipe, inspect::inspect, np3};
use serde_json::{Value, json};
use std::fmt::Write;

fn report(data: &[u8], format: &str) -> Value {
    serde_json::from_str(&inspect(data, format).unwrap()).unwrap()
}
fn preset(attrs: &str, children: &str) -> Value {
    let data = format!(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:Description {attrs}>{children}</rdf:Description></rdf:RDF>"#
    );
    report(data.as_bytes(), "xmp")
}
/// Repeat a pattern with `#` as the count.
fn numbered(pattern: &str, n: usize) -> String {
    (0..n).fold(String::new(), |mut out, i| {
        write!(out, "{}", pattern.replace('#', &i.to_string())).unwrap();
        out
    })
}
fn len(v: &Value) -> usize {
    v.as_array().unwrap().len()
}

#[test]
fn unreadable_files_say_why() {
    for (data, want) in [
        ("<a>\u{1}</a>", "illegal character"),
        (
            r#"<?xml version="1.0" encoding="latin1"?><a/>"#,
            "only UTF-8",
        ),
        (
            r#"<!DOCTYPE a [<!ENTITY b "c">]><a>&b;</a>"#,
            "document type",
        ),
        ("<a>&b;</a>", "invalid entity"),
        ("<a>&#xD800;</a>", "invalid entity"),
        (r#"<a b:c="1"/>"#, "undeclared namespace prefix"),
        (
            r#"<a xmlns:p="u" xmlns:q="u" p:c="1" q:c="1"/>"#,
            "duplicate attribute",
        ),
        ("<a><b></b>", "unexpected end of file"),
        ("<a><b></a></b>", "mismatched end tag"),
        ("<a/><b/>", "more than one root"),
    ] {
        let got = inspect(data.as_bytes(), "xmp").unwrap_err();
        assert!(got.contains(want), "{data}: {got}");
    }
    let mut np3 = b"NCP\0\0\0\x01\0\0\0\0\x040310\0\0\x02\0\0\0\x01\x2c".to_vec();
    np3.extend([b'n'; 290]);
    let cut = inspect(&np3, "np3").unwrap_err();
    assert!(cut.contains("truncated record"), "{cut}");
    np3[20..24].fill(0xff);
    let huge = inspect(&np3, "np3").unwrap_err();
    assert!(huge.contains("truncated record"), "{huge}");
}

#[test]
fn output_is_bounded() {
    let text = "é".repeat(5000);
    let new = format!(r#" crs:New#="{}""#, "é".repeat(200));
    let d = preset(
        &format!(
            r#"crs:CameraProfile="{text}"{}{}"#,
            numbered(&new, 1000),
            numbered(r#" crs:Table_#="x""#, 1000)
        ),
        "",
    );
    assert_eq!(len(&d["notUnderstood"]), 256);
    assert_eq!(d["notUnderstoodCount"], 1000);
    let profile = &d["fields"]["CameraProfile"];
    assert_eq!(profile["value"].as_str().unwrap().len(), 1024);
    assert_eq!(profile["cutFrom"], 10_000);
    let tables = &d["fields"]["Tables"];
    assert_eq!(
        (len(&tables["value"]), &tables["cutFrom"]),
        (64, &json!(1000))
    );

    let d = preset(&format!(r#"crs:Table_{}="x""#, "A".repeat(129)), "");
    let cut = "A".repeat(128) + "...";
    assert_eq!(d["fields"]["Tables"]["value"], json!([cut]));

    let curve = format!(
        "<crs:ToneCurvePV2012><rdf:Seq>{}</rdf:Seq></crs:ToneCurvePV2012>",
        "<rdf:li>1,1</rdf:li>".repeat(257)
    );
    let d = preset("", &curve);
    let field = &d["fields"]["ToneCurvePV2012"];
    assert_eq!(field["reason"], "too_many_points");
    assert_eq!(field["raw"].as_str().unwrap().len(), 256);
}

#[test]
fn look_parameters_are_listed_once_and_bounded() {
    let look = |parameters: &str| {
        let children =
            format!("<crs:Look><rdf:Description>{parameters}</rdf:Description></crs:Look>");
        preset("", &children)["lookParameters"].clone()
    };
    let two = look(r#"<crs:Parameters crs:Contrast2012="5"/><crs:Parameters crs:Table_AB12="x"/>"#);
    for id in ["Contrast2012", "Tables"] {
        assert_eq!(two["fields"][id]["reason"], "duplicate", "{id}");
    }
    let many = look(&format!(
        "<crs:Parameters{}/>",
        numbered(r#" crs:New#="1""#, 1000)
    ));
    assert_eq!(len(&many["notUnderstood"]), 256);
    assert_eq!(many["notUnderstoodCount"], 1000);
    assert!(preset(r#"crs:Contrast2012="5""#, "")["lookParameters"].is_null());
}

/// Nothing in a plain Recipe export may look like an unknown setting.
#[test]
fn a_recipe_export_is_understood() {
    let r = UniversalRecipe {
        name: "Clean".into(),
        ..Default::default()
    };
    let d = report(&np3::generate(&r).unwrap(), "np3");
    assert_eq!(d["notUnderstoodCount"].as_u64().unwrap_or(0), 0);
    assert_eq!(len(&d["notSettings"]), 18);
    let first = &d["notSettings"][0];
    assert_eq!(
        [&first["name"], &first["raw"], &first["meaning"]],
        ["0x00000300", "0020", "format"]
    );
    assert_eq!(d["fields"]["basePictureControl"]["state"], "set");
}

/// Only the exact tag is the default language.
#[test]
fn no_break_spaces_in_language_tags() {
    let name = |tag: &str| {
        let list = format!(
            r#"<crs:Name><rdf:Alt><rdf:li xml:lang="{tag}">A</rdf:li><rdf:li xml:lang="fr">B</rdf:li></rdf:Alt></crs:Name>"#
        );
        preset("", &list)["fields"]["Name"]["value"].clone()
    };
    assert_eq!(name("x-default"), "A");
    for tag in ["x-default\u{a0}", "\u{a0}x-default", "x\u{a0}default"] {
        assert_eq!(name(tag), "B", "{tag:?}");
    }
}
