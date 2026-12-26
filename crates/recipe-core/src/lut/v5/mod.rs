//! Forward Flexible Color point model. Keep the arithmetic order aligned with
//! internal/lut/v5, so that both write the same tables.
mod look;
mod patch;
mod steps;

pub(crate) use look::{Look, Tone};
pub(crate) use patch::Patch;

use crate::UniversalRecipe;
use std::{array::from_fn, sync::LazyLock};

type Rgb = [f64; 3];
const HUES: usize = 96; // knots of the slider curves
const TURNS: usize = 64; // knots of the neutral rendering

// Fitted to NX Studio's renders of a synthetic chart. The fields are
// described in internal/lut/v5/model.go.
struct FittedNumbers {
    inner: InnerNumbers,
    base: BaseNumbers,
    lean: [f64; 2],
    squares: [f64; 4],
    blender: [[[i16; HUES]; 3]; 48],
    grades: GradesNumbers,
    saturation: SaturationNumbers,
    contrast: ContrastNumbers,
    tone: ToneNumbers,
}
struct InnerNumbers {
    lightest: f64,
    light: [f64; 33],
    strongest: f64,
    strong: [f64; 25],
}
struct BaseNumbers {
    turn: [f64; TURNS],
    gain: [f64; TURNS],
    light: [f64; TURNS],
}
struct GradesNumbers {
    edges: [f64; 4],
    width: [f64; 2],
    balance: f64,
    light: [[f64; 17]; 2],
    strong: [f64; 17],
    hues: [[f64; 36]; 3],
}
struct SaturationNumbers {
    strongest: f64,
    strengths: [[f64; 17]; 11],
    light: [[f64; 2]; 2],
}
struct ContrastNumbers {
    shares: [f64; 4],
    adds: [f64; 33],
}
struct ToneNumbers {
    highlights: [[f64; 65]; 2],
    shadows: [[f64; 65]; 2],
    whites: [[f64; 65]; 2],
    blacks: [[f64; 65]; 2],
}

include!(concat!(env!("OUT_DIR"), "/v5.rs"));

// Zero is always positive here, as with Go's min and max.
fn clip(x: f64) -> f64 {
    if x > 0. { x.min(1.) } else { 0. }
}
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
fn luma(x: Rgb) -> f64 {
    x[0] * 0.299 + x[1] * 0.587 + x[2] * 0.114
}

/// The four knots of a periodic cubic B-spline around an angle.
fn spline(n: usize, angle: f64) -> (usize, [f64; 4]) {
    let mut at = angle / (2. * std::f64::consts::PI) * n as f64;
    if at < 0. {
        at += n as f64;
    }
    let i = at as usize;
    let f = at - i as f64;
    let e = 1. - f;
    (
        i % n,
        [
            e * e * e / 6.,
            (3. * f * f * f - 6. * f * f + 4.) / 6.,
            (3. * e * e * e - 6. * e * e + 4.) / 6.,
            f * f * f / 6.,
        ],
    )
}
fn mixed<const N: usize>(knots: &[f64; N], i: usize, w: &[f64; 4]) -> f64 {
    let k = if i > 0 && i + 2 < N {
        [knots[i - 1], knots[i], knots[i + 1], knots[i + 2]]
    } else {
        [N - 1, 0, 1, 2].map(|k| knots[(i + k) % N])
    };
    k[0] * w[0] + k[1] * w[1] + k[2] * w[2] + k[3] * w[3]
}
fn around<const N: usize>(knots: &[f64; N], angle: f64) -> f64 {
    let (i, w) = spline(N, angle);
    mixed(knots, i, &w)
}
/// Goes on straight past the ends of a table.
fn read<const N: usize>(table: &[f64; N], at: f64) -> f64 {
    let i = (at.floor() as isize).clamp(0, N as isize - 2) as usize;
    table[i] + (table[i + 1] - table[i]) * (at - i as f64)
}
/// The place in a rising table that has this value.
fn find(table: &[f64], value: f64) -> f64 {
    let (mut low, mut high) = (0, table.len() - 1);
    while high - low > 1 {
        let middle = (low + high) / 2;
        if table[middle] <= value {
            low = middle
        } else {
            high = middle
        }
    }
    low as f64 + (value - table[low]) / (table[high] - table[low])
}

// Both grids are blue-fastest. The base may extend outside SDR, so clip
// only after trilinear interpolation. Allocate the cube off the WASM stack.
fn resample(i: usize) -> Rgb {
    let grid: &[u8; 17 * 17 * 17 * 3 * 8] =
        include_bytes!("../../../../../internal/lut/v5/base.f64");
    let mut base = 0;
    let weights = [i / 1024, i / 32 % 32, i % 32].map(|x| {
        let pos = x as f64 / 31. * 16.;
        let j = (pos as usize).min(15);
        base = base * 17 + j;
        let f = pos - j as f64;
        [1. - f, f]
    });
    let mut sum = [0.; 3];
    for (dr, wr) in weights[0].into_iter().enumerate() {
        for (dg, wg) in weights[1].into_iter().enumerate() {
            for (db, wb) in weights[2].into_iter().enumerate() {
                let start = (base + dr * 289 + dg * 17 + db) * 24;
                for (k, s) in sum.iter_mut().enumerate() {
                    *s += f64::from_le_bytes(from_fn(|j| grid[start + k * 8 + j])) * (wr * wg * wb);
                }
            }
        }
    }
    sum.map(clip)
}

pub(crate) fn table(
    recipe: &UniversalRecipe,
    samples: Option<&[u16; 257]>,
) -> Result<Vec<[u16; 3]>, String> {
    static BASE: LazyLock<Vec<(Rgb, Patch)>> = LazyLock::new(|| {
        (0..32 * 32 * 32)
            .map(|i| {
                let x = resample(i);
                (x, Patch::new(x))
            })
            .collect()
    });
    let look = Look::new(recipe, samples)?;
    let node = |(x, patch): &(Rgb, Patch)| {
        let y = if look.active() { look.at(patch) } else { *x };
        // Round the product to binary32 before adding half a code in binary64.
        y.map(|v| (f64::from(v as f32 * 65535.) + 0.5) as u16)
    };
    Ok(BASE.iter().map(node).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ColorAdjustment, ColorGrading, ColorGradingZone};
    use serde_json::Value;

    fn recipe(s: &Value) -> UniversalRecipe {
        let get = |name: &str| s[name].as_i64().unwrap_or(0);
        let mut r = UniversalRecipe {
            contrast: get("contrast"),
            highlights: get("highlights"),
            shadows: get("shadows"),
            whites: get("whites"),
            blacks: get("blacks"),
            saturation: get("saturation"),
            ..Default::default()
        };
        let names = [
            "Red", "Orange", "Yellow", "Green", "Aqua", "Blue", "Purple", "Magenta",
        ];
        for (color, name) in r.colors_mut().into_iter().zip(names) {
            *color = ColorAdjustment {
                hue: get(&format!("{name}Hue")),
                saturation: get(&format!("{name}Sat")),
                luminance: get(&format!("{name}Lum")),
            }
        }
        let zone = |name: &str| ColorGradingZone {
            hue: get(&format!("{name}Hue")),
            chroma: get(&format!("{name}Sat")),
            brightness: get(&format!("{name}Lum")),
        };
        r.color_grading = Some(ColorGrading {
            highlights: zone("Highlight"),
            midtone: zone("Midtone"),
            shadows: zone("Shadow"),
            blending: s["blending"].as_i64().unwrap_or(50),
            balance: get("balance"),
        });
        r
    }

    /// The same examples as the Go tests, and the search's shortcuts.
    #[test]
    fn examples() {
        let file = include_str!("../../../../../internal/lut/v5/testdata/looks.json");
        let all: Vec<Value> = serde_json::from_str(file).unwrap();
        assert_eq!(all.len(), 48);
        let near = |a: Rgb, b: Rgb| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-11);
        for (i, example) in all.iter().enumerate() {
            let mut r = recipe(&example["settings"]);
            let look = Look::new(&r, None).unwrap();
            let mut others = vec![];
            r.shadows += 5;
            others.push(Look::new(&r, None).unwrap());
            r.green.saturation += 5;
            others.push(Look::new(&r, None).unwrap());
            r.color_grading.as_mut().unwrap().midtone.brightness = 7;
            others.push(Look::new(&r, None).unwrap());
            for row in example["colors"].as_array().unwrap() {
                let c: [f64; 6] = from_fn(|k| row[k].as_f64().unwrap());
                let patch = Patch::new([c[0], c[1], c[2]]);
                let (step, y) = look.center(&patch);
                assert!(
                    near(y, [c[3], c[4], c[5]]),
                    "example {i}: {c:?} makes {y:?}"
                );
                assert_eq!(y, look.at(&patch));
                for other in &others {
                    let got = other.relative_to(&look).changed(&patch, &step);
                    assert!(near(got.unwrap_or(y), other.at(&patch)), "example {i}");
                }
            }
        }
    }

    #[test]
    fn stored_tone() {
        assert!(Look::stored_tone(&[0; 257]).is_err());
        let mut samples = from_fn(|i| i as u16 * 64);
        samples[256] = 32769;
        assert!(Look::stored_tone(&samples).is_err());
        samples[256] = 16384;
        // The stored curve replaces the tone sliders.
        let r = UniversalRecipe {
            contrast: 50,
            highlights: -77,
            whites: 20,
            ..Default::default()
        };
        let y = Look::new(&r, Some(&samples))
            .unwrap()
            .at(&Patch::new([0.5; 3]));
        assert!(y.iter().all(|v| (v - 8192. / 32767.).abs() < 1e-11));
    }
}
