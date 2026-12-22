use super::{CONTROLS, Curve, N, Rgb, clip, from_fn, lerp};
use crate::models::{ColorAdjustment, ColorGrading, UniversalRecipe};
use std::{f64::consts::PI, sync::LazyLock};

pub(super) struct Controls {
    pub blender: [[[i32; 4]; 32]; 16],
    pub projection: [[f64; 2]; 32],
    pub coupling: [[f64; 2]; 32],
    pub grade_steps: [[i32; 360]; 3],
    pub taper: [f64; 65],
    pub tone: [[[i32; 2]; 2]; 257],
    pub contrast: [f64; 257],
}

pub(super) struct Settings {
    pub active: bool,
    pub bank: [Rgb; 32],
    pub blur: [Rgb; 32],
    pub blur2: [Rgb; 32],
    pub grade: [Rgb; 65],
    pub gradient: [Rgb; 65],
    pub master: Curve,
    pub natural: Curve,
    pub alt: Curve,
    pub bend: Curve,
    pub slope: Curve,
    pub contrast_shape: &'static Curve,
    pub contrast: f64,
    pub sat: f64,
}

// Fixed-point control responses round ties outwards. Other signed divisions
// truncate towards zero, including the dark end of the master curve.
fn rounded(n: i32, d: i32) -> i32 {
    (n + n.signum() * (d / 2)) / d
}
fn sign(n: i32) -> usize {
    usize::from(n >= 0)
}
fn interpolate(row: &[f64; 257], i: usize) -> f64 {
    let j = (i / 4).min(255);
    lerp(row[j], row[j + 1], (i - 4 * j) as f64 / 4.)
}

impl Settings {
    pub fn prepare(r: &UniversalRecipe, samples: Option<&[u16; 257]>) -> Result<Self, String> {
        static CONTRAST: LazyLock<Curve> = LazyLock::new(|| {
            from_fn(|i| {
                let x = i as f64 / N as f64;
                clip(x + interpolate(&CONTROLS.contrast, i)) - x
            })
        });
        let sat = if r.saturation > 0 {
            f64::from(rounded(1536 * r.saturation, 100)) * 0.46 / 614.
        } else {
            f64::from(rounded(1024 * r.saturation, 100)) * 0.384 / 410.
        };
        let mut s = Self {
            active: sat != 0.,
            contrast: 0.,
            sat,
            contrast_shape: &CONTRAST,
            bank: [[0.; 3]; 32],
            blur: [[0.; 3]; 32],
            blur2: [[0.; 3]; 32],
            grade: [[0.; 3]; 65],
            gradient: [[0.; 3]; 65],
            master: [0.; N + 1],
            natural: [0.; N + 1],
            alt: [0.; N + 1],
            bend: [0.; N + 1],
            slope: [0.; N + 1],
        };
        if let Some(samples) = samples {
            s.stored_curve(samples)?;
        } else {
            s.contrast = f64::from(r.contrast) / 100.;
            s.active |= s.contrast != 0.;
            if [r.highlights, r.shadows, r.whites, r.blacks] != [0; 4] {
                s.master_curve(r);
                s.active = true;
            }
        }
        s.blender(r.colors());
        if let Some(g) = r.color_grading {
            s.grading(g)?;
        }
        Ok(s)
    }

    fn blender(&mut self, colors: [ColorAdjustment; 8]) {
        for (i, band) in self.bank.iter_mut().enumerate() {
            let (mut h, mut sat, mut lum) = (0, 0, [0; 2]);
            for (j, c) in colors.iter().enumerate() {
                let row = |v: i32, k: usize| {
                    rounded(v.abs() * CONTROLS.blender[2 * j + sign(v)][i][k], 100)
                };
                h += row(c.hue, 0);
                let ds = row(c.saturation, 1);
                sat += ds;
                for (k, l) in lum.iter_mut().enumerate() {
                    *l += row(c.luminance, k + 2);
                    if c.saturation > 0 {
                        *l += (f64::from(ds) * CONTROLS.coupling[i][k]).round() as i32;
                    }
                }
            }
            let p = CONTROLS.projection[i];
            *band = [
                f64::from(h) * (PI / 4096.),
                f64::from(sat) / 1024.,
                p[0] * f64::from(lum[0]) + p[1] * f64::from(lum[1]),
            ];
            self.active |= *band != [0.; 3];
        }
        for (i, b) in self.bank.iter().enumerate() {
            let blur = |n: usize| {
                from_fn(|k| {
                    0.5 * (self.bank[(i + 32 - n) % 32][k] + self.bank[(i + n) % 32][k]) - b[k]
                })
            };
            self.blur[i] = blur(1);
            self.blur2[i] = blur(2);
        }
    }

    fn grading(&mut self, g: ColorGrading) -> Result<(), String> {
        let mut seed = [[0; 4]; 3];
        for (row, z) in seed.iter_mut().zip([g.shadows, g.midtone, g.highlights]) {
            if !(0..=360).contains(&z.hue) || !(0..=100).contains(&z.chroma) {
                return Err("v5 requires grading hue 0..360 and saturation 0..100".into());
            }
            row[0] = rounded(z.brightness * 4160, 100);
            for (v, steps) in row[1..].iter_mut().zip(&CONTROLS.grade_steps) {
                let response: i32 = steps[..=z.hue.min(359) as usize].iter().sum();
                *v = rounded(response * z.chroma, 100);
            }
        }
        let width = 168 + rounded(288 * g.blending, 100);
        let ramp = |v: i32| (512 * v.clamp(0, width) / width + 1) / 2;
        let mut neutral = true;
        for (index, grade) in self.grade.iter_mut().enumerate() {
            let i = index as i32;
            let t = 16 * i - rounded(-384 * g.balance, 100);
            let weights = [
                256 - ramp(t - 220),
                ramp(t - 352 + width).min(256 - ramp(t - 528)),
                ramp(t - 672 + width),
            ];
            let mut acc = [0; 4];
            for (row, w) in seed.iter().zip(weights) {
                for (v, a) in acc.iter_mut().zip(row) {
                    *v += rounded(a * w, 256);
                }
            }
            for (k, v) in grade.iter_mut().enumerate() {
                let y = (64 * i
                    + rounded(i32::from(acc[0] as i16), 16)
                    + (CONTROLS.taper[index] * f64::from(acc[k + 1] as i16)).round() as i32)
                    .clamp(0, 4095);
                neutral &= y == (i * 64).min(4095);
                *v = f64::from(y - i * 64) / 4096.;
            }
        }
        // Only a neutral bank has an exact white endpoint.
        if neutral {
            self.grade = [[0.; 3]; 65];
            return Ok(());
        }
        self.active = true;
        for (i, row) in self.gradient.iter_mut().enumerate() {
            let (lo, hi) = (i.saturating_sub(1), (i + 1).min(64));
            *row = from_fn(|k| (self.grade[hi][k] - self.grade[lo][k]) * 64. / (hi - lo) as f64);
        }
        Ok(())
    }

    fn master_curve(&mut self, r: &UniversalRecipe) {
        let h = rounded(r.highlights * 120, 100);
        let sh = rounded(r.shadows * 120, 100);
        let white = rounded(r.whites * [640, 1536][sign(r.whites)], 100);
        let black = rounded(r.blacks * [1536, 512][sign(r.blacks)], 100);
        let k = rounded(4096 + white - black, 4);
        let t = 64 * black;
        let q = rounded(k, 32) - rounded(t + 32 * k, 1024);
        let v = k - 64 * q;
        let l = rounded(262144 - t - 216 * k, 1600) - rounded(k, 40);
        let m = k - 432 * l;
        let n = 262144 - 65536 * l - 256 * m;
        let row = from_fn(|index| {
            let i = index as i32;
            let p = CONTROLS.tone[index];
            let delta = rounded(h.abs() * p[0][sign(h)] + sh.abs() * p[1][sign(sh)], 120);
            let value = if black > 0 && i <= 31 {
                (q * i + v) * i / 64
            } else if white < 0 && i >= 217 {
                ((l * i + m) * i + n) / 64
            } else {
                (t + k * i) / 64
            };
            f64::from((value + delta).clamp(0, 4095)) / 4096.
        });
        self.master = from_fn(|i| interpolate(&row, i) - i as f64 / N as f64);
    }
}
