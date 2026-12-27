use super::{Model, Rgb, features::Features, model::Decoder};
use sha2::{Digest, Sha256};
use std::{env, fs};

// Same synthetic model as crates/parity/reverse-v5.mjs.
fn synthetic() -> Vec<u8> {
    let mut data = b"RCPV5\0\0\x01".to_vec();
    for n in [12u32, 1, 18, 15, 8, 360] {
        data.extend(n.to_le_bytes())
    }
    let mut state = 12345u32;
    let mut random = || {
        state = 1664525u32.wrapping_mul(state).wrapping_add(1013904223);
        state as f64 / 4294967296.
    };
    for _ in 0..82182 {
        data.extend((((random() - 0.5) * 0.4) as f32).to_le_bytes())
    }
    let colors: [f64; 36] = std::array::from_fn(|_| random() * 0.85 + 0.05);
    for c in colors {
        data.extend(c.to_le_bytes())
    }
    for i in 0..12 {
        for j in 0..22 {
            let v = match j {
                0..=2 => colors[3 * i + j],
                9 => random(),
                _ => 0.2 * (random() - 0.5),
            };
            data.extend((v as f32).to_le_bytes())
        }
    }
    for step in -20..=20 {
        for v in colors {
            data.extend((step as f64 * (v - 0.5) * 0.003).to_le_bytes())
        }
    }
    for _ in 0..12 * 45 {
        data.extend(((random() - 0.5) * 0.08).to_le_bytes())
    }
    data.extend(Sha256::digest(&data));
    data
}

#[test]
fn v5_synthetic() {
    let mut data = synthetic();
    let model = Model::load(&data).unwrap();
    assert_eq!(model.engine(), "v5");
    let e = model.emulator.as_ref().unwrap();
    let root = "../../internal/reverse/testdata";
    let targets: [[Rgb; 12]; 3] =
        serde_json::from_slice(&fs::read(format!("{root}/v5-targets.json")).unwrap()).unwrap();
    for (i, want) in targets.iter().enumerate() {
        let src = fs::read(format!("{root}/v5-{i}.xmp")).unwrap();
        let f = Features::parse(&src).unwrap();
        let step = (20. + (f.input.clarity as f64 / 5.).round()) as usize;
        // The reference charts have the color sliders where a black-and-white
        // preset now puts its mix.
        let mut a = f.emulator_input().unwrap();
        for (a, c) in a[50..58].iter_mut().zip(f.input.colors()) {
            *a = (c.luminance as f64 / 100.) as f32 as f64;
        }
        let y = e.targets(&a, step, &model.clarity).unwrap();
        let err = y
            .iter()
            .flatten()
            .zip(want.iter().flatten())
            .map(|(a, b)| (a - b).abs())
            .fold(0., f64::max);
        assert!(err <= 2e-6, "sample {i} max component error {err}");
    }
    for (at, v) in [
        (8, 0u32),
        (12, 3),
        (16, 15),
        (32, 0x7f800000),
        (32 + 82182 * 4 + 36 * 8, 0x40000000),
    ] {
        let mut bad = data.clone();
        bad[at..at + 4].copy_from_slice(&v.to_le_bytes());
        bad.truncate(bad.len() - 32);
        bad.extend(Sha256::digest(&bad));
        assert!(Model::load(&bad).is_err(), "accepted corruption at {at}");
    }
    data[32] ^= 1;
    assert!(Model::load(&data).is_err());
}

// Numeric-only private verification of the target charts.
#[test]
fn v5_private() {
    let Some(path) = env::var_os("RECIPE_V5_CHECK") else {
        return;
    };
    let blob = fs::read(env::var_os("RECIPE_V5_MODEL").expect("missing RECIPE_V5_MODEL")).unwrap();
    let data = fs::read(path).unwrap();
    const N: usize = 3600;
    assert_eq!(data.len(), 64 + 20 * 8 * (1102 + 41 + 1 + 3 * N + 50));
    let (payload, hash) = data.split_at(data.len() - 32);
    assert!(
        Sha256::digest(payload)[..] == *hash && Sha256::digest(&blob)[..] == payload[..32],
        "invalid private bundle binding"
    );
    let m = Model::load(&blob).unwrap();
    let e = m.emulator.as_ref().unwrap();
    assert_eq!(e.x.len(), N);
    let mut d = Decoder {
        data: &payload[32..],
        compact: false,
    };
    for i in 0..20 {
        let a = d.row::<1102>(true).unwrap();
        // Skip the initial controls, and below the controls fitted from them.
        d.row::<41>(true).unwrap();
        let step = d.row::<1>(true).unwrap()[0];
        assert!(step.fract() == 0. && step.abs() <= 20.);
        let target = e.targets(&a, (20. + step) as usize, &m.clarity).unwrap();
        let reference = d.rows::<3>(N).unwrap();
        d.row::<50>(true).unwrap();
        let err = target
            .iter()
            .flatten()
            .zip(reference.iter().flatten())
            .map(|(a, b)| (a - b).abs())
            .fold(0., f64::max);
        assert!(err <= 5e-5, "row {i} target error {err}");
        println!("row {i} emulator max {err:.7}");
    }
    assert!(d.data.is_empty());
}
