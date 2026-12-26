use super::{Digest, Rgb, Sha256, features::Features};
pub const MAX_BYTES: usize = 64 << 20;
struct Group {
    positions: Vec<usize>,
    chart: Vec<[f64; 13]>,
    support: Vec<[f64; 107]>,
    alpha: Vec<Rgb>,
}
pub struct Model {
    pub(super) emulator: Option<super::emulator::Emulator>,
    pub(super) policy: usize,
    b: Vec<Rgb>,
    groups: Vec<Group>,
    pub(super) clarity: Vec<Rgb>,
    pub(super) stops: Vec<[Rgb; 15]>,
}

pub(super) struct Decoder<'a> {
    pub(super) data: &'a [u8],
    pub(super) compact: bool,
}
impl Decoder<'_> {
    fn next<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let (word, rest) = self
            .data
            .split_first_chunk()
            .ok_or("invalid reverse model payload")?;
        self.data = rest;
        Ok(*word)
    }
    pub(super) fn count(&mut self) -> Result<usize, String> {
        Ok(u32::from_le_bytes(self.next()?) as usize)
    }
    pub(super) fn row<const N: usize>(&mut self, exact: bool) -> Result<[f64; N], String> {
        let mut row = [0.; N];
        for x in &mut row {
            *x = if self.compact && !exact {
                f64::from(f32::from_le_bytes(self.next()?))
            } else {
                f64::from_le_bytes(self.next()?)
            };
            if !(-1e9..=1e9).contains(x) {
                return Err("invalid reverse model payload".into());
            }
        }
        Ok(row)
    }
    pub(super) fn rows<const N: usize>(&mut self, n: usize) -> Result<Vec<[f64; N]>, String> {
        (0..n).map(|_| self.row(false)).collect()
    }
}
impl Model {
    pub(super) fn v5(
        emulator: super::emulator::Emulator,
        clarity: Vec<Rgb>,
        stops: Vec<[Rgb; 15]>,
    ) -> Self {
        Self {
            emulator: Some(emulator),
            policy: 1,
            b: vec![],
            groups: vec![],
            clarity,
            stops,
        }
    }
    pub fn engine(&self) -> &'static str {
        if self.emulator.is_some() { "v5" } else { "v3" }
    }
    pub fn load(bytes: &[u8]) -> Result<Self, String> {
        if !(56..=MAX_BYTES).contains(&bytes.len())
            || !(bytes.starts_with(b"RCPV5\0\0\x01")
                || bytes.starts_with(b"RCPV3\0\0") && matches!(bytes[7], 1 | 2))
        {
            return Err("invalid reverse model size or signature".into());
        }
        let (payload, hash) = bytes.split_at(bytes.len() - 32);
        if Sha256::digest(payload)[..] != *hash {
            return Err("reverse model checksum mismatch".into());
        }
        let mut d = Decoder {
            data: &payload[8..],
            compact: bytes[7] == 2,
        };
        if bytes[4] == b'5' {
            return d.load_v5();
        }
        let (kind, ng, total, policy) = (d.count()?, d.count()?, d.count()?, d.count()?);
        if kind != 1 || !(1..=64).contains(&ng) || !(1..=8192).contains(&total) || policy > 3 {
            return Err("invalid reverse model dimensions or policy".into());
        }
        let b = d.rows(241)?;
        let mut seen = vec![false; total];
        let mut groups = Vec::new();
        let mut covered = 0;
        for k in 0..ng {
            let (n, m) = (d.count()?, d.count()?);
            if !(1..=4096).contains(&n)
                || m == 0
                || m > total - covered
                || n * m * 3 * (if d.compact { 4 } else { 8 }) > d.data.len()
            {
                return Err(format!("invalid reverse group {k}"));
            }
            covered += m;
            let mut positions = Vec::with_capacity(m);
            for _ in 0..m {
                let i = d.count()?;
                if i >= total || seen[i] {
                    return Err(format!("invalid chart order in group {k}"));
                }
                seen[i] = true;
                positions.push(i);
            }
            let mut chart = Vec::with_capacity(m);
            for _ in 0..m {
                let row = d.row::<13>(true)?;
                for (i, v) in row.iter().enumerate() {
                    if v.abs() > 1. || ((i < 7 || i == 12) && *v < 0.) {
                        return Err(format!("invalid chart value in group {k}"));
                    }
                }
                chart.push(row)
            }
            groups.push(Group {
                positions,
                chart,
                support: d.rows(n)?,
                alpha: d.rows(n * m)?,
            })
        }
        if covered != total {
            return Err("incomplete chart".into());
        }
        let clarity = d.rows(total * 41)?;
        let mut stops = vec![[[0.; 3]; 15]; total];
        for row in &mut stops {
            for p in row {
                *p = d.row(false)?;
                if p.iter().any(|v| v.abs() > 4.) {
                    return Err("invalid camera response".into());
                }
            }
        }
        if !d.data.is_empty() {
            return Err("invalid reverse model payload".into());
        }
        Ok(Self {
            emulator: None,
            policy,
            b,
            groups,
            clarity,
            stops,
        })
    }
    pub(super) fn chart(&self, f: &Features) -> (Vec<Rgb>, Vec<Rgb>) {
        let step = (20. + (f.input.clarity as f64 / 5.).round()) as usize;
        self.targets(&f.z, step, |_, row| f.row(row))
    }
    fn targets(
        &self,
        z: &[f64; 107],
        step: usize,
        features: impl Fn(usize, [f64; 13]) -> [f64; 241],
    ) -> (Vec<Rgb>, Vec<Rgb>) {
        let n = self.stops.len();
        let mut x = vec![[0.; 3]; n];
        let mut y = x.clone();
        for g in &self.groups {
            for (&pos, &row) in g.positions.iter().zip(&g.chart) {
                x[pos].copy_from_slice(&row[..3]);
                y[pos].copy_from_slice(&row[3..6]);
                for (v, w) in features(pos, row).into_iter().zip(&self.b) {
                    add(&mut y[pos], v, w)
                }
            }
            // Traverse support-major weights sequentially, preserving per-row order.
            for (u, alpha) in g.support.iter().zip(g.alpha.chunks_exact(g.chart.len())) {
                let (mut dot, mut d2) = (0., 0.);
                for (&a, &b) in z.iter().zip(u) {
                    dot += a * b;
                    d2 += (a - b) * (a - b)
                }
                let w = 4. * (2. + 0.22 * dot + (-0.6 * d2).exp() + 1.25 * (-0.12 * d2).exp());
                for (&pos, v) in g.positions.iter().zip(alpha) {
                    add(&mut y[pos], w, v)
                }
            }
        }
        for (i, p) in y.iter_mut().enumerate() {
            for (c, v) in p.iter_mut().enumerate() {
                *v = (*v - self.clarity[n * step + i][c]).clamp(0., 1.)
            }
        }
        (x, y)
    }
}
fn add(dst: &mut Rgb, v: f64, w: &Rgb) {
    for c in 0..3 {
        dst[c] += v * w[c]
    }
}
