//! SDR RGB cubes, matching internal/lut/generator.go.
pub(crate) mod go_math;
pub(crate) mod power;
pub(crate) mod v5;
use crate::UniversalRecipe;
use go_math::pow;
use std::f64::consts::PI;
type Triple = [f64; 3];

pub fn generate_3d_lut(r: &UniversalRecipe) -> Vec<u8> {
    cube(r, 32, false)
}
pub fn preview(r: &UniversalRecipe, size: usize) -> Result<Vec<u8>, String> {
    if !(2..=65).contains(&size) {
        return Err("preview cube outside 2..65".into());
    }
    Ok(cube(r, size, true))
}
fn cube(r: &UniversalRecipe, size: usize, alpha: bool) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(size.pow(3) * if alpha { 16 } else { 12 });
    let axis: Vec<_> = (0..size)
        .map(|i| {
            let x = i as f64 / (size - 1) as f64;
            if r.exposure == 0. {
                x
            } else {
                pow((pow(x, 2.2) * pow(2., r.exposure)).clamp(0., 1.), 1. / 2.2)
            }
        })
        .collect();
    for &b in &axis {
        for &g in &axis {
            for &red in &axis {
                let [h, s, l] = rgb_to_hsl([red, g, b]);
                let mut hsl = [h, s, tone_curve(r, l)];
                if s >= 0.02 {
                    hsl = color_blender(r, hsl)
                }
                hsl = grading(r, hsl);
                hsl[1] = (hsl[1] * (1. + r.saturation as f64 / 100.)).clamp(0., 1.);
                for channel in hsl_to_rgb(hsl) {
                    bytes.extend((channel as f32).to_le_bytes())
                }
                if alpha {
                    bytes.extend(1f32.to_le_bytes())
                }
            }
        }
    }
    bytes
}
fn tone_curve(r: &UniversalRecipe, mut l: f64) -> f64 {
    let c = r.contrast as f64 / 100.;
    if c > 0. {
        let raw = |x: f64| 1. / (1. + go_math::exp(-c * 5. * (x - 0.5)));
        l = (raw(l) - raw(0.)) / (raw(1.) - raw(0.))
    } else if c < 0. {
        l += (0.5 - l) * (-c)
    }
    if r.highlights != 0 && l > 0.5 {
        l = (l + r.highlights as f64 / 100. * ((l - 0.5) * 2.) * 0.5).clamp(0., 1.)
    }
    if r.shadows != 0 && l < 0.5 {
        l = (l + r.shadows as f64 / 100. * ((0.5 - l) * 2.) * 0.5).clamp(0., 1.)
    }
    if r.whites != 0 && l > 0.7 {
        l = (l + r.whites as f64 / 100. * ((l - 0.7) / 0.3) * 0.8).clamp(0., 1.)
    }
    if r.blacks != 0 && l < 0.3 {
        l = (l + r.blacks as f64 / 100. * ((0.3 - l) / 0.3) * 0.8).clamp(0., 1.)
    }
    l
}
fn color_blender(r: &UniversalRecipe, [h, s, l]: Triple) -> Triple {
    let mut totals = [0.; 3];
    let mut weights = [0f64; 3];
    for (center, c) in [0., 30., 60., 120., 180., 240., 270., 330.]
        .into_iter()
        .zip(r.colors())
    {
        let diff = (h - center).abs();
        let diff = diff.min(360. - diff);
        if diff > 45. {
            continue;
        }
        let w = (go_math::cos(diff * PI / 90.) + 1.) / 2.;
        for (i, n) in [c.hue as f64 * 0.3, c.saturation as f64, c.luminance as f64]
            .into_iter()
            .enumerate()
        {
            if n != 0. {
                weights[i] += w;
                totals[i] += n * w
            }
        }
    }
    for i in 0..3 {
        totals[i] /= weights[i].max(1.)
    }
    [
        (h + totals[0]).rem_euclid(360.),
        (s + totals[1] / 100.).clamp(0., 1.),
        (l + totals[2] / 100.).clamp(0., 1.),
    ]
}
fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn grading(r: &UniversalRecipe, mut hsl: Triple) -> Triple {
    let Some(cg) = r.color_grading else {
        return hsl;
    };
    let l = hsl[2];
    let blend = cg.blending as f64 / 100.;
    let bal = cg.balance as f64 / 200.;
    let end = 0.33 + bal + blend * 0.17;
    let start = 0.67 + bal - blend * 0.17;
    let sh = 1. - smoothstep(end - 0.15, end, l);
    let hi = smoothstep(start, start + 0.15, l);
    let mid = (1. - sh - hi).clamp(0., 1.);
    let total = sh + mid + hi;
    let mut x = 0.;
    let mut y = 0.;
    let mut sum = 0.;
    let mut brightness = 0.;
    let zones = [
        (cg.shadows, sh / total),
        (cg.midtone, mid / total),
        (cg.highlights, hi / total),
    ];
    for (z, w) in zones {
        if z.chroma == 0 || w <= 0. {
            continue;
        }
        let intensity = (z.chroma as f64).abs() / 100. * w;
        let rad = z.hue as f64 * PI / 180.;
        x += go_math::cos(rad) * intensity;
        y += go_math::sin(rad) * intensity;
        sum += intensity;
        brightness += z.brightness as f64 / 100. * w * 0.5;
    }
    if sum > 0. {
        let hue = (go_math::atan2(y, x) * 180. / PI).rem_euclid(360.);
        let k = sum.min(1.);
        let target = hsl_to_rgb([hue, 1., l]);
        let current = hsl_to_rgb(hsl);
        hsl = rgb_to_hsl(std::array::from_fn(|i| {
            current[i] * (1. - k) + target[i] * k
        }));
    }
    for (z, w) in zones {
        if z.chroma == 0 && w > 0. {
            brightness += z.brightness as f64 / 100. * w * 0.5
        }
    }
    hsl[2] = (hsl[2] + brightness).clamp(0., 1.);
    hsl
}
fn rgb_to_hsl([r, g, b]: Triple) -> Triple {
    let max = r.max(g.max(b));
    let min = r.min(g.min(b));
    let l = (max + min) / 2.;
    if max == min {
        return [0., 0., l];
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2. - max - min)
    } else {
        d / (max + min)
    };
    let h = if max == r {
        (g - b) / d + if g < b { 6. } else { 0. }
    } else if max == g {
        (b - r) / d + 2.
    } else {
        (r - g) / d + 4.
    };
    [h * 60., s, l]
}
fn hsl_to_rgb([h, s, l]: Triple) -> Triple {
    if s == 0. {
        return [l; 3];
    }
    let q = if l < 0.5 { l * (1. + s) } else { l + s - l * s };
    let p = 2. * l - q;
    let hue = h.rem_euclid(360.) / 360.;
    [hue + 1. / 3., hue, hue - 1. / 3.].map(|mut t| {
        if t < 0. {
            t += 1.
        }
        if t > 1. {
            t -= 1.
        }
        if t < 1. / 6. {
            p + (q - p) * 6. * t
        } else if t < 0.5 {
            q
        } else if t < 2. / 3. {
            p + (q - p) * (2. / 3. - t) * 6.
        } else {
            p
        }
    })
}
mod adobe_rgb_table;
mod deflate;
pub use adobe_rgb_table::compress_and_encode;
pub(crate) use adobe_rgb_table::fixed_look;
