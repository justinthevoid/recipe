use super::{PI, Rgb};
use crate::lut::power::{ROOT, SRGB};
use std::sync::LazyLock;
pub(super) fn sq(x: f64) -> f64 {
    x * x
}
pub(super) fn dot(a: Rgb, b: Rgb) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(super) fn norm(a: Rgb) -> f64 {
    dot(a, a)
}
pub(super) fn lab(x: Rgb) -> Rgb {
    let [r, g, b] = x.map(|v| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            SRGB.at((v + 0.055) / 1.055)
        }
    });
    let f = |v: f64| {
        if v > 216. / 24389. {
            ROOT.at(v)
        } else {
            (24389. / 27. * v + 16.) / 116.
        }
    };
    let x = f((0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047);
    let y = f(0.2126729 * r + 0.7151522 * g + 0.072175 * b);
    let z = f((0.0193339 * r + 0.119192 * g + 0.9503041 * b) / 1.08883);
    [116. * y - 16., 500. * (x - y), 200. * (y - z)]
}

// Unit-factor CIEDE2000 residual, rotated back into Cartesian axes.
pub(super) fn residual(a: Rgb, b: Rgb) -> Rgb {
    let ratio = |c: f64| {
        let c2 = c * c;
        let p = c2 * c2 * c2 * c;
        (p / (p + 6103515625.)).sqrt()
    };
    let length = |x: f64, y: f64| (x * x + y * y).sqrt();
    let g = 1.5 - 0.5 * ratio((length(a[1], a[2]) + length(b[1], b[2])) / 2.);
    let polar = |c: Rgb| {
        let h = c[2].atan2(c[1] * g);
        (length(c[1] * g, c[2]), if h < 0. { h + 2. * PI } else { h })
    };
    let (c1, h1) = polar(a);
    let (c2, h2) = polar(b);
    let (mut dh, mut h) = (h2 - h1, (h1 + h2) / 2.);
    if c1 * c2 == 0. {
        dh = 0.;
        h = h1 + h2
    } else if dh.abs() > PI {
        dh -= (2. * PI).copysign(dh);
        h += if h < PI { PI } else { -PI }
    }
    let c = (c1 + c2) / 2.;
    let [t, rotation, s, k] = hue_terms(h);
    let cross = -ratio(c) * rotation;
    let l = sq((a[0] + b[0]) / 2. - 50.);
    let dl = (b[0] - a[0]) / (1. + 0.015 * l / (20. + l).sqrt());
    let dc = (c2 - c1) / (1. + 0.045 * c);
    let dt = 2. * (c1 * c2).sqrt() * (dh / 2.).sin() / (1. + 0.015 * c * t);
    let (dc, dt) = (dc + cross * dt, dt * (1. - cross * cross).sqrt());

    [dl, dc * k - dt * s, dc * s + dt * k]
}

// Shared hue-only factors of CIEDE2000. Interpolate six adjacent samples,
// extending the endpoints analytically because the rotation isn't periodic.
fn factors(h: f64) -> [f64; 4] {
    const DEG: f64 = PI / 180.;
    let t = 1. - 0.17 * (h - 30. * DEG).cos()
        + 0.24 * (2. * h).cos()
        + 0.32 * (3. * h + 6. * DEG).cos()
        - 0.2 * (4. * h - 63. * DEG).cos();
    let rotation = (60. * DEG * (-sq((h - 275. * DEG) / (25. * DEG))).exp()).sin();
    let (s, k) = h.sin_cos();
    [t, rotation, s, k]
}
fn hue_terms(h: f64) -> [f64; 4] {
    const STEP: f64 = 2. * PI / 2048.;
    static TABLE: LazyLock<Vec<[f64; 4]>> =
        LazyLock::new(|| (-2..=2051).map(|i| factors(i as f64 * STEP)).collect());
    let z = h / STEP;
    if !(0.0..=2048.).contains(&z) {
        return factors(h);
    }
    let i = z as usize;
    let t = z - i as f64;
    let [a, b, c, d, e, f] = [t + 2., t + 1., t, t - 1., t - 2., t - 3.];
    let w = [
        -b * c * d * e * f / 120.,
        a * c * d * e * f / 24.,
        -a * b * d * e * f / 12.,
        a * b * c * e * f / 12.,
        -a * b * c * d * f / 24.,
        a * b * c * d * e / 120.,
    ];
    let row = &TABLE[i..i + 6];
    std::array::from_fn(|k| (0..6).map(|j| row[j][k] * w[j]).sum())
}

#[cfg(test)]
#[test]
fn interpolated_hue_terms() {
    for i in 0..=65536 {
        let h = i as f64 * (2. * PI / 65536.);
        for (a, b) in factors(h).into_iter().zip(hue_terms(h)) {
            assert!((a - b).abs() < 2.5e-13, "angle {h}, error {}", a - b);
        }
    }
}

#[cfg(test)]
#[test]
fn published_color_differences() {
    // Pairs from Sharma, Wu and Dalal's CIEDE2000 test data.
    for (a, b, want) in [
        ([50., 2.6772, -79.7751], [50., 0., -82.7485], 2.0425),
        ([50., 0., 0.], [50., -1., 2.], 2.3669),
        ([50., 2.49, -0.001], [50., -2.49, 0.0009], 7.1792),
    ] {
        let got = norm(residual(a, b)).sqrt();
        assert!((got - want).abs() < 5e-5, "{got} {want}");
    }
}
