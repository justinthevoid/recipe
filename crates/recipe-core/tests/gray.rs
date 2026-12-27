//! Presets without color, against the bytes Go writes. The cases and their
//! explanation are in internal/converter/gray_test.go.
use recipe_core::{np3, reverse::Model, xmp};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

#[test]
fn black_and_white() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../internal");
    let read = |path: &str| fs::read(root.join(path)).unwrap();
    let cases: Vec<serde_json::Value> =
        serde_json::from_slice(&read("converter/testdata/gray.json")).unwrap();
    let mini = Model::load(&read("reverse/testdata/mini.bin")).unwrap();
    assert!(!cases.is_empty());
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let settings = case["settings"].as_str().unwrap();
        let preset = format!(
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:Name="Gray" crs:ProcessVersion="15.4" crs:Contrast2012="18" crs:HueAdjustmentBlue="-20" crs:LuminanceAdjustmentGreen="12" {settings}/></rdf:RDF></x:xmpmeta>"#
        );
        let classic = np3::generate(&xmp::parse(preset.as_bytes()).unwrap()).unwrap();
        let (matched, _) = mini.convert(preset.as_bytes()).unwrap();
        let gray = np3::parse(&matched).unwrap().saturation == -100;
        assert_eq!(case["gray"], gray, "{name}");
        for (engine, out) in [("classic", classic), ("matched", matched)] {
            let sum = format!("{:x}", Sha256::digest(&out));
            assert_eq!(case[engine], sum, "{name}: {engine}");
        }
    }
}
