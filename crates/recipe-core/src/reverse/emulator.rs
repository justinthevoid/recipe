//! Camera Raw emulator for the opt-in v5 card engine.
use super::{Model, Rgb, from_fn, metric::dot, model::Decoder};
use std::f64::consts::PI;
pub(super) type Input = [f64; 1102];
pub(super) struct Emulator {
    pub x: Vec<Rgb>,
    context: Vec<[f64; 22]>,
    nets: Vec<Network>,
}
#[derive(Default)]
struct Network {
    wb: Vec<f64>,
    primary: Vec<f64>,
    response: Vec<f64>,
    clr: Vec<f64>,
    para: Vec<f64>,
    p: Vec<f64>,
    movement: Vec<f64>,
    grade: Vec<f64>,
    grading: Vec<f64>,
    vig: Vec<f64>,
    layers: Vec<Mlp>,
}
struct Mlp {
    w: Vec<f64>,
    b: Vec<f64>,
    u: Vec<f64>,
    c: Vec<f64>,
    v: Vec<f64>,
    out: usize,
}
impl Decoder<'_> {
    pub(super) fn load_v5(&mut self) -> Result<Model, String> {
        let n = self.count()?;
        if !(1..=8192).contains(&n)
            || self.count()? != 1
            || self.count()? != 18
            || self.count()? != 15
            || self.count()? != 8
            || self.count()? != 360
            || self.data.len() != 82182 * 4 + n * (3 * 8 + 22 * 4 + 41 * 3 * 8 + 15 * 3 * 8)
        {
            return Err("invalid reverse v5 dimensions or solver".into());
        }
        self.compact = true;
        let mut read = |size: usize| {
            (0..size)
                .map(|_| self.row::<1>(false).map(|v| v[0]))
                .collect::<Result<Vec<_>, String>>()
        };
        let mut nets = Vec::new();
        for i in 0..5 {
            let mut a = Network::default();
            let dims: &[[usize; 4]] = if i < 3 {
                a.movement = read(16)?;
                &[
                    [13, 20, 20, 3],
                    [27, 32, 32, 3],
                    [37, 48, 48, 5],
                    [34, 32, 32, 3],
                    [31, 40, 40, 4],
                    [24, 32, 32, 3],
                    [23, 32, 32, 3],
                    [46, 48, 48, 3],
                ]
            } else {
                a.wb = read(9)?;
                a.primary = read(54)?;
                a.response = read(342)?;
                a.clr = read(48)?;
                a.para = read(12)?;
                a.p = read(32)?;
                a.movement = read(16)?;
                a.grade = read(9)?;
                a.grading = read(12)?;
                read(3)?; // shadow term overwritten before output in the reference
                a.vig = read(10)?;
                if i == 3 {
                    &[
                        [13, 20, 20, 3],
                        [56, 40, 40, 5],
                        [53, 36, 36, 3],
                        [43, 40, 40, 3],
                    ]
                } else {
                    &[[31, 32, 24, 4], [36, 32, 24, 3], [25, 32, 24, 3]]
                }
            };
            for &[j, h, k, o] in dims {
                a.layers.push(Mlp {
                    w: read(j * h)?,
                    b: read(h)?,
                    u: read(h * k)?,
                    c: read(k)?,
                    v: read(k * o)?,
                    out: o,
                });
            }
            nets.push(a)
        }
        self.compact = false;
        let x = self.rows::<3>(n)?;
        self.compact = true;
        let context = self.rows::<22>(n)?;
        self.compact = false;
        let clarity = self.rows::<3>(41 * n)?;
        let mut stops = vec![[[0.; 3]; 15]; n];
        for row in &mut stops {
            for point in row {
                *point = self.row(true)?
            }
        }
        if x.iter().flatten().any(|v| !(0.0..=1.0).contains(v))
            || context.iter().any(|r| {
                r.iter()
                    .enumerate()
                    .any(|(j, v)| v.abs() > 100. || ((j < 3 || j == 9) && !(0.0..=1.0).contains(v)))
            })
            || clarity.iter().flatten().any(|v| v.abs() > 1.)
            || stops.iter().flatten().flatten().any(|v| v.abs() > 4.)
            || !self.data.is_empty()
        {
            return Err("invalid reverse model payload".into());
        }
        Ok(Model::v5(Emulator { x, context, nets }, clarity, stops))
    }
}
impl Emulator {
    pub fn targets(&self, a: &Input, step: usize, clarity: &[Rgb]) -> Result<Vec<Rgb>, String> {
        if step > 40 {
            return Err("invalid reverse v5 clarity step".into());
        }
        let count = if a[0] == 0. { 5 } else { 4 };
        self.context
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let mut row = [0.; 3];
                for (j, n) in self.nets[..count].iter().enumerate() {
                    let out = if j < 3 {
                        n.stages(a, b)
                    } else {
                        n.corrected(a, b, j == 3)
                    };
                    for k in 0..3 {
                        row[k] += out[k]
                    }
                }
                for (k, v) in row.iter_mut().enumerate() {
                    *v = clip(*v / count as f64 - clarity[step * self.x.len() + i][k]);
                    if !v.is_finite() {
                        return Err("nonfinite reverse v5 prediction".into());
                    }
                }
                Ok(row)
            })
            .collect()
    }
}

fn dense(x: &[f64], w: &[f64], bias: &[f64], dst: &mut [f64]) {
    for (i, (val, weights)) in dst.iter_mut().zip(w.chunks_exact(x.len())).enumerate() {
        let mut sum = bias.get(i).copied().unwrap_or(0.);
        for (u, v) in x.iter().zip(weights) {
            sum += u * v
        }
        *val = if bias.is_empty() {
            sum
        } else {
            sum / (1. + (-sum).exp())
        };
    }
}
struct Signals {
    data: [f64; 56],
    n: usize,
}
impl Signals {
    fn add(&mut self, k: f64, v: &[f64]) {
        for a in v {
            self.data[self.n] = k * a;
            self.n += 1
        }
    }
    fn eval(&mut self, l: &Mlp) -> [f64; 5] {
        let (mut a, mut b, mut out) = ([0.; 48], [0.; 48], [0.; 5]);
        let x = &self.data[..self.n];
        debug_assert_eq!(x.len() * l.b.len(), l.w.len());
        dense(x, &l.w, &l.b, &mut a[..l.b.len()]);
        dense(&a[..l.b.len()], &l.u, &l.c, &mut b[..l.c.len()]);
        dense(&b[..l.c.len()], &l.v, &[], &mut out[..l.out]);
        self.n = 0;
        out
    }
    fn geo(&mut self, b: &[f64; 22], c: Rgb) {
        self.add(1., &[b[0] - 0.45, b[1] - 0.45, b[2] - 0.45]);
        self.add(4., &c);
        self.add(1., &[4. * (dot(c, c) / 3. + 1e-6).sqrt(), b[9]])
    }
    fn spatial(&mut self, b: &[f64; 22]) {
        self.add(4., &b[3..9]);
        self.add(4., &[b[10], b[12], b[14]]);
        self.add(1., &[b[11], b[13], b[15]]);
        self.add(4., &b[16..20])
    }
    fn white(&mut self, a: &Input, b: &[f64; 22]) {
        self.add(
            1.,
            &[a[0], a[1], a[2], 4. * a[0] * b[20], 4. * a[0] * b[21]],
        )
    }
    fn primary(&mut self, a: &Input, c: Rgb) {
        for j in 0..6 {
            self.add(12., &[c[j % 3] * a[3 + j]])
        }
    }
    fn splits(&mut self, a: &Input) {
        self.add(1., &[a[22] - 0.25, a[23] - 0.5, a[24] - 0.75])
    }
    fn diff(&mut self, k: f64, x: Rgb, y: Rgb) {
        self.add(k, &[x[0] - y[0], x[1] - y[1], x[2] - y[2]])
    }
}
fn clip(x: f64) -> f64 {
    x.clamp(0., 1.)
}
fn lut(a: &Input, i: usize, x: f64) -> f64 {
    let q = clip(x) * 256.;
    let j = (q as usize).min(255);
    let k = 74 + 257 * i + j;
    a[k] + (q - j as f64) * (a[k + 1] - a[k])
}
fn mean3(x: Rgb) -> f64 {
    (x[0] + x[1] + x[2]) / 3.
}
fn center3(x: Rgb, y: f64) -> Rgb {
    x.map(|v| v - y)
}
fn opponent(x: Rgb) -> Rgb {
    [x[2] - x[1], x[0] - x[2], x[1] - x[0]]
}
fn wide(u: Rgb) -> Rgb {
    let u = u.map(|x| {
        if x < 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    });
    [
        0.529345 * u[0] + 0.330072 * u[1] + 0.140583 * u[2],
        0.098374 * u[0] + 0.873462 * u[1] + 0.028164 * u[2],
        0.016883 * u[0] + 0.117672 * u[1] + 0.865445 * u[2],
    ]
}
fn zones(a: &Input, z: f64, blend: f64) -> Rgb {
    let z = clip(z);
    let w = [(1. - z) * (1. - z), 4. * z * (1. - z), z * z];
    from_fn(|j| {
        w.iter()
            .enumerate()
            .map(|(i, v)| a[25 + 3 * i + j] * v * (1. + 0.5 * blend * (2. * v - 1.)))
            .sum()
    })
}
fn sector(
    a: &Input,
    q: Rgb,
    movement: &[f64],
    strength: f64,
    angle_scale: f64,
    width_scale: f64,
    eps: f64,
) -> (Rgb, f64) {
    let x = 2. * q[0] - q[1] - q[2];
    let y = if eps == 0.001 { 1.73205 } else { 1.7320508 } * (q[1] - q[2]);
    let length = (x * x + y * y + eps).sqrt();
    let mut weights = [0.; 8];
    let mut peak = f64::NEG_INFINITY;
    for (j, d) in [0., 30., 60., 120., 180., 240., 285., 325.]
        .into_iter()
        .enumerate()
    {
        let mut angle = d * PI / 180.;
        let mut scale = strength;
        if !movement.is_empty() {
            angle += angle_scale * movement[j];
            scale = (strength + width_scale * movement[j + 8]).exp()
        }
        let (s, c) = angle.sin_cos();
        weights[j] = ((x * c + y * s) / length - 1.) * scale;
        peak = peak.max(weights[j])
    }
    let weights = weights.map(|w| (w - peak).exp());
    let sum = weights.iter().sum::<f64>();
    (
        from_fn(|k| {
            weights
                .iter()
                .enumerate()
                .map(|(j, v)| v * a[34 + 8 * k + j])
                .sum::<f64>()
                / sum
        }),
        weights[1] / sum,
    )
}
fn polar(v: Rgb, k: f64) -> Rgb {
    [
        v[0] + v[2],
        -0.5 * v[0] + k * v[1] + v[2],
        -0.5 * v[0] - k * v[1] + v[2],
    ]
}
fn luma(x: Rgb) -> f64 {
    0.288 * x[0] + 0.712 * x[1]
}
fn encode_wide(x: Rgb) -> Rgb {
    let x = x.map(|v| clip(v).powf(2.2));
    let v = [
        2.0340786593719242 * x[0] - 0.727332072732633 * x[1] - 0.3067465866392912 * x[2],
        -0.22881258703238244 * x[0] + 1.2317281169182948 * x[1] - 0.002915529885912368 * x[2],
        -0.008569597449753233 * x[0] - 0.1532857242113185 * x[1] + 1.1618553216610716 * x[2],
    ];
    v.map(|t| {
        clip(if t < 0.0031308 {
            12.92 * t
        } else {
            1.055 * t.powf(1. / 2.4) - 0.055
        })
    })
}

impl Network {
    // Three independently fitted networks share this sequence of stages.
    fn stages(&self, a: &Input, b: &[f64; 22]) -> Rgb {
        let mut s = Signals {
            data: [0.; 56],
            n: 0,
        };
        let u = [b[0], b[1], b[2]];
        let y = mean3(u);
        let c = center3(u, y);
        s.geo(b, c);
        s.white(a, b);
        let wb = s.eval(&self.layers[0]);
        s.geo(b, c);
        s.add(2.0, &a[3..9]);
        s.primary(a, c);
        s.add(1.0, &[a[64]]);
        s.add(1.0, &a[67..73]);
        let cal = s.eval(&self.layers[1]);
        s.geo(b, c);
        s.add(1.0, &a[9..22]);
        s.splits(a);
        s.white(a, b);
        s.add(1.0, &[a[62], a[63]]);
        s.add(1.0, &a[67..73]);
        let ty = s.eval(&self.layers[2]);
        s.geo(b, c);
        s.spatial(b);
        s.add(1.0, &[a[11], a[12]]);
        s.add(3.0, &a[15..18]);
        s.add(1.0, &ty[..4]);
        s.add(1.0, &[a[73]]);
        let detail = s.eval(&self.layers[3]);
        let dy = 4.0
            * y
            * (1.0 - y)
            * (0.18 * a[9] + 0.3 * a[10] * (y - 0.5) + 0.14 * (a[11] * y + a[12] * (1.0 - y)))
            + 0.08 * a[13] * y * y
            + 0.08 * a[14] * (1.0 - y) * (1.0 - y)
            + 0.09 * ty[0]
            + 0.046 * detail[0];
        let mut paper = wide(u);
        let spacing = 0.045 + 0.15 * b[8];
        let mut x = [0.; 3];
        let mut pred = [0.; 3];
        let mut mc = [0.; 3];
        let mut rc = [0.; 3];
        let mut mn = [0.; 3];
        let mut rn = [0.; 3];
        let mut slope = [0.; 3];
        let mut axis = [0.; 3];
        for j in 0..3 {
            let offset = 0.055 * cal[j] + 0.11 * wb[j] * a[0];
            x[j] = u[j] + offset;
            pred[j] = clip(x[j] + dy + (0.31 * ty[1] + 0.12 * detail[1]) * c[j]);
            paper[j] = f64::sqrt(f64::max(1e-6, paper[j]));
            axis[j] = clip(paper[j] + dy + 0.065 * ty[2] + 0.09 * ty[3] * c[j] + offset);
            mc[j] = lut(a, 0, axis[j]);
            rc[j] = lut(a, j + 1, axis[j] + 0.62 * mc[j]);
            slope[j] = lut(a, j + 1, axis[j] + spacing) - lut(a, j + 1, axis[j] - spacing);
            mn[j] = lut(a, 0, paper[j]);
            rn[j] = lut(a, j + 1, paper[j]);
        }
        s.geo(b, c);
        s.add(9.0, &mc);
        s.add(14.0, &rc);
        s.add(9.0, &mn);
        s.add(14.0, &rn);
        s.add(12.0, &slope);
        s.diff(5.0, axis, paper);
        s.add(1.0, &[a[71], a[72]]);
        s.add(1.0, &ty[..3]);
        let point = s.eval(&self.layers[4]);
        let mut mix = [0.; 3];
        for j in 0..3 {
            pred[j] += 0.85 * mc[j] + mean3(rc) + 0.94 * (rc[j] - mean3(rc)) + 0.06 * point[j];
            mix[j] = pred[j] * 0.66 + x[j] * 0.34;
        }
        let (h0, _) = sector(a, u, &self.movement, 2.6, 0.24, 0.65, 0.0003);
        let (h1, _) = sector(a, mix, &self.movement, 2.6, 0.24, 0.65, 0.0003);
        let (h2, _) = sector(a, paper, &self.movement, 2.6, 0.24, 0.65, 0.0003);
        s.geo(b, c);
        s.add(3.0, &h0);
        s.add(3.0, &h1);
        s.add(3.0, &h2);
        s.add(4.0, &[a[58], a[59], a[17], a[15]]);
        s.diff(6.0, pred, u);
        let dh = s.eval(&self.layers[5]);
        let chrom = center3(pred, mean3(pred));
        let plane = opponent(chrom);
        let mut adjusted = [0.; 3];
        for j in 0..3 {
            let delta = chrom[j] * (a[58] + 0.5 * a[59] + 0.58 * h1[1])
                + 0.45 * 0.577350269 * plane[j] * h1[0]
                + 0.049 * dh[j];
            adjusted[j] = (pred[j] + delta) * (1.0 - a[65]) + a[65] * mean3(pred);
        }
        let cast = zones(a, mean3(adjusted) + 0.32 * a[60], a[61] - 0.5);
        let tint = zones(a, y + 0.32 * a[60], a[61] - 0.5);
        s.geo(b, c);
        s.add(10.0, &cast);
        s.add(10.0, &tint);
        s.add(5.0, &[a[25], a[28], a[31]]);
        s.add(1.0, &[a[60], a[61], a[71]]);
        s.diff(5.0, adjusted, u);
        let dg = s.eval(&self.layers[6]);
        s.geo(b, c);
        s.diff(7.0, x, u);
        s.diff(5.0, pred, u);
        s.diff(5.0, adjusted, u);
        s.add(12.0, &rc);
        s.add(8.0, &mc);
        s.add(9.0, &slope);
        s.add(1.0, &dh[..3]);
        s.add(1.0, &dg[..3]);
        s.add(1.0, &detail[..3]);
        s.add(1.0, &ty[..3]);
        s.add(9.0, &cast);
        s.add(3.0, &h1);
        s.add(1.0, &[a[66], a[65]]);
        let out = s.eval(&self.layers[7]);
        let grade = polar(cast, 0.866);
        for j in 0..3 {
            adjusted[j] = clip(adjusted[j] + 0.18 * grade[j] + 0.04 * dg[j] + 0.047 * out[j]);
        }
        adjusted
    }

    // The hybrid and legacy members each add their own learned correction
    // to a common parametric transform. Only the hybrid sees as-shot gains.
    fn corrected(&self, a: &Input, b: &[f64; 22], hybrid: bool) -> Rgb {
        let mut s = Signals {
            data: [0.; 56],
            n: 0,
        };
        let u = [b[0], b[1], b[2]];
        let y = mean3(u);
        let c = center3(u, y);
        let mut offset = [0.; 3];
        let mut fixed = u;
        if hybrid {
            s.white(a, b);
            s.geo(b, c);
            let adapt = s.eval(&self.layers[0]);
            for j in 0..3 {
                offset[j] = 0.11 * a[0] * adapt[j];
                fixed[j] = clip(u[j] + offset[j]);
            }
            s.geo(b, c);
            s.spatial(b);
            s.white(a, b);
            s.add(1.0, &a[9..22]);
            s.splits(a);
            s.add(1.0, &[a[62], a[63]]);
            s.add(1.0, &a[67..71]);
            s.add(
                6.0,
                &[
                    a[11] * b[4],
                    a[12] * b[5],
                    a[15] * b[5],
                    a[16] * b[6],
                    a[17] * b[7],
                ],
            );
        } else {
            s.diff(2.0, u, [0.45, 0.45, 0.45]);
            s.add(5.0, &b[3..9]);
            s.add(1.0, &[b[9]]);
            s.add(1.0, &a[..3]);
            s.add(1.0, &a[9..22]);
            s.splits(a);
            s.add(1.0, &[a[62], a[63]]);
        }
        let mut direct = self.relative(a, b, fixed);
        let start = self.layers.len() - 3;
        let ts = s.eval(&self.layers[start]);
        let paper = wide(u);
        let spacing = 0.025 + 0.2 * b[8];
        let mut mc = [0.; 3];
        let mut cc = [0.; 3];
        let mut slope = [0.; 3];
        for j in 0..3 {
            let tc = clip(
                f64::sqrt(f64::max(1e-6, paper[j]))
                    + 0.10 * ts[0]
                    + 0.10 * ts[1] * c[j]
                    + offset[j],
            );
            mc[j] = lut(a, 0, tc);
            cc[j] = lut(a, j + 1, tc + 0.5 * mc[j]);
            slope[j] = lut(a, j + 1, tc + spacing) - lut(a, j + 1, tc - spacing);
        }
        let (h0, tint);
        let mut h1 = [0.; 3];
        if hybrid {
            (h0, _) = sector(a, c, &[], 11.0, 0.0, 0.0, 0.0003);
            (h1, _) = sector(a, direct, &[], 17.0, 0.0, 0.0, 0.0003);
            tint = zones(a, y + 0.05 * ts[2] + 0.32 * a[60], a[61] - 0.5);
            s.geo(b, c);
        } else {
            (h0, _) = sector(a, c, &[], 11.0, 0.0, 0.0, 0.001);
            tint = zones(a, y + 0.3 * a[60], 0.0);
            s.diff(2.0, u, [0.45, 0.45, 0.45]);
            s.add(6.0, &c);
        }
        s.add(15.0, &cc);
        s.add(2.0, &a[3..9]);
        s.add(3.0, &h0);
        if hybrid {
            s.add(3.0, &h1);
        }
        s.add(10.0, &tint);
        s.add(4.0, &[a[58], a[59]]);
        s.add(1.0, &[a[60], a[61], a[64]]);
        s.add(4.0, &a[25..34]);
        s.add(1.0, &[a[65]]);
        if hybrid {
            s.primary(a, c);
            s.add(1.0, &a[67..73]);
        }
        let chroma = s.eval(&self.layers[start + 1]);
        let mut gain = 0.055;
        if hybrid {
            gain = 0.05;
            s.geo(b, c);
            s.diff(6.0, direct, u);
            s.add(9.0, &mc);
            s.add(12.0, &cc);
            s.add(9.0, &slope);
            s.add(1.0, &chroma[..3]);
            s.add(1.0, &ts);
            s.add(2.0, &h0);
            s.add(2.0, &h1);
            s.add(10.0, &tint);
            s.add(5.0, &offset);
            s.add(1.0, &a[15..18]);
        } else {
            s.diff(1.0, u, [0.5, 0.5, 0.5]);
            s.add(5.0, &c);
            s.diff(6.0, direct, u);
            s.add(9.0, &mc);
            s.add(12.0, &cc);
            s.add(1.0, &chroma[..3]);
            s.add(1.0, &ts[..4]);
            s.add(1.0, &h0);
        }
        let late = s.eval(&self.layers[start + 2]);
        for j in 0..3 {
            direct[j] = clip(direct[j] + gain * late[j] + 0.036 * chroma[j] + 0.05 * ts[2]);
        }
        direct
    }
    // Calibrated primaries, tone and spatial response, point curves, HSL,
    // grading and vignette in a wide-gamut working space.
    fn relative(&self, a: &Input, b: &[f64; 22], u: Rgb) -> Rgb {
        let p = &self.p;
        let linear = wide(u);
        let mut source = [0.; 3];
        let mut x = [0.; 3];
        for j in 0..3 {
            let mut wb = 0.;
            let mut primary = 0.;
            for k in 0..3 {
                wb += a[k] * self.wb[3 * k + j];
                for i in 0..6 {
                    primary +=
                        (linear[k] - mean3(linear)) * a[3 + i] * self.primary[9 * i + 3 * k + j];
                }
            }
            source[j] = f64::powf(f64::max(1e-6, linear[j]), 1.0 / 2.2);
            x[j] = f64::powf(
                f64::max(1e-6, linear[j] * f64::exp(0.2 * wb) + 0.28 * primary),
                1.0 / 2.2,
            );
        }
        let mut y = luma(x);
        let mut c = center3(x, y);
        let z = y - 0.5;
        let mid = 4.0 * y * (1.0 - y);
        let mut spread = f64::sqrt(dot(c, c) / 3.0 + 1e-5);
        let hl = f64::max(0., y - 0.65);
        let sh = f64::max(0., 0.3 - y);
        let basis = [
            1.0,
            2.0 * z,
            mid,
            4.0 * z * mid,
            sh * 3.0,
            hl * 3.0,
            sh * sh * 10.0,
            hl * hl * 10.0,
            spread * 4.0,
            b[3] * 5.,
            b[4] * 5.,
            b[5] * 5.,
            b[6] * 5.,
            b[7] * 5.,
            b[8] * 5.,
            f64::abs(b[6]) * 4.,
            b[7] * z * 8.,
            f64::tanh(b[6] * 9.),
            f64::tanh(b[4] * 15.),
        ];
        let mut adjust = 0.;
        for j in 0..19 {
            for i in 0..9 {
                let v = a[9 + i];
                adjust += basis[j]
                    * v
                    * (self.response[i * 19 + j]
                        + f64::abs(v) * 0.6 * self.response[(i + 9) * 19 + j]);
            }
        }
        let delta = (0.20 * a[9] + 0.33 * a[10] * z + 0.17 * (a[11] * y + a[12] * (1.0 - y))) * mid
            + 0.13 * a[13] * y * y
            + 0.09 * a[14] * (1.0 - y) * (1.0 - y)
            + 0.5 * a[15] * b[5]
            + 0.056 * adjust;
        let mut out = clip(y + delta);
        let mut split = [0.0, a[22], a[23], a[24], 1.];
        for (i, value) in split.iter_mut().enumerate() {
            *value += 0.12 * p[0] * (*value - 0.25 * i as f64);
        }
        let mut change = 0.;
        for i in 0..4 {
            let center = (split[i + 1] + split[i]) * 0.5 + 0.04 * self.para[3 * i];
            let width =
                (0.114 + 0.38 * (split[i + 1] - split[i])) * f64::exp(0.25 * self.para[3 * i + 1]);
            let dist = (out - center) / f64::max(0.05, width);
            change += f64::exp(-dist * dist) * a[18 + i] * (0.115 + 0.07 * self.para[3 * i + 2]);
        }
        out = clip(out + change * 4.0 * out * (1.0 - out));
        let mut ampl = 0.;
        let shape = [1.0, z * 2.0, mid, spread * 4.0];
        let controls = [
            a[9], a[10], a[11], a[12], a[13], a[14], a[15], a[16], a[17], a[0], a[1], a[2],
        ];
        for j in 0..4 {
            for k in 0..12 {
                ampl += controls[k] * self.clr[4 * k + j] * shape[j] * 0.21;
            }
        }
        let mut master = [0.; 3];
        let mut channel = [0.; 3];
        for j in 0..3 {
            x[j] = out + c[j] * (1.0 + ampl + 0.62 * (out - y) / (y + 0.12));
            let pos = x[j] + 0.045 * p[1] * 4.0 * x[j] * (1.0 - x[j]) + 0.15 * p[2] * (out - y);
            master[j] = lut(a, 0, pos);
            channel[j] = lut(a, j + 1, pos + (0.65 + 0.45 * p[5]) * master[j]);
        }
        let m0 = luma(master);
        let shift = center3(channel, mean3(channel));
        let twist = opponent(shift);
        let mut hue = [0.; 3];
        for j in 0..3 {
            x[j] += (1.0 + 0.15 * p[3]) * m0 + (0.8 + 0.32 * p[4]) * (master[j] - m0);
            x[j] += mean3(channel) * (1.0 + 0.25 * p[6])
                + shift[j] * (1.0 + 0.32 * p[7] + 0.19 * p[8] * z)
                + twist[j] * 0.577350269 * 0.15 * p[9]
                + 0.22 * p[10] * (shift[j] - luma(shift));
            hue[j] = source[j] + (0.32 + 0.2 * p[11]) * (x[j] - source[j]);
        }
        let (band, orange) = sector(a, hue, &self.movement, 2.5, 0.14, 0.44, 0.0003);
        y = luma(x);
        c = center3(x, y);
        spread = f64::sqrt(dot(c, c) / 3.0 + 1e-6);
        let vib = (1.0 - 3.5 * spread).clamp(0.08, 1.) * (0.98 - 0.42 * orange);
        let boost = (1.0 + 0.35 * p[12]) * a[58]
            + (0.82 + 0.4 * p[13]) * a[59] * vib
            + (0.8 + 0.4 * p[14]) * band[1]
            + 0.28 * p[15] * f64::abs(band[1]) * band[1]
            + 0.3 * p[16] * a[17]
            + 0.25 * p[17] * a[15];
        let turn = opponent(c);
        for j in 0..3 {
            x[j] = y
                + c[j] * (1.0 + boost)
                + (turn[j] - luma(turn)) * 0.577350269 * band[0] * (0.57 + 0.4 * p[18])
                + band[2] * spread * (0.96 + 0.48 * p[19])
                + 0.2 * p[20] * band[2] * c[j];
        }
        let mono = mean3(x);
        for value in &mut x {
            *value += a[65] * (mono - *value);
        }
        y = luma(x);
        let v = clip(y - a[60] * (0.22 + 0.12 * p[21]));
        let zones = [(1.0 - v) * (1.0 - v), 4.0 * v * (1.0 - v), v * v];
        let env = 4.0 * y * (1.0 - y);
        let mut cast = [0.; 3];
        for i in 0..3 {
            let scale = 1.0
                + 0.6
                    * (self.grading[4 * i]
                        + (y - 0.5) * self.grading[4 * i + 1]
                        + (a[61] - 0.5) * self.grading[4 * i + 2]
                        + env * self.grading[4 * i + 3]);
            for j in 0..3 {
                cast[j] += zones[i] * scale * a[25 + 3 * i + j];
            }
        }
        let mut grade = polar(cast, 0.8660254);
        let r = b[9];
        let vr = [r, r * r, r * r * r, r * y, r * r * y];
        let mut vig = 0.19 * (a[62] + a[63]) * r * r * y + a[66] * 0.015 * p[23] * (0.5 - y);
        for i in 0..5 {
            vig += vr[i] * (a[62] * self.vig[i] + a[63] * self.vig[i + 5]) * 0.19;
        }
        for j in 0..3 {
            for i in 0..3 {
                grade[j] += 0.38 * cast[i] * self.grade[3 * i + j];
            }
            x[j] += grade[j] * (0.13 + 0.12 * env + 0.035 * p[22]) + vig;
        }
        encode_wide(x)
    }
}
