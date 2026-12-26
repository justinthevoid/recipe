//! Damped integer Gauss–Newton search. Keep trial and reduction order
//! identical to internal/reverse/fit.go, including strict tie handling.
use super::{KNOTS, PI, Rgb, from_fn, metric::*, pool::Pool, recipe};
use crate::lut::v5::{Look, Patch, Tone};
use std::{
    collections::HashMap,
    ops::Range,
    sync::{Arc, Mutex, PoisonError},
};

pub(super) type Vector = [f64; 51];
pub(super) type Matrix = [Vector; 51];
pub(super) const SLIDERS: Range<usize> = 0..41;
pub(super) const STORED: Range<usize> = 5..51;
pub(super) const SCALE: Vector = [
    50., 50., 50., 42., 42., 38., 45., 45., 45., 45., 45., 45., 45., 45., 45., 45., 45., 45., 45.,
    45., 45., 45., 45., 45., 45., 45., 45., 45., 45., 45., 20., 20., 20., 20., 65., 20., 20., 65.,
    65., 65., 55., 42., 42., 42., 42., 42., 42., 42., 42., 42., 42.,
];

pub(super) fn cartesian(mut v: Vector) -> Vector {
    for i in [30, 35, 32] {
        let (s, c) = super::wheel::sin_cos(v[i] * PI / 180.);
        (v[i], v[i + 1]) = (v[i + 1] * c, v[i + 1] * s)
    }
    v
}
pub(super) fn discrete(mut v: Vector, monotone: bool) -> Vector {
    for i in [30, 35, 32] {
        let angle = (super::wheel::atan2(v[i + 1], v[i]) * 180. / PI).round_ties_even();
        (v[i], v[i + 1]) = ((angle + 360.) % 360., v[i].hypot(v[i + 1]))
    }
    for i in 0..51 {
        let (lo, hi) = match i {
            30 | 35 | 32 => (0., 359.),
            31 | 36 | 33 | 40 => (0., 100.),
            41..=50 => (if monotone && i > 41 { v[i - 1] } else { 0. }, 255.),
            _ => (-100., 100.),
        };
        v[i] = v[i].round_ties_even().clamp(lo, hi)
    }
    v
}
pub(super) fn axes(s: Range<usize>, q: Vector, step: f64, menu: bool) -> (Vec<Vector>, Vector) {
    let n = s.len();
    let mut vv = vec![[0.; 51]; 1 + 2 * n];
    vv[0] = discrete(q, false);
    let mut inv = [0.; 51];
    for (idx, i) in s.enumerate() {
        let radius = match i {
            41.. if menu => 0.5,
            _ if menu => 1.,
            30 | 31 | 32 | 33 | 35 | 36 => 0.48,
            34 | 40 => 1.5,
            41.. => 0.56,
            _ => 1.,
        };
        let delta = (step * radius).round_ties_even().max(1.);
        let (mut plus, mut minus) = (q, q);
        plus[i] += delta;
        minus[i] -= delta;
        let j = idx + 1;
        vv[j] = discrete(plus, false);
        vv[j + n] = discrete(minus, false);
        let width = cartesian(vv[j])[i] - cartesian(vv[j + n])[i];
        if width > 0.25 {
            inv[i] = 1. / width
        }
    }
    (vv, inv)
}
pub(super) fn raw_loss(sum: f64, squares: f64, n: usize) -> f64 {
    sum / n as f64 + 0.18 * (squares / n as f64 + 0.09).sqrt()
}
fn regularizer(i: usize) -> f64 {
    0.014 / sq(SCALE[i]) * if i >= 41 { 0.3 } else { 1. }
}
fn bend(v: &Vector, i: usize) -> f64 {
    let j = i - 41;
    (v[i + 1] - v[i]) / (KNOTS[j + 1] - KNOTS[j]) as f64
        - (v[i] - v[i - 1]) / (KNOTS[j] - KNOTS[j - 1]) as f64
}

// Cholesky decomposition and bounded back substitution.
pub(super) fn factor(s: Range<usize>, h: &mut Matrix) -> Result<(), String> {
    for i in s.clone() {
        for j in s.start..=i {
            let mut v = h[i][j];
            for k in s.start..j {
                v -= h[i][k] * h[j][k]
            }
            if i == j {
                if v <= 0. || !v.is_finite() {
                    return Err("singular inverse fit".into());
                }
                h[i][j] = v.sqrt()
            } else {
                h[i][j] = v / h[j][j]
            }
        }
    }
    Ok(())
}
pub(super) fn solve(s: Range<usize>, h: &Matrix, mut b: Vector) -> Vector {
    for i in s.clone() {
        for j in s.start..i {
            b[i] -= h[i][j] * b[j]
        }
        b[i] /= h[i][i]
    }
    let mut bound = 1f64;
    for i in s.clone().rev() {
        for j in i + 1..s.end {
            b[i] -= h[j][i] * b[j]
        }
        b[i] /= h[i][i];
        bound = bound.max((b[i] / SCALE[i]).abs())
    }
    for i in s {
        // The limiting axis is exactly one scale length. Dividing through
        // again can move half-integer line trials by one ulp.
        if bound > 1. && (b[i] / SCALE[i]).abs() == bound {
            b[i] = SCALE[i].copysign(-b[i])
        } else {
            b[i] /= -bound
        }
    }
    b
}

/// Chart colors, and what the look model prepares for each.
pub(super) struct Points {
    pub colors: Vec<Rgb>,
    pub patches: Vec<Patch>,
}
impl Points {
    pub fn new(colors: Vec<Rgb>) -> Self {
        let patches = colors.iter().copied().map(Patch::new).collect();
        Self { colors, patches }
    }
}

pub(super) struct Fit {
    prior: Vector,
    pub target: Vec<Rgb>,
    curves: HashMap<[u8; 10], Box<Tone>>,
    labs: Vec<Rgb>,
}
impl Fit {
    pub fn new(prior: Vector, y: &[Rgb]) -> Self {
        Self {
            prior,
            target: y.iter().copied().map(lab).collect(),
            curves: HashMap::new(),
            labs: Vec::new(),
        }
    }
    pub fn transform(&mut self, v: &Vector, sliders: bool) -> Result<Box<Look>, String> {
        let mut r = recipe(v);
        if sliders {
            r.highlights = v[0] as i64;
            r.shadows = v[1] as i64;
            r.contrast = v[2] as i64;
            r.whites = v[3] as i64;
            r.blacks = v[4] as i64;
            return Ok(Box::new(Look::new(&r, None)?));
        }
        let key = from_fn(|i| v[41 + i] as u8);
        if let Some(t) = self.curves.get(&key) {
            return Ok(Box::new(Look::with_tone(&r, t)?));
        }
        // The bank that the NP3 writer saves for these points.
        let mut record = [0; 578];
        record[..9].copy_from_slice(&[b'I', b'0', 0, 255, 0, 255, 1, 0, 10]);
        for (i, &x) in KNOTS.iter().enumerate() {
            record[9 + 2 * i] = x as u8;
            record[10 + 2 * i] = key[i]
        }
        let tone = Look::stored_tone(&crate::np3::curve::gamma_bank(&record)?)?;
        let look = Look::with_tone(&r, &tone)?;
        self.curves.insert(key, Box::new(tone));
        Ok(Box::new(look))
    }

    fn loss(&self, s: Range<usize>, v: &Vector, sum: f64, squares: f64) -> Result<f64, String> {
        let q = cartesian(*v);
        let mut loss = raw_loss(sum, squares, self.target.len());
        for i in s {
            loss += regularizer(i) * sq(q[i] - self.prior[i]);
            if (42..50).contains(&i) {
                loss += 0.012 * sq(bend(&q, i))
            }
            if i >= 42 && v[i] < v[i - 1] {
                return Ok(f64::INFINITY);
            }
        }
        if loss.is_finite() {
            Ok(loss)
        } else {
            Err("nonfinite inverse loss".into())
        }
    }
    fn score(&mut self, x: &[Patch], s: Range<usize>, v: &Vector) -> Result<f64, String> {
        let f = self.transform(v, s == SLIDERS)?;
        let (mut sum, mut squares) = (0., 0.);
        for (p, &t) in x.iter().zip(&self.target) {
            let d = norm(residual(lab(f.at(p)), t));
            sum += (d + 0.09).sqrt();
            squares += d
        }
        self.loss(s, v, sum, squares)
    }

    fn sample(&mut self, x: &[Patch], s: Range<usize>, vv: &[Vector]) -> Result<Vec<f64>, String> {
        let mut scores = Vec::with_capacity(vv.len());
        let n = x.len();
        self.labs.resize(n * vv.len(), [0.; 3]);
        let base = self.transform(&vv[0], s == SLIDERS)?;
        let steps: Vec<_> = x
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let (step, y) = base.center(p);
                let l = lab(y);
                self.labs[i] = l;
                (step, norm(residual(l, self.target[i])))
            })
            .collect();

        for (j, v) in vv.iter().enumerate().skip(1) {
            let trial = self.transform(v, s == SLIDERS)?;
            let change = trial.relative_to(&base);
            let (mut sum, mut squares) = (0., 0.);
            let (previous, rest) = self.labs.split_at_mut(n * j);
            let dst = &mut rest[..n];
            for (i, ((step, d), p)) in steps.iter().zip(x).enumerate() {
                let (color, cost) = if let Some(y) = change.changed(p, step) {
                    let l = lab(y);
                    (l, norm(residual(l, self.target[i])))
                } else {
                    (previous[i], *d)
                };
                dst[i] = color;
                sum += (cost + 0.09).sqrt();
                squares += cost;
            }
            scores.extend([sum, squares]);
        }
        Ok(scores)
    }

    fn normal(
        &self,
        s: Range<usize>,
        inv: Vector,
        mean: f64,
        total: usize,
    ) -> (Box<Matrix>, Vector) {
        let mut h = Box::new([[0.; 51]; 51]);
        let mut b = [0.; 51];
        let count = self.target.len();
        let residuals: Vec<_> = self
            .labs
            .iter()
            .zip(&self.target)
            .map(|(&l, &t)| residual(l, t))
            .collect();

        for (k, &t) in self.target.iter().enumerate() {
            let base = self.labs[k];
            let r = residuals[k];
            let w = (1. / (norm(r) + 0.09).sqrt() + 0.18 / (mean + 0.09).sqrt()) / total as f64;
            let metric: [Rgb; 3] = from_fn(|a| {
                let (mut plus, mut minus) = (base, base);
                plus[a] += 0.08;
                minus[a] -= 0.08;
                let (p, m) = (residual(plus, t), residual(minus, t));
                from_fn(|c| (p[c] - m[c]) / 0.16)
            });
            let mut jac = [[0.; 3]; 51];
            for i in s.clone() {
                let idx = (1 + i - s.start) * count + k;
                let (p, m) = (self.labs[idx], self.labs[idx + s.len() * count]);
                for a in 0..3 {
                    let d = (p[a] - m[a]) * inv[i];
                    for c in 0..3 {
                        jac[i][c] += d * metric[a][c]
                    }
                }
                b[i] += w * dot(jac[i], r);
                for j in s.start..=i {
                    h[i][j] += w * dot(jac[i], jac[j])
                }
            }
        }
        (h, b)
    }
    fn direction(
        &self,
        s: Range<usize>,
        q: Vector,
        normal: &(Box<Matrix>, Vector),
        damp: f64,
    ) -> Result<Vector, String> {
        let (mut h, mut b) = normal.clone();
        if s == STORED {
            for i in 42..50 {
                let j = i - 41;
                let a = 1. / (KNOTS[j] - KNOTS[j - 1]) as f64;
                let c = 1. / (KNOTS[j + 1] - KNOTS[j]) as f64;
                let w = [a, -a - c, c];
                for (u, &v) in w.iter().enumerate() {
                    b[i + u - 1] += 0.024 * v * bend(&q, i);
                    for k in 0..=u {
                        h[i + u - 1][i + k - 1] += 0.024 * v * w[k]
                    }
                }
            }
        }
        for i in s.clone() {
            let mut d = h[i][i];
            h[i][i] += 2. * regularizer(i);
            if s == STORED {
                d = h[i][i]
            }
            h[i][i] += damp * (d + 0.06 / sq(SCALE[i]));
            b[i] += 2. * regularizer(i) * (q[i] - self.prior[i])
        }
        factor(s.clone(), &mut h)?;
        Ok(solve(s, &h, b))
    }

    pub async fn optimize(
        &mut self,
        x: &Points,
        s: Range<usize>,
        start: Vector,
        rounds: usize,
        pool: &Pool,
    ) -> Result<Vector, String> {
        let mut current = start;
        let mut best = self.score(&x.patches, s.clone(), &current)?;
        let mut damp = 0.12;
        let mut history = vec![current];
        let refine = rounds == 8;
        let mut last = None;
        let mut vv = vec![];
        let mut normal = None;
        let mut scores = vec![];
        for it in 0..rounds {
            let step = if refine {
                match it {
                    0..=2 => 5.,
                    3..=5 => 3.,
                    _ => 1.,
                }
            } else {
                match it {
                    0..=2 => 8.,
                    3..=6 => 4.,
                    7..=10 => 2.,
                    _ => 1.,
                }
            };
            let q = cartesian(current);
            if last != Some((current, step)) {
                let (trials, inv) = axes(s.clone(), q, step, false);
                vv = trials;
                let (sums, h, b) = if pool.width > 1 {
                    let center = self.transform(&vv[0], s == SLIDERS)?;
                    let n = x.colors.len();
                    let mean = x
                        .patches
                        .iter()
                        .zip(&self.target)
                        .map(|(p, &t)| norm(residual(lab(center.at(p)), t)))
                        .sum::<f64>()
                        / n as f64;
                    let mut request = vec![step, s.start as f64, mean, n as f64];
                    request.extend(q);
                    request.extend_from_slice(x.colors.as_flattened());
                    request.extend_from_slice(self.target.as_flattened());
                    let replies = pool.run(request).await?;
                    let mut sums = vec![0.; 4 * s.len()];
                    let mut h = Box::new([[0.; 51]; 51]);
                    let mut b = [0.; 51];
                    let width = sums.len() + 51 * 52;
                    if replies.len() != width * pool.width {
                        return Err("invalid axis response".into());
                    }
                    for reply in replies.chunks_exact(width) {
                        for (dest, &value) in sums
                            .iter_mut()
                            .chain(h.as_flattened_mut())
                            .chain(&mut b)
                            .zip(reply)
                        {
                            *dest += value
                        }
                    }
                    (sums, h, b)
                } else {
                    let sums = self.sample(&x.patches, s.clone(), &vv)?;
                    let mean = self
                        .labs
                        .iter()
                        .zip(&self.target)
                        .map(|(&l, &t)| norm(residual(l, t)))
                        .sum::<f64>()
                        / x.colors.len() as f64;
                    let (h, b) = self.normal(s.clone(), inv, mean, x.colors.len());
                    (sums, h, b)
                };
                normal = Some((h, b));
                scores.clear();
                scores.push(f64::INFINITY);
                for (v, pair) in vv[1..].iter().zip(sums.as_chunks::<2>().0) {
                    scores.push(self.loss(s.clone(), v, pair[0], pair[1])?)
                }
                last = Some((current, step))
            }
            let direction = self.direction(s.clone(), q, normal.as_ref().unwrap(), damp)?;
            let lines = [1.25, 1., 0.72, 0.45, 0.24, 0.12].map(|k| {
                let mut cand = q;
                for i in s.clone() {
                    cand[i] += k * direction[i]
                }
                discrete(cand, true)
            });
            let line_scores = self.rank(pool, x, s.clone(), &lines).await?;
            let (pick, loss, wide) =
                choose_step(current, best, &lines, &line_scores, &vv[1..], &scores[1..]);
            let win = loss < best - 1e-7;
            if win {
                current = pick;
                best = loss
            }
            damp = if win && wide {
                (damp * 0.55).max(0.002)
            } else {
                (damp * 1.85).min(4.)
            };
            if it + 1 == rounds
                || (refine && matches!(it, 2 | 5))
                || (!refine && matches!(it, 4 | 8 | 11))
            {
                history.push(current)
            }
        }
        if s == SLIDERS {
            return Ok(current);
        }
        if !refine {
            let (mut smooth, mut down, mut up) = (current, current, current);
            for i in 41..=50 {
                if i > 41 && i < 50 {
                    smooth[i] = (0.6 * current[i] + 0.2 * (current[i - 1] + current[i + 1]))
                        .round_ties_even()
                }
                down[i] = (current[i] - 1.).max(0.);
                up[i] = (current[i] + 1.).min(255.);
            }
            history.extend([smooth, down, up])
        }
        let pick = |list: &[Vector], scores: Vec<f64>| -> Vector {
            let mut winner = 0;
            for i in 1..scores.len() {
                if scores[i] < scores[winner] {
                    winner = i
                }
            }
            list[winner]
        };
        current = pick(&history, self.rank(pool, x, STORED, &history).await?);
        let (mut local, _) = axes(41..51, cartesian(current), 1., false);
        for v in &mut local {
            for j in 42..51 {
                v[j] = v[j].max(v[j - 1])
            }
        }
        Ok(pick(&local, self.rank(pool, x, STORED, &local).await?))
    }

    async fn rank(
        &mut self,
        pool: &Pool,
        x: &Points,
        s: Range<usize>,
        list: &[Vector],
    ) -> Result<Vec<f64>, String> {
        if pool.width == 1 {
            return list
                .iter()
                .map(|v| self.score(&x.patches, s.clone(), v))
                .collect();
        }
        let mut request = vec![0., s.start as f64, 0., x.colors.len() as f64];
        request.extend(self.prior);
        request.extend_from_slice(x.colors.as_flattened());
        request.extend_from_slice(self.target.as_flattened());
        request.extend_from_slice(list.as_flattened());
        let scores = pool.run(request).await?;
        if scores.len() != list.len() {
            return Err("invalid line response".into());
        }
        Ok(scores)
    }
}

// Reference argmin takes the first minimum, lines before axes. Keep the
// line's score and damping if sharding changes a duplicate's last bits.
fn choose_step(
    current: Vector,
    best: f64,
    lines: &[Vector],
    scores: &[f64],
    axes: &[Vector],
    axis_scores: &[f64],
) -> (Vector, f64, bool) {
    let (mut pick, mut loss, mut wide) = (current, best, false);
    for (j, (&v, &score)) in lines.iter().zip(scores).enumerate() {
        if score < loss {
            (pick, loss, wide) = (v, score, j <= 2);
        }
    }
    for (&v, &score) in axes.iter().zip(axis_scores) {
        if score < loss && v != pick {
            (pick, loss, wide) = (v, score, false);
        }
    }
    (pick, loss, wide)
}

// Consecutive jobs nearly always search the same chart, natively from new
// threads each time. The first one prepares it for the others.
fn place(x: &[Rgb]) -> Arc<Points> {
    static LAST: Mutex<Option<Arc<Points>>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    match &*last {
        Some(points) if points.colors == x => points.clone(),
        _ => last.insert(Arc::new(Points::new(x.to_vec()))).clone(),
    }
}

// Jobs carry only chart values and numerical trials. Split derivative
// batches by patch, and independent line or bank scores by candidate.
pub fn evaluate(job: &[f64], id: usize, width: usize) -> Result<Vec<f64>, String> {
    if job.len() < 55 || id >= width || width > 8 {
        return Err("invalid fit job".into());
    }
    let step = job[0];
    let s = if job[1] == 0. { SLIDERS } else { STORED };
    let n = job[3] as usize;
    if !(1..=8192).contains(&n)
        || job.len() < 55 + n * 6
        || width > n
        || job.iter().any(|v| !v.is_finite())
    {
        return Err("invalid fit dimensions".into());
    }
    let q: Vector = job[4..55].try_into().unwrap();
    let (xy, tail) = job[55..].split_at(n * 6);
    let (x, y) = xy.as_chunks::<3>().0.split_at(n);
    let span = |count: usize| id * count / width..(id + 1) * count / width;
    let range = if step > 0. { span(n) } else { 0..n };
    let points = place(x);
    let x = &points.patches[range.clone()];
    let mut fit = Fit {
        prior: q,
        target: y[range].to_vec(),
        labs: Vec::new(),
        curves: HashMap::new(),
    };
    if step > 0. {
        let (vv, inv) = axes(s.clone(), q, step, false);
        let mut sums = fit.sample(x, s.clone(), &vv)?;
        let (h, b) = fit.normal(s, inv, job[2], n);
        sums.extend_from_slice(h.as_flattened());
        sums.extend(b);
        Ok(sums)
    } else {
        let (list, rem) = tail.as_chunks::<51>();
        if !rem.is_empty() || list.len() > 21 || tail.iter().any(|v| v.abs() > 360.) {
            return Err("invalid fit candidates".into());
        }
        list[span(list.len())]
            .iter()
            .map(|v| fit.score(x, s.clone(), v))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_axis_step() {
        let mut line = [0.; 51];
        line[0] = 1.;
        let mut other = line;
        other[0] = 2.;
        let lower = 1_f64.next_down();
        for (axis, score, wide) in [
            (line, 1., true),
            (line, lower, true),
            (other, 1., true),
            (other, lower, false),
        ] {
            let step = choose_step([0.; 51], 2., &[line], &[1.], &[axis], &[score]);
            assert_eq!(
                step,
                if wide {
                    (line, 1., true)
                } else {
                    (axis, score, false)
                }
            );
        }
    }

    #[test]
    fn exact_limiting_axis() {
        let mut h = [[0.; 51]; 51];
        h[3][3] = 1.;
        let mut b = [0.; 51];
        b[3] = 42.04;
        assert_eq!(solve(3..4, &h, b)[3], -42.);
    }

    #[test]
    fn quantize_equal_radius_wheel_trial() {
        let mut v = [0.; 51];
        v[30] = 243.;
        v[31] = 2.;
        let mut q = cartesian(v);
        q[31] -= 2.;
        assert_eq!(discrete(q, false)[30], 257.);
    }
}
