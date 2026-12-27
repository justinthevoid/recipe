//! Public LUT functions. Ported from internal/lut/generator_test.go. The exact
//! samples are compared with Go in golden.rs.
#![forbid(unsafe_code)]
#[path = "support/native.rs"]
mod native;

use native::{hsl, zone};
use recipe_core::{UniversalRecipe, lut, models::ColorGrading};

fn floats(bytes: &[u8]) -> Vec<f32> {
    let words = bytes.as_chunks::<4>().0;
    words.iter().map(|b| f32::from_le_bytes(*b)).collect()
}
fn preview(r: &UniversalRecipe, size: usize) -> Vec<[f32; 4]> {
    let v = floats(&lut::preview(r, size).unwrap());
    assert_eq!(v.len(), size.pow(3) * 4);
    v.as_chunks::<4>().0.to_vec()
}
fn check_range(texels: &[[f32; 4]]) {
    for t in texels {
        assert!(t[..3].iter().all(|v| (0. ..=1.).contains(v)), "{t:?}");
        assert_eq!(t[3], 1.);
    }
}

#[test]
fn neutral_recipes_leave_colors_alone() {
    for size in [2, 9, 17, 33, 65] {
        let texels = preview(&UniversalRecipe::default(), size);
        for (i, t) in texels.iter().enumerate() {
            let at = [i % size, i / size % size, i / size / size];
            for (got, n) in t.iter().zip(at) {
                assert!((got - n as f32 / (size - 1) as f32).abs() < 1e-6);
            }
        }
    }
    for size in [0, 1, 66, 128, usize::MAX] {
        assert!(lut::preview(&UniversalRecipe::default(), size).is_err());
    }
}

#[test]
fn exposure_works_in_linear_light() {
    let gray = |exposure, saturation| {
        let r = UniversalRecipe {
            exposure,
            red: hsl(90, saturation, 0),
            ..Default::default()
        };
        // The middle of a 3 cubed table.
        preview(&r, 3)[13]
    };
    let want = (0.5f64.powf(2.2) * 2.).powf(1. / 2.2) as f32;
    assert!((gray(1., 0)[0] - want).abs() < 1e-6);
    assert!(gray(-1., 0)[0] < 0.5);
    // The color bands skip gray.
    assert_eq!(gray(0., 50), [0.5, 0.5, 0.5, 1.]);
}

#[test]
fn extreme_recipes_stay_in_range() {
    let sign = |s: i64| hsl(180 * s, 100 * s, 100 * s);
    for (exposure, s) in [(5., 1), (-5., -1), (1023., 1), (-1e300, 1)] {
        let r = UniversalRecipe {
            exposure,
            contrast: 100 * s,
            highlights: 100 * s,
            shadows: -100 * s,
            whites: 100 * s,
            blacks: -100 * s,
            saturation: 100 * s,
            red: sign(1),
            orange: sign(-1),
            yellow: sign(1),
            green: sign(-1),
            aqua: sign(1),
            blue: sign(-1),
            purple: sign(1),
            magenta: sign(-1),
            color_grading: Some(ColorGrading {
                highlights: zone(360, 100, 100),
                midtone: zone(180, -100, -100),
                shadows: zone(0, 100, 100),
                blending: 100,
                balance: 100 * s,
            }),
            ..Default::default()
        };
        check_range(&preview(&r, 9));
    }
}

#[test]
fn export_and_preview_tables_agree() {
    let r = UniversalRecipe {
        exposure: 0.5,
        contrast: 20,
        red: hsl(10, 0, 0),
        color_grading: Some(ColorGrading {
            shadows: zone(200, 30, 0),
            blending: 50,
            ..Default::default()
        }),
        ..Default::default()
    };
    let table = lut::generate_3d_lut(&r);
    assert_eq!(table.len(), 32 * 32 * 32 * 12);
    let texels = preview(&r, 32);
    check_range(&texels);
    for (a, b) in floats(&table).as_chunks::<3>().0.iter().zip(&texels) {
        assert_eq!(a[..], b[..3]);
    }
    let (id, text) = lut::compress_and_encode(&table).unwrap();
    assert_eq!(id.len(), 32);
    assert_eq!(text.len() % 5, 0);
}
