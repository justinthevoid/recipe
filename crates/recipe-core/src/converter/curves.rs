use super::UniversalRecipe;
use crate::models::ToneCurvePoint as Point;
pub(super) fn flatten(r: &mut UniversalRecipe) {
    let p = &mut r.point_curve;
    let [b, s, h, w, c] = if p.len() >= 2 {
        p.sort_by_key(|p| p.input);
        let dev = |x| {
            let i = p.partition_point(|a| a.input < x);
            let y = if i == 0 {
                p[0].output
            } else if x >= p[p.len() - 1].input {
                // Several points can share the last input. The last one counts.
                p[p.len() - 1].output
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

// Ported from internal/converter/converter_test.go and densify_test.go.
#[cfg(test)]
mod tests {
    use super::*;

    fn recipe(points: &[(i64, i64)]) -> UniversalRecipe {
        UniversalRecipe {
            point_curve: points
                .iter()
                .map(|&(input, output)| Point { input, output })
                .collect(),
            ..Default::default()
        }
    }
    /// Blacks, shadows, highlights, whites and contrast after flattening.
    fn flat(mut r: UniversalRecipe) -> [i64; 5] {
        flatten(&mut r);
        assert!(r.point_curve.is_empty() && r.parametric() == [0; 4]);
        [r.blacks, r.shadows, r.highlights, r.whites, r.contrast]
    }

    #[test]
    fn flatten_moves_a_curve_into_the_sliders() {
        let s = [(0, 0), (64, 50), (128, 128), (192, 210), (255, 255)];
        assert_eq!(flat(recipe(&s)), [-2, -10, 14, 1, 12]);
        let mut shuffled = s;
        shuffled.reverse();
        assert_eq!(flat(recipe(&shuffled)), [-2, -10, 14, 1, 12]);
        assert_eq!(flat(recipe(&[(0, 0), (255, 255)])), [0; 5]);
    }

    #[test]
    fn flatten_uses_the_last_of_several_final_points() {
        // Whites are read at 245: 230 is 15 below the diagonal, 200 is 45.
        let r = recipe(&[(0, 0), (245, 200), (245, 230)]);
        assert_eq!(flat(r)[3], -11);
        assert_eq!(flat(recipe(&[(0, 0), (245, 230), (245, 200)]))[3], -35);
        // The first point also covers everything below it.
        assert_eq!(flat(recipe(&[(64, 80), (64, 10), (255, 255)]))[1], 12);
    }

    #[test]
    fn flatten_reads_the_parametric_sliders() {
        let zones = UniversalRecipe {
            tone_curve_shadows: -30,
            tone_curve_darks: -10,
            tone_curve_lights: 20,
            tone_curve_highlights: 40,
            ..Default::default()
        };
        assert_eq!(flat(zones.clone()), [-30, -20, 30, 40, 25]);
        let mut r = zones;
        flatten(&mut r);
        let splits = |r: &UniversalRecipe| {
            [
                r.tone_curve_shadow_split,
                r.tone_curve_midtone_split,
                r.tone_curve_highlight_split,
            ]
        };
        // Zero splits would show as fog in Lightroom.
        assert_eq!(splits(&r), [25, 50, 75]);
        let mut r = UniversalRecipe {
            tone_curve_shadows: -10,
            tone_curve_shadow_split: 22,
            tone_curve_midtone_split: 53,
            tone_curve_highlight_split: 80,
            ..Default::default()
        };
        flatten(&mut r);
        assert_eq!(splits(&r), [22, 53, 80]);
        let plain = UniversalRecipe {
            contrast: 10,
            highlights: -20,
            ..Default::default()
        };
        let mut r = plain.clone();
        flatten(&mut r);
        assert_eq!(r, plain);
    }

    fn at(p: &[Point], x: i64) -> i64 {
        let i = p.partition_point(|a| a.input < x).max(1);
        let (a, b) = (p[i - 1], p[i]);
        a.output + (b.output - a.output) * (x - a.input) / (b.input - a.input)
    }

    #[test]
    fn densify_samples_a_monotone_curve() {
        let mut r = recipe(&[(0, 0), (255, 255)]);
        densify(&mut r);
        let p = &r.point_curve;
        assert_eq!(p.len(), 16);
        assert_eq!((p[0].output, p[15].output), (0, 255));
        assert!((p[8].output - p[8].input).abs() <= 12);

        let data =
            include_bytes!("../../../../internal/formats/np3/testdata/densify-curves-input.np3");
        let mut r = crate::np3::parse(data).unwrap();
        let authored = r.point_curve.clone();
        densify(&mut r);
        let p = &r.point_curve;
        assert!(p.iter().zip(0..).all(|(p, i)| p.input == i * 17));
        assert!(p.is_sorted_by_key(|p| p.output));
        assert_eq!((p[0].output, p[15].output), (0, 255));
        // Below the diagonal to the first authored point.
        assert!(p[1].output < 13);
        for a in authored {
            assert!((at(p, a.input) - a.output).abs() <= 2, "{a:?}");
        }
    }

    #[test]
    fn densify_keeps_a_lifted_black_and_bad_order() {
        let mut r = recipe(&[(255, 255), (0, 6), (30, 80), (30, 40)]);
        densify(&mut r);
        assert_eq!(r.point_curve[0].output, 6);
        assert_eq!(r.point_curve[15].output, 255);
        assert!(r.point_curve.is_sorted_by_key(|p| p.output));
        let mut r = recipe(&[(128, 0), (128, 128)]);
        densify(&mut r);
        assert_eq!(r.point_curve[15].output, 255);
    }
}
