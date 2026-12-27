use crate::models::ToneCurvePoint;

/// Lightroom's linear default: the diagonal from (0,0) to (255,255). Writing it
/// would put the NP3 into curve mode and discard the five tone sliders. A
/// diagonal that starts above 0 or ends below 255 still clips, so it is kept.
/// `points` must be bounded and sorted, as `master_points` builds them.
fn is_identity(points: &[ToneCurvePoint]) -> bool {
    matches!(
        (points.first(), points.last()),
        (Some(a), Some(b)) if (a.input, a.output, b.input, b.output) == (0, 0, 255, 255)
    ) && points.iter().all(|p| p.input == p.output)
}

/// Whether a Lightroom master curve is the linear default, which needs no NP3
/// curve and no warning.
pub(crate) fn is_linear(input: &[ToneCurvePoint]) -> bool {
    let mut values = [None; 256];
    for p in input {
        values[p.input.clamp(0, 255) as usize] = Some(p.output.clamp(0, 255));
    }
    let points: Vec<_> = values
        .into_iter()
        .enumerate()
        .filter_map(|(i, y)| {
            y.map(|output| ToneCurvePoint {
                input: i as i64,
                output,
            })
        })
        .collect();
    is_identity(&points)
}

// Match Go's bounded sort, last duplicate wins, then remove the smallest
// interior triangle until the graph fits the Nikon point limit.
pub(crate) fn master_points(input: &[ToneCurvePoint]) -> Vec<ToneCurvePoint> {
    let mut values = [None; 256];
    for p in input {
        values[p.input.clamp(0, 255) as usize] = Some(p.output.clamp(0, 255));
    }
    let mut points: Vec<_> = values
        .into_iter()
        .enumerate()
        .filter_map(|(i, y)| {
            y.map(|output| ToneCurvePoint {
                input: i as i64,
                output,
            })
        })
        .collect();
    if points.len() < 2 || is_identity(&points) {
        return vec![];
    }
    while points.len() > 20 {
        let i = (1..points.len() - 1)
            .min_by_key(|&i| {
                let (a, b, c) = (points[i - 1], points[i], points[i + 1]);
                ((b.input - a.input) * (c.output - a.output)
                    - (c.input - a.input) * (b.output - a.output))
                    .abs()
            })
            .unwrap();
        points.remove(i);
    }
    points
}

pub(super) fn record(points: &[ToneCurvePoint]) -> Result<[u8; 578], String> {
    let mut g = [0; 578];
    g[..9].copy_from_slice(&[b'I', b'0', 0, 255, 0, 255, 1, 0, points.len() as u8]);
    for (i, p) in points.iter().enumerate() {
        g[9 + 2 * i] = p.input as u8;
        g[10 + 2 * i] = p.output as u8;
    }
    for (i, value) in gamma_bank(&g)?.into_iter().enumerate() {
        g[64 + 2 * i..66 + 2 * i].copy_from_slice(&value.to_be_bytes());
    }
    Ok(g)
}

// Keep evaluation order aligned with GammaBankFromPoints, including the
// correction over the authored span and rounding only after output scaling.
pub(crate) fn gamma_bank(g: &[u8]) -> Result<[u16; 257], String> {
    if g.len() != 578 || !g.starts_with(b"I0") || !(2..=20).contains(&g[8]) {
        return Err("invalid NP3 gamma record".into());
    }
    let (lo, hi, bot, top) = (g[2] as f64, g[3] as f64, g[4] as f64, g[5] as f64);
    let gamma = g[6] as f64 + g[7] as f64 / 100.;
    if hi <= lo || top <= bot || gamma <= 0. {
        return Err("invalid NP3 gamma bounds or scalar".into());
    }
    let n = usize::from(g[8]);
    let mut x = [0.; 20];
    let mut y = [0.; 20];
    for i in 0..n {
        x[i] = g[9 + 2 * i] as f64;
        y[i] = g[10 + 2 * i] as f64;
        if i > 0 && x[i] <= x[i - 1] {
            return Err("NP3 graph inputs must increase".into());
        }
    }
    // Natural spline, with zero second derivatives at both ends. Eliminate
    // the lower diagonal in place, then solve backwards for the interior.
    let mut m = [0.; 20];
    let mut diag = [0.; 20];
    for i in 1..n - 1 {
        let left = x[i] - x[i - 1];
        let right = x[i + 1] - x[i];
        diag[i] = 2. * (left + right);
        m[i] = 6. * ((y[i + 1] - y[i]) / right - (y[i] - y[i - 1]) / left);
        if i > 1 {
            let f = left / diag[i - 1];
            diag[i] -= f * left;
            m[i] -= f * m[i - 1];
        }
    }
    for i in (1..n - 1).rev() {
        m[i] = (m[i] - (x[i + 1] - x[i]) * m[i + 1]) / diag[i];
    }
    Ok(std::array::from_fn(|j| {
        let t = j as f64 * (255. / 256.);
        let w = (((t - lo) / (hi - lo)).clamp(0., 1.) * 255.).clamp(x[0], x[n - 1]);
        let u = (w - x[0]) / (x[n - 1] - x[0]);
        let i = x[..n].partition_point(|&v| v < w).saturating_sub(1);
        let h = x[i + 1] - x[i];
        let b = (w - x[i]) / h;
        let a = 1. - b;
        let spline = a * y[i]
            + b * y[i + 1]
            + ((a * a * a - a) * m[i] + (b * b * b - b) * m[i + 1]) * h * h / 6.;
        let scaled = spline / 255. + (u.powf(1. / gamma) - u);
        ((bot + (top - bot) * scaled.clamp(0., 1.)) * 32767. / 255. + 0.5).floor() as u16
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn linear_curve_is_no_curve() {
        let p = |input, output| ToneCurvePoint { input, output };
        assert!(master_points(&[p(0, 0), p(128, 128), p(255, 255)]).is_empty());
        assert_eq!(master_points(&[p(0, 10), p(255, 245)]).len(), 2);
        // A diagonal that starts above black still lifts the shadows.
        assert_eq!(master_points(&[p(32, 32), p(255, 255)]).len(), 2);
        assert_eq!(master_points(&[p(0, 0), p(224, 224)]).len(), 2);
        assert!(is_linear(&[p(255, 255), p(0, 0)]));
        assert!(!is_linear(&[p(32, 32), p(255, 255)]));
    }
    #[test]
    fn bounds_and_scalar() {
        let mut g = [0; 578];
        g[..13].copy_from_slice(&[b'I', b'0', 16, 239, 10, 245, 2, 0, 2, 0, 0, 255, 255]);
        let b = gamma_bank(&g).unwrap();
        assert_eq!([b[0], b[128], b[256]], [1285, 22638, 31482]);
        // A stored bank has no influence.
        g[64] = 255;
        assert_eq!(gamma_bank(&g).unwrap(), b);
        for (i, v) in [(0, 0), (3, 16), (5, 10), (6, 0), (8, 1), (8, 21), (11, 0)] {
            let mut bad = g;
            bad[i] = v;
            assert!(gamma_bank(&bad).is_err(), "byte {i}");
        }
        assert!(gamma_bank(&g[..577]).is_err());
    }
    #[test]
    fn banks_match_nikon_files() {
        for (name, start) in [
            ("tonecurve-black", 396),
            ("tonecurve-white", 396),
            ("tonecurve-noop", 396),
            ("tonecurve-max-point", 396),
            ("comment-a-tonecurve", 406),
        ] {
            let root = concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../internal/formats/np3/testdata/ssssota/"
            );
            let data = std::fs::read(format!("{root}{name}.NP3")).unwrap();
            assert_eq!(data.len(), start + 578 + 4, "{name}");
            let g = &data[start..start + 578];
            let bank: Vec<_> = (gamma_bank(g).unwrap().iter())
                .flat_map(|v| v.to_be_bytes())
                .collect();
            assert_eq!(bank, g[64..], "{name}");
        }
    }
}
