//! Forward Flexible Color point model. Keep the arithmetic order aligned with
//! internal/lut/v5, including the two historical interpolation weights.
mod controls;
mod curve;
pub(crate) use curve::endpoint;
mod point;

pub(crate) struct Tone(Curve, Curve, Curve);
pub(crate) struct Reference {
    model: Model,
    settings: Settings,
}
impl Reference {
    pub(crate) fn new(
        r: &UniversalRecipe,
        points: Option<&[(usize, usize)]>,
        bank: Option<&[u16; 257]>,
    ) -> Result<Self, String> {
        let mut settings = Settings::prepare(r, bank)?;
        if let Some(p) = points {
            settings.authored(p)
        }
        Ok(Self {
            model: Model::new(&REFERENCE),
            settings,
        })
    }
    pub(crate) fn tone(&self) -> Box<Tone> {
        Box::new(Tone(
            self.settings.natural,
            self.settings.alt,
            self.settings.bend,
        ))
    }
    pub(crate) fn set_tone(&mut self, t: &Tone) {
        self.settings.natural = t.0;
        self.settings.alt = t.1;
        self.settings.bend = t.2;
    }
    pub(crate) fn point(&self, x: Rgb) -> Rgb {
        self.model.point(x, &self.settings)
    }
}

use crate::UniversalRecipe;
use controls::{Controls, Settings};
use std::{array::from_fn, sync::LazyLock};

type Rgb = [f64; 3];
type Matrix = [Rgb; 3];
const N: usize = 1024;
type Curve = [f64; N + 1];

struct Fit {
    sector: [f64; 32],
    softness: [f64; 2],
    response: [Rgb; 32],
    relief: [Rgb; 32],
    grade: [f64; 10],
    sat: [f64; 8],
    coupling: [Rgb; 16],
    interaction: [f64; 8],
    ordinate: [Rgb; 9],
    push: [Rgb; 9],
    cross: Matrix,
    density: [f64; 8],
    transfer: [[f64; 2]; 9],
    knee: [f64; 6],
    blur: [f64; 5],
    spread: [[f64; 2]; 32],
    extra: [f64; 14],
    shoulder: [f64; 10],
    tone: [f64; 8],
    local: Option<&'static Local>,
}

// Only the current fit has local interactions and a residual network.
struct Local {
    grade_mix: [Matrix; 9],
    grade_level: [Rgb; 9],
    profile_gain: [[f64; 6]; 9],
    local_axes: [[f64; 6]; 16],
    shade: [Rgb; 16],
    roll: [f64; 10],
    boundary: [[f64; 2]; 9],
    net0: [[f64; 48]; 40],
    net1: [[f64; 48]; 48],
    net2: [Rgb; 48],
    bias0: [f64; 48],
    bias1: [f64; 48],
}

include!(concat!(env!("OUT_DIR"), "/v5.rs"));

fn clip(x: f64) -> f64 {
    x.clamp(0., 1.)
}
fn sq(x: f64) -> f64 {
    x * x
}
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
fn mix<const L: usize>(a: [f64; L], b: [f64; L], t: f64) -> [f64; L] {
    from_fn(|i| lerp(a[i], b[i], t))
}
fn dot(a: Rgb, b: Rgb) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn luma(x: Rgb) -> f64 {
    dot(x, [0.299, 0.587, 0.114])
}
fn inverse([x, y, z]: Matrix) -> Matrix {
    let cross = |a: Rgb, b: Rgb| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let adj = [cross(y, z), cross(z, x), cross(x, y)];
    let det = dot(x, adj[0]);
    from_fn(|i| from_fn(|j| adj[j][i] / det))
}
fn at(curve: &Curve, z: f64) -> f64 {
    let f = clip(z) * N as f64;
    let i = (f as usize).min(N - 1);
    lerp(curve[i], curve[i + 1], f - i as f64)
}

struct Model {
    fit: &'static Fit,
    primaries: Matrix,
    inverse: Matrix,
}
impl Model {
    fn new(fit: &'static Fit) -> Self {
        let a = fit.grade;
        let primaries = [
            [1. - a[0] - a[1], a[0], a[1]],
            [a[2], 1. - a[2] - a[3], a[3]],
            [a[4], a[5], 1. - a[4] - a[5]],
        ];
        Self {
            fit,
            primaries,
            inverse: inverse(primaries),
        }
    }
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
    static BASE: LazyLock<Vec<Rgb>> = LazyLock::new(|| (0..32 * 32 * 32).map(resample).collect());
    let s = Settings::prepare(recipe, samples)?;
    let current = Model::new(&CURRENT);
    let reference = Model::new(&REFERENCE);
    let mut out = Vec::with_capacity(BASE.len());
    for (i, &x) in BASE.iter().enumerate() {
        let y = if s.active {
            let a = current.point(x, &s);
            let b = reference.point(x, &s);
            from_fn(|k| 0.75 * a[k] + 0.25 * b[k])
        } else {
            x
        };
        if !y.iter().all(|v| (0.0..=1.0).contains(v)) {
            return Err(format!("v5 node {i} outside SDR range"));
        }
        // Round the product to binary32 before adding half a code in binary64.
        out.push(y.map(|v| (f64::from(v as f32 * 65535.) + 0.5) as u16));
    }
    Ok(out)
}
