//! The Go suite writes these files. Run `go test ./internal/presetinspect -update`.
#![forbid(unsafe_code)]
use recipe_core::inspect::inspect;
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

fn outcome(data: &[u8], format: &str) -> String {
    inspect(data, format).unwrap_or_else(|e| format!("error: {e}"))
}

/// Truncated and byte-flipped copies, in the same order as the Go test.
fn mutations(data: &[u8], mut visit: impl FnMut(&[u8])) {
    for end in (0..data.len()).step_by((data.len() / 150).max(1)) {
        visit(&data[..end]);
    }
    let mut state = 1u32;
    let mut next = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 8) as usize
    };
    for _ in 0..800 {
        let mut changed = data.to_vec();
        for _ in 0..1 + next() % 3 {
            let at = next() % changed.len();
            changed[at] ^= (1 + next() % 255) as u8;
        }
        visit(&changed);
    }
}

fn golden(name: &str) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../internal/presetinspect/testdata");
    let data = fs::read(dir.join(name)).unwrap();
    let (_, format) = name.split_once('.').unwrap();
    let mut digest = Sha256::new();
    mutations(&data, |changed| {
        digest.update(outcome(changed, format));
        digest.update("\n");
    });
    let got = format!(
        "{}\nmutations sha256 {:x}\n",
        outcome(&data, format),
        digest.finalize()
    );
    let want = fs::read_to_string(dir.join(format!("{name}.golden"))).unwrap();
    assert_eq!(got, want, "{name}");
}

macro_rules! goldens {
    ($($test:ident $name:literal)*) => {$(#[test] fn $test() { golden($name) })*};
}
goldens! {
    attributes_xmp "attributes.xmp"
    elements_xmp "elements.xmp"
    problems_xmp "problems.xmp"
    references_xmp "references.xmp"
    looks_xmp "looks.xmp"
    spellings_xmp "spellings.xmp"
    settings_xmp "settings.xmp"
    curve_np3 "curve.np3"
    sliders_np3 "sliders.np3"
    problems_np3 "problems.np3"
    old_writer_np3 "old-writer.np3"
}

#[test]
fn hostile_files_return_errors() {
    let np3 = |rest: &str| format!("NCP\0\0\0\x01\0\0\0\0\x040310{rest}");
    let many = |pattern: &str, n: usize| -> String {
        (0..n)
            .map(|i| pattern.replace('#', &i.to_string()))
            .collect()
    };
    for (format, data, want) in [
        ("dng", String::new(), "unknown format: dng"),
        ("xmp", String::new(), "no root element"),
        ("xmp", "<html></html>".into(), "no rdf:RDF element"),
        ("xmp", "<!DOCTYPE a><a/>".into(), "document type"),
        ("xmp", "<a>".repeat(257), "nested too deeply"),
        (
            "xmp",
            format!("<a>{}", "<b/>".repeat(100_000)),
            "too many elements",
        ),
        (
            "xmp",
            format!("<a{}/>", many(r#" a#="""#, 4097)),
            "too many attributes",
        ),
        (
            "xmp",
            format!("<a{}/>", many(r#" xmlns:a#="u""#, 65)),
            "too many namespace",
        ),
        (
            "xmp",
            r#"<a xmlns:xml="u"/>"#.into(),
            "invalid namespace declaration",
        ),
        (
            "xmp",
            r#"<a xmlns:b="http://www.w3.org/XML/1998/namespace"/>"#.into(),
            "invalid namespace declaration",
        ),
        (
            "xmp",
            r#"<a xmlns:xmlns="u"/>"#.into(),
            "invalid namespace declaration",
        ),
        (
            "xmp",
            r#"<a xmlns:b=""/>"#.into(),
            "invalid namespace declaration",
        ),
        (
            "xmp",
            format!(r#"<a xmlns:b="{}"/>"#, "u".repeat(257)),
            "namespace is too long",
        ),
        ("xmp", "<a>]]></a>".into(), "illegal ]]>"),
        ("xmp", " ".repeat((16 << 20) + 1), "too large"),
        ("np3", String::new(), "too small"),
        ("np3", "x".repeat(300), "not an NP3 file"),
        (
            "np3",
            format!("NCP{}", "\0".repeat(400)),
            "no tagged records",
        ),
        ("np3", np3(&"\x7f".repeat(400)), "truncated record"),
        (
            "np3",
            np3(&"\0\0\x09\0\0\0\0\0".repeat(4096)),
            "too many records",
        ),
        ("np3", "x".repeat((1 << 20) + 1), "too large"),
    ] {
        let got = inspect(data.as_bytes(), format).unwrap_err();
        assert!(got.contains(want), "{got} does not mention {want}");
    }
    assert!(inspect(b"\xff\xfe", "xmp").unwrap_err().contains("UTF-8"));
}

// Unusual, but well-formed.
#[test]
fn accepts_valid_xml() {
    for attrs in [
        r#"xmlns:xml="http://www.w3.org/XML/1998/namespace""#.into(),
        r#"xmlns="""#.into(),
        format!(r#"xmlns:b="{}""#, "u".repeat(256)),
    ] {
        let data = format!(
            r#"<r:RDF xmlns:r="http://www.w3.org/1999/02/22-rdf-syntax-ns#" {attrs}>]]&gt; ]] ><![CDATA[]]]]></r:RDF>"#
        );
        inspect(data.as_bytes(), "xmp").unwrap();
    }
}
