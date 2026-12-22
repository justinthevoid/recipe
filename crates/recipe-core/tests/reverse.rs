//! Shared Go-generated NP3 bytes (via SHA-256) and camera settings.
//! Only synthetic inputs from the reverse test corpus are used.
use recipe_core::reverse::Model;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

fn run(file: &str, expected: &str, all: bool) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../internal/reverse/testdata");
    let model = Model::load(&fs::read(dir.join(file)).unwrap()).unwrap();
    let rows: Vec<Value> = serde_json::from_slice(&fs::read(dir.join(expected)).unwrap()).unwrap();
    assert_eq!(rows.len(), 30);
    let next = AtomicUsize::new(0);
    let mismatches = Mutex::new(Vec::new());
    let check = || {
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(r) = rows.get(i) else { break };
            if !all && i != 3 {
                continue;
            }
            let path = format!("sample-{i:02}.xmp");
            assert_eq!(r["path"], path);
            let data = fs::read(dir.join(&path)).unwrap();
            let (bytes, card) = model.convert(&data).unwrap();
            if json!(card) != r["card"] || format!("{:x}", Sha256::digest(&bytes)) != r["sha256"] {
                eprintln!("Mismatch {path}");
                mismatches.lock().unwrap().push(path)
            }
        }
    };
    // The solver leaves cores idle between its own batches, so check files side by side.
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(1, usize::from) {
            scope.spawn(check);
        }
    });
    let mismatches = mismatches.into_inner().unwrap();
    assert!(mismatches.is_empty(), "{mismatches:?}");
}
#[test]
fn synthetic() {
    run("mini.bin", "mini.json", !cfg!(debug_assertions))
}
#[test]
#[ignore = "full 3600-patch solver, run with --release --ignored"]
fn compact() {
    run("../../../models/reverse-v3.bin", "exported.json", true)
}
#[test]
fn malformed() {
    let data = include_bytes!("../../../internal/reverse/testdata/mini.bin");
    for b in [&data[..5], &data[..data.len() - 1]] {
        assert!(Model::load(b).is_err())
    }
    for start in [8, 12, 16, 20, 24, 24 + 241 * 24, 24 + 241 * 24 + 8] {
        let mut bad = data.to_vec();
        bad[start..start + 8].fill(255);
        let (payload, sum) = bad.split_at_mut(data.len() - 32);
        sum.copy_from_slice(&Sha256::digest(payload));
        assert!(Model::load(&bad).is_err());
    }
}
