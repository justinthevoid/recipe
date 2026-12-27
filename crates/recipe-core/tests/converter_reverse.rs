//! Reverse cards: worker batches, damaged models and stored values.
//! Ported from internal/reverse/model_test.go, with the browser poll loop.
#![forbid(unsafe_code)]
use recipe_core::{
    np3,
    reverse::{Card, Conversion, MAX_BYTES, Model, evaluate},
};
use sha2::{Digest, Sha256};

const MINI: &[u8] = include_bytes!("../../../internal/reverse/testdata/mini.bin");
const SAMPLE: &[u8] = include_bytes!("../../../internal/reverse/testdata/sample-03.xmp");

fn model(name: &str) -> Vec<u8> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models");
    std::fs::read(dir.join(name)).unwrap()
}
/// Split each batch the way recipe.mjs does.
fn drive(bytes: &[u8], width: usize) -> (Vec<u8>, Card) {
    let mut fit = Conversion::new(Model::load(bytes).unwrap(), SAMPLE.to_vec(), width);
    let mut reply = Vec::new();
    loop {
        if let Some(result) = fit.advance(reply).unwrap() {
            assert_eq!(
                fit.advance(Vec::new()).unwrap_err(),
                "conversion already complete"
            );
            return result;
        }
        let job = fit.take_request();
        assert!(!job.is_empty());
        reply = (0..width)
            .flat_map(|id| evaluate(&job, id, width).unwrap())
            .collect();
    }
}

#[test]
#[ignore = "full 3600-patch solver, run with --release --ignored"]
fn full_charts_do_not_depend_on_the_worker_count() {
    let bytes = model("reverse-v3.bin");
    let want = Model::load(&bytes).unwrap().convert(SAMPLE).unwrap();
    for width in 1..=8 {
        assert!(drive(&bytes, width) == want, "{width} workers");
    }
}

#[test]
fn malformed_batches_are_errors() {
    let model = model("reverse-v3.bin");
    let mut fit = Conversion::new(Model::load(&model).unwrap(), SAMPLE.to_vec(), 2);
    assert!(fit.advance(Vec::new()).unwrap().is_none());
    let job = fit.take_request();
    evaluate(&job, 0, 2).unwrap();
    for (id, width) in [(0, 0), (1, 1), (8, 8), (0, 9), (0, usize::MAX)] {
        assert!(evaluate(&job, id, width).is_err(), "{id} of {width}");
    }
    assert!(evaluate(&[], 0, 2).is_err());
    assert!(evaluate(&job[..job.len() - 1], 0, 2).is_err());
    for (at, value) in [(3, 0.), (3, 1e300), (3, f64::NAN), (60, f64::INFINITY)] {
        let mut bad = job.clone();
        bad[at] = value;
        assert!(evaluate(&bad, 0, 2).is_err(), "{value} at {at}");
    }
    for reply in [vec![0.], vec![f64::NAN; 3], vec![0.; 100_000]] {
        let mut fit = Conversion::new(Model::load(&model).unwrap(), SAMPLE.to_vec(), 2);
        assert!(fit.advance(Vec::new()).unwrap().is_none());
        assert!(fit.advance(reply).is_err());
    }
}

fn rehash(mut data: Vec<u8>) -> Vec<u8> {
    let sum = Sha256::digest(&data);
    data.extend(sum);
    data
}

#[test]
fn damaged_models_are_refused() {
    let start = 24 + 241 * 24;
    let body = &MINI[..MINI.len() - 32];
    Model::load(&rehash(body.to_vec())).unwrap();
    for bad in [
        vec![],
        MINI[..8].to_vec(),
        MINI[..MINI.len() - 1].to_vec(),
        [MINI, &[0]].concat(),
        rehash(body[..body.len() - 1].to_vec()),
        rehash([body, &[0]].concat()),
        rehash(body[..start + 3].to_vec()),
        rehash(vec![]),
        vec![0; MAX_BYTES + 1],
    ] {
        assert!(Model::load(&bad).is_err(), "{} bytes", bad.len());
    }
    let edit = |at: usize, bytes: &[u8]| {
        let mut data = body.to_vec();
        data[at..][..bytes.len()].copy_from_slice(bytes);
        Model::load(&rehash(data))
    };
    for at in [8, 12, 16, 20, start, start + 4, start + 8, start + 12] {
        // Counts this large must be refused before anything is allocated.
        for count in [u32::MAX, i32::MAX as u32, 0x1000_0000] {
            assert!(edit(at, &count.to_le_bytes()).is_err(), "{count} at {at}");
        }
    }
    assert!(edit(24, &f64::NAN.to_le_bytes()).is_err());
    assert!(edit(start + 8, &[0]).is_err());
    assert!(edit(8, &[0]).is_err());
}

#[test]
fn damaged_v5_models_are_refused() {
    let bytes = model("reverse-v5.bin");
    let body = &bytes[..bytes.len() - 32];
    assert_eq!(Model::load(&bytes).unwrap().engine(), "v5");
    for len in [9, 40, 100, body.len() / 2, body.len() - 1] {
        assert!(Model::load(&rehash(body[..len].to_vec())).is_err());
    }
    for at in [8, 12, 16, 20, 24, 28] {
        let mut bad = body.to_vec();
        bad[at..at + 4].fill(255);
        assert!(Model::load(&rehash(bad)).is_err(), "{at}");
    }
}

#[test]
fn cards_match_the_stored_preset() {
    let (bytes, card) = Model::load(MINI).unwrap().convert(SAMPLE).unwrap();
    let r = np3::parse(&bytes).unwrap();
    assert_eq!(r.name, card.name);
    assert!(r.name.len() <= 19);
    assert_eq!(card.kelvin.is_some(), card.white_balance != "As shot");
    let json = serde_json::to_string(&card).unwrap();
    // The fitted tint is provisional.
    assert!(
        !json.contains("tint") && !json.contains("fine_tune"),
        "{json}"
    );
    // Quick Sharp is stored as neutral.
    assert_eq!(bytes[214..218], [0, 0, 0x14, 0]);
    assert_eq!(bytes[222], 0x80);
    let e = Model::load(MINI)
        .unwrap()
        .convert(b"not a preset")
        .unwrap_err();
    assert!(!e.is_empty());
}
