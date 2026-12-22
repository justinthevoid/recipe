use super::{N, Settings, sq};

// The calibrated input is the stored 257-word bank. The graph points alone
// omit range and scalar effects. Project onto the old eight-point XMP grid.
fn project(samples: &[u16; 257]) -> Result<Vec<(usize, usize)>, String> {
    if samples.iter().any(|&w| w > 32768) {
        return Err("v5 stored curve exceeds 32768".into());
    }
    if samples.iter().all(|&w| w == 0) {
        return Err("v5 stored curve is empty".into());
    }
    let q = samples.map(|w| ((usize::from(w) + 4) / 8).min(4095));
    let mut target = [0.; 256];
    let mut value = [0.; 256];
    let mut y = [0; 256];
    for i in 0..256 {
        let n = q[i] * (255 - i) + q[i + 1] * i;
        target[i] = n as f64 / 255.;
        y[i] = (2 * n + 4095) / 8190;
        value[i] = y[i] as f64 * (4095. / 255.);
    }

    // Piecewise-linear error peaks at endpoints or original breakpoints.
    let mut cost = vec![[0.; 256]; 256];
    for b in 1..256 {
        for a in 0..b {
            let slope = (value[b] - value[a]) / (b - a) as f64;
            let mut loss = (value[a] - target[a])
                .abs()
                .max((value[b] - target[b]).abs());
            let first = (a * 256).div_ceil(255);
            for (i, &sample) in q.iter().enumerate().take(b * 256 / 255 + 1).skip(first) {
                loss = loss.max(
                    (value[a] + slope * ((i * 255) as f64 / 256. - a as f64) - sample as f64).abs(),
                );
            }
            cost[b][a] = loss;
        }
    }
    // Strict comparisons prefer fewer knots and the earliest predecessor.
    let mut prev = [[0; 256]; 9];
    let mut dp = [f64::INFINITY; 256];
    dp[0] = 0.;
    let (mut count, mut best) = (0, f64::INFINITY);
    for (k, row) in prev.iter_mut().enumerate().skip(2) {
        let mut next = [f64::INFINITY; 256];
        for (b, v) in next.iter_mut().enumerate() {
            for a in k - 2..b {
                let loss = dp[a].max(cost[b][a]);
                if loss < *v {
                    *v = loss;
                    row[b] = a;
                }
            }
        }
        if next[255] < best {
            count = k;
            best = next[255];
        }
        dp = next;
    }
    let mut points = vec![(0, 0); count];
    let mut x = 255;
    for k in (1..=count).rev() {
        points[k - 1] = (x, y[x]);
        x = prev[k][x];
    }
    Ok(points)
}

pub(crate) fn endpoint(h0: f64, h1: f64, d0: f64, d1: f64) -> f64 {
    let v = ((2. * h0 + h1) * d0 - h0 * d1) / (h0 + h1);
    if v * d0 <= 0. {
        0.
    } else if d0 * d1 < 0. && v.abs() > 3. * d0.abs() {
        3. * d0
    } else {
        v
    }
}

impl Settings {
    pub(super) fn stored_curve(&mut self, samples: &[u16; 257]) -> Result<(), String> {
        let pts = project(samples)?;
        self.authored(&pts);
        Ok(())
    }
    pub(super) fn authored(&mut self, pts: &[(usize, usize)]) {
        let n = pts.len();
        let [mut x, mut y, mut h, mut d, mut second, mut slope, mut diag] = [[0.; 10]; 7];
        for (i, &(u, v)) in pts.iter().enumerate() {
            x[i] = u as f64 / 255.;
            y[i] = v as f64 / 255.;
            if i > 0 {
                h[i - 1] = x[i] - x[i - 1];
                d[i - 1] = (y[i] - y[i - 1]) / h[i - 1];
            }
        }
        // Natural cubic by tridiagonal elimination.
        for i in 1..n - 1 {
            diag[i] = 2. * (h[i - 1] + h[i]);
            second[i] = 6. * (d[i] - d[i - 1]);
            if i > 1 {
                let f = h[i - 1] / diag[i - 1];
                diag[i] -= f * h[i - 1];
                second[i] -= f * second[i - 1];
            }
        }
        for i in (1..n - 1).rev() {
            second[i] = (second[i] - h[i] * second[i + 1]) / diag[i];
        }
        // PCHIP on the same knots, with limited one-sided endpoints.
        slope[0] = d[0];
        slope[n - 1] = d[0];
        if n > 2 {
            slope[0] = endpoint(h[0], h[1], d[0], d[1]);
            slope[n - 1] = endpoint(h[n - 2], h[n - 3], d[n - 2], d[n - 3]);
            for i in 1..n - 1 {
                if d[i - 1] * d[i] > 0. {
                    let a = 2. * h[i] + h[i - 1];
                    let b = h[i] + 2. * h[i - 1];
                    slope[i] = (a + b) / (a / d[i - 1] + b / d[i]);
                }
            }
        }
        let mut residual = [0.; N + 1];
        let mut j = 0;
        for (i, v) in residual.iter_mut().enumerate() {
            let z = i as f64 / N as f64;
            while j < n - 2 && z > x[j + 1] {
                j += 1;
            }
            let b = (z - x[j]) / h[j];
            let a = 1. - b;
            let f = a * y[j]
                + b * y[j + 1]
                + ((a * a * a - a) * second[j] + (b * b * b - b) * second[j + 1]) * h[j] * h[j]
                    / 6.;
            let p = a * a * (1. + 2. * b) * y[j]
                + b * b * (1. + 2. * a) * y[j + 1]
                + a * b * h[j] * (a * slope[j] - b * slope[j + 1]);
            self.natural[i] = f - z;
            self.alt[i] = p - f;
            *v = p - z;
            self.active |= f != z;
        }
        // Gaussian blur of the PCHIP residual, nearest-edge extension.
        let sigma = 0.035 * N as f64;
        let radius = (4. * sigma).round() as usize;
        let kernel: Vec<_> = (0..=2 * radius)
            .map(|i| (-0.5 * sq((i as f64 - radius as f64) / sigma)).exp())
            .collect();
        let sum: f64 = kernel.iter().sum();
        if n == 10
            && pts
                .iter()
                .zip(crate::reverse::KNOTS)
                .all(|(p, k)| p.0 == k as usize)
        {
            // For fixed abscissae the PCHIP residual is linear in ten
            // offsets and ten (limited) slopes. Filter their basis once.
            static BASIS: std::sync::OnceLock<Vec<[f64; 20]>> = std::sync::OnceLock::new();
            let basis = BASIS.get_or_init(|| {
                let mut weights = vec![[0.; 20]; N + 1];
                let mut j = 0;
                for (i, w) in weights.iter_mut().enumerate() {
                    let z = i as f64 / N as f64;
                    while j < 8 && z > x[j + 1] {
                        j += 1
                    }
                    let b = (z - x[j]) / h[j];
                    let a = 1. - b;
                    w[j] = a * a * (1. + 2. * b);
                    w[j + 1] = b * b * (1. + 2. * a);
                    w[j + 10] = a * a * b * h[j];
                    w[j + 11] = -a * b * b * h[j];
                }
                let mut filtered = vec![[0.; 20]; N + 1];
                for (i, row) in filtered.iter_mut().enumerate() {
                    for (k, &v) in kernel.iter().enumerate() {
                        let w = &weights[(i + k).saturating_sub(radius).min(N)];
                        for j in 0..20 {
                            row[j] += v * w[j]
                        }
                    }
                    for q in row {
                        *q /= sum
                    }
                }
                filtered
            });
            for (i, row) in basis.iter().enumerate() {
                let mut value = 0.;
                for j in 0..10 {
                    value += row[j] * (y[j] - x[j]) + row[j + 10] * (slope[j] - 1.)
                }
                self.bend[i] = value - residual[i];
            }
            // Only the current forward fit uses slope. It always receives
            // the projected bank (at most eight knots).
            return;
        }
        for (i, &v) in residual.iter().enumerate() {
            let (lo, hi) = (i.saturating_sub(1), (i + 1).min(N));
            self.slope[i] = (residual[hi] - residual[lo]) * N as f64 / (hi - lo) as f64;
            let mut filtered = 0.;
            for (k, w) in kernel.iter().enumerate() {
                filtered += w * residual[(i + k).saturating_sub(radius).min(N)];
            }
            self.bend[i] = filtered / sum - v;
        }
    }
}
