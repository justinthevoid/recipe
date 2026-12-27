use super::UniversalRecipe;
use crate::models::ToneCurvePoint as Point;
pub(super) fn flatten(r: &mut UniversalRecipe) {
    let p = &mut r.point_curve;
    let [b, s, h, w, c] = if p.len() >= 2 {
        p.sort_by_key(|p| p.input);
        let dev = |x| {
            let i = p.partition_point(|a| a.input < x);
            let last = p[p.len() - 1];
            let y = if i == 0 {
                p[0].output
            } else if x >= last.input {
                last.output
            } else {
                let (a, b) = (p[i - 1], p[i]);
                a.output + (b.output - a.output) * (x - a.input) / (b.input - a.input)
            };
            y - x
        };
        [
            dev(10),
            dev(64),
            dev(192),
            dev(245),
            (dev(192) - dev(64)) / 2,
        ]
        .map(|d| (d * 100 / 128).clamp(-100, 100))
    } else {
        let [s, d, l, h] = r.parametric().map(|v| v.clamp(-(1 << 30), 1 << 30));
        if [s, d, l, h] == [0; 4] {
            return;
        }
        [s, (s + d) / 2, (l + h) / 2, h, (l + h - s - d) / 4]
    };
    for (n, d) in [
        (&mut r.blacks, b),
        (&mut r.shadows, s),
        (&mut r.highlights, h),
        (&mut r.whites, w),
        (&mut r.contrast, c),
    ] {
        *n = n.saturating_add(d).clamp(-100, 100)
    }
    r.point_curve.clear();
    r.point_curve_red.clear();
    r.point_curve_green.clear();
    r.point_curve_blue.clear();
    r.tone_curve_shadows = 0;
    r.tone_curve_darks = 0;
    r.tone_curve_lights = 0;
    r.tone_curve_highlights = 0;
    for (n, v) in [
        (&mut r.tone_curve_shadow_split, 25),
        (&mut r.tone_curve_midtone_split, 50),
        (&mut r.tone_curve_highlight_split, 75),
    ] {
        if *n == 0 {
            *n = v
        }
    }
}

// Slope-limited cubic Hermite interpolation at 16 evenly spaced inputs.
pub(super) fn densify(r: &mut UniversalRecipe) {
    let p = &mut r.point_curve;
    p.sort_by_key(|a| a.input);
    p.dedup_by(|a, b| {
        if a.input == b.input {
            *b = *a;
            true
        } else {
            false
        }
    });
    if p[0].input > 0 {
        p.insert(0, Point::default())
    }
    if p[p.len() - 1].input < 255 {
        p.push(Point {
            input: 255,
            output: 255,
        })
    }
    let d: Vec<_> = p
        .windows(2)
        .map(|w| ((w[1].output - w[0].output) as f64) / ((w[1].input - w[0].input) as f64))
        .collect();
    let mut m = vec![0.; p.len()];
    for i in 1..d.len() {
        m[i] = (d[i - 1] + d[i]) / 2.
    }
    for (i, &slope) in d.iter().enumerate() {
        if slope == 0. {
            m[i] = 0.;
            m[i + 1] = 0.;
            continue;
        }
        let a = m[i] / slope;
        let b = m[i + 1] / slope;
        let s = a * a + b * b;
        if s > 9. {
            let k = 3. / s.sqrt();
            m[i] *= k;
            m[i + 1] *= k
        }
    }
    let mut i = 0;
    *p = (0..16)
        .map(|j| {
            let x = j * 17;
            while i < p.len() - 2 && x > p[i + 1].input {
                i += 1
            }
            let h = (p[i + 1].input - p[i].input) as f64;
            let t = ((x - p[i].input) as f64) / h;
            let t2 = t * t;
            let t3 = t2 * t;
            let y = (2. * t3 - 3. * t2 + 1.) * (p[i].output as f64)
                + (t3 - 2. * t2 + t) * h * m[i]
                + (3. * t2 - 2. * t3) * ((p[i + 1].output) as f64)
                + (t3 - t2) * h * m[i + 1];
            Point {
                input: x,
                output: y.round().clamp(0., 255.) as i64,
            }
        })
        .collect();
}
