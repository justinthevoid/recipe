use super::super::{go_math::pow, power::Power};
use std::sync::LazyLock;
static GRADE: LazyLock<Power> = LazyLock::new(|| Power::new(super::REFERENCE.grade[7]));
static INVERSE: LazyLock<Power> = LazyLock::new(|| Power::new(1. / super::REFERENCE.grade[7]));
use super::{Local, Model, Rgb, Settings, at, clip, dot, from_fn, lerp, luma, mix, sq};
use std::f64::consts::PI;

#[derive(Clone, Copy)]
struct Profile {
    i: usize,
    t: f64,
}
impl Profile {
    fn new(x: f64) -> Self {
        let z = clip(x) * 8.;
        let i = (z as usize).min(7);
        Self { i, t: z - i as f64 }
    }
    fn sample<const L: usize>(self, row: &[[f64; L]; 9]) -> [f64; L] {
        mix(row[self.i], row[self.i + 1], self.t)
    }
}
struct Sector {
    i: usize,
    j: usize,
    t: f64,
}
impl Sector {
    fn ring(z: f64) -> Self {
        let n = z.floor();
        let i = (n as i32 & 31) as usize;
        Self {
            i,
            j: (i + 1) & 31,
            t: z - n,
        }
    }
    fn sample(&self, row: &[Rgb; 32]) -> Rgb {
        mix(row[self.i], row[self.j], self.t)
    }
    // Sixteen-row coefficients repeat on pairs of adjacent knots.
    fn half<const L: usize>(&self, row: &[[f64; L]; 16]) -> [f64; L] {
        mix(row[self.i / 2], row[self.j / 2], self.t)
    }
}

struct Response {
    sector: usize,
    y: f64,
    cb: f64,
    cr: f64,
    chroma: f64,
    low: f64,
    dc: f64,
    dh: f64,
    dg: f64,
    dl: f64,
    dy: f64,
    blur: Rgb,
    blur2: Rgb,
    blended: Rgb,
}
fn rgb(y: f64, cb: f64, cr: f64) -> Rgb {
    [
        y + 1.402 * cr,
        y - (0.114 * 1.772 / 0.587) * cb - (0.299 * 1.402 / 0.587) * cr,
        y + 1.772 * cb,
    ]
}
fn sub(a: Rgb, b: Rgb) -> Rgb {
    from_fn(|i| a[i] - b[i])
}

impl Model {
    // Transform into the fit's grading primaries, apply the per-channel
    // response and invert the quadratic lookup coordinate.
    fn grade(&self, x: Rgb, s: &Settings, b: Profile) -> (Rgb, Rgb) {
        self.apply_grade::<false>(x, s, b, &self.grade_input(x, b))
    }
    fn grade_input(&self, x: Rgb, b: Profile) -> GradeInput {
        let p = self.fit;
        let [_, _, _, _, _, _, scale, power, quad, offset] = p.grade;
        let input = x.map(|v| pow(v + 0.055, power));
        let mut u = self.primaries.map(|row| dot(row, input));
        let shift = b.sample(&p.ordinate);
        let mut mask = 0;
        let mut coords = [0.; 3];
        for (k, y) in u.iter_mut().enumerate() {
            let v = pow(y.max(1e-8), 1. / power) - 0.055;
            *y = v;
            let z = clip(scale * v + quad * v * (1. - v) + offset + shift[k]) * 64.;
            coords[k] = z;
            mask |= 1u64 << (z as usize).min(63);
        }
        GradeInput { u, coords, mask }
    }
    fn apply_grade<const INVERSE_FIT: bool>(
        &self,
        x: Rgb,
        s: &Settings,
        b: Profile,
        input: &GradeInput,
    ) -> (Rgb, Rgb) {
        let p = self.fit;
        let [_, _, _, _, _, _, scale, power, quad, _] = p.grade;
        let mut u = input.u;
        let mut delta = [0.; 3];
        let mut gradient = [0.; 3];
        for (k, &z) in input.coords.iter().enumerate() {
            let i = (z as usize).min(63);
            let t = z - i as f64;
            delta[k] = lerp(s.grade[i][k], s.grade[i + 1][k], t);
            gradient[k] = lerp(s.gradient[i][k], s.gradient[i + 1][k], t);
        }
        let push = b.sample(&p.push);
        for (k, v) in u.iter_mut().enumerate() {
            let d = delta[k] * (1. + push[k])
                + delta[0] * p.cross[0][k]
                + delta[1] * p.cross[1][k]
                + delta[2] * p.cross[2][k];
            let slope = scale + quad * (1. - 2. * *v);
            let corrected =
                *v + 2. * d / (slope + (slope * slope - 4. * quad * d).max(0.01).sqrt());
            let y = (corrected + 0.055).max(0.);
            *v = if INVERSE_FIT {
                GRADE.at(y)
            } else {
                pow(y, power)
            };
        }
        let mut g = self.inverse.map(|row| {
            let y = dot(row, u).max(1e-8);
            let z = if INVERSE_FIT {
                INVERSE.at(y)
            } else {
                pow(y, 1. / power)
            };
            clip(z - 0.055)
        });
        let e = p.extra;
        let diff = sub(g, x);
        let l = luma(diff);
        let center = luma(x) - 0.5;
        for k in 0..3 {
            g[k] = clip(
                g[k] + l * (e[0] + e[1] * center)
                    + (diff[k] - l) * (e[2] + e[3] * s.sat + e[4] * center + e[5] * l.abs()),
            );
        }
        if let Some(local) = p.local {
            let diff = sub(g, x);
            let l = luma(diff);
            let level = b.sample(&local.grade_level);
            for k in 0..3 {
                let row = mix(local.grade_mix[b.i][k], local.grade_mix[b.i + 1][k], b.t);
                let dc = diff[k] - l;
                g[k] = clip(
                    g[k] + dot(row, diff) + dc * (level[0] * l + level[1] * dc + level[2] * s.sat),
                );
            }
        }
        (g, gradient)
    }

    fn blend(&self, x: Rgb, g: Rgb, s: &Settings, mut b: Profile) -> Response {
        let p = self.fit;
        let y = luma(g);
        let cb = (g[2] - y) / 1.772;
        let cr = (g[0] - y) / 1.402;
        let c = (cb * cb + cr * cr + 1e-15).sqrt();
        let hue = cr.atan2(cb + 1e-12);
        let mut pos = (28. - hue * (16. / PI)) % 32.;
        let a = Sector::ring(pos);
        let [v, w] = mix(p.spread[a.i], p.spread[a.j], a.t);
        pos += lerp(p.sector[a.i], p.sector[a.j], a.t);
        pos += v * c * 8. + w * (y - 0.5);
        let a = Sector::ring(pos);
        let low = 1. / (1. + sq(c / 0.032));
        let mut band = a.sample(&s.bank);
        let mut near = a.sample(&s.blur);
        let mut far = a.sample(&s.blur2);
        let base = a.sample(&p.response);
        let relief = a.sample(&p.relief);
        let blur = p.blur;
        for k in 0..3 {
            band[k] += (p.softness[0] + p.softness[1] * low) * near[k];
            band[k] += (blur[0] + blur[1] * low + blur[2] * sq(low)) * far[k];
            band[k] += (blur[3] * sq(low) + blur[4] * c) * near[k];
            band[k] *= base[k] + low * relief[k];
        }
        let [mut dh, mut dg, mut dl] = band;
        let sat = s.sat;
        let f = p.sat;
        let positive = sat.max(0.);
        let negative = sat.min(0.);
        let mut dc = positive * (f[3] + f[5] * (1. - low) + f[6] * positive)
            + negative * (f[4] + f[7] * (1. - low));
        let co = a.half(&p.coupling);
        dc *= 1. + co[0];
        let mut dy = sat * (f[0] * c + f[1] * cb + f[2] * cr + co[1] * c);
        let e = p.extra;
        let mid = y - 0.5;
        dc *= 1. + e[6] * c + e[7] * mid + e[8] * sq(low) + e[9] * sq(mid);
        dy += c * sat * (e[10] * mid + e[11] * c + e[12] * low + e[13] * sat);

        let d = p.density;
        let diff = sub(g, x);
        let delta_y = luma(diff);
        let delta_c = (sq(diff[0] - delta_y) + sq(diff[1] - delta_y) + sq(diff[2] - delta_y))
            .max(1e-12)
            .sqrt();
        if p.local.is_none() {
            // The reference fit used the positive saturation coefficient as
            // the coordinate within the original brightness interval.
            b.t = f[3] - b.i as f64;
        }
        let [gain, light] = b.sample(&p.transfer);
        dc *= 1. + gain + d[0] * delta_c + d[1] * delta_y + d[2] * low * sat + d[3] * c * sat;
        dy += c * sat * (light + d[4] * delta_c + d[5] * delta_y);
        dh *= 1. + d[6] * mid;
        dl *= 1. + d[7] * mid;
        if let Some(local) = p.local {
            let gain = b.sample(&local.profile_gain);
            let axes = a.half(&local.local_axes);
            dh *= 1. + gain[0] + gain[3] * low;
            dg *= 1. + gain[1] + gain[3] * low;
            dl *= 1. + gain[2] + gain[3] * low;
            dc *= 1. + gain[4] * dc + gain[5] * low;
            let shade = a.half(&local.shade);
            // Only these residual features use the third shade term as
            // their interpolation weight in the original hue interval.
            let residual = Sector { t: shade[2], ..a };
            near = residual.sample(&s.blur);
            far = residual.sample(&s.blur2);
            (dh, dg, dl) = (
                dh * (1. + shade[0] * mid) + axes[0] * dg + axes[1] * dl,
                dg * (1. + shade[1] * mid) + axes[2] * dh + axes[3] * dl,
                dl * (1. + shade[2] * mid) + axes[4] * dh + axes[5] * dg,
            );
            let r = local.roll;
            let toe = clip(1. - g[0].min(g[1]).min(g[2]) / 0.18);
            let head = clip((g[0].max(g[1]).max(g[2]) - 0.78) / 0.22);
            dc *= 1. + r[0] * toe + r[1] * head + r[2] * toe * dc + r[3] * head * dc;
            dg *= 1. + r[4] * c + r[5] * dc + r[6] * dg + r[7] * dh.abs();
            dh *= 1. + r[8] * c;
            dl *= 1. + r[9] * c;
        }
        let q = p.interaction;
        let theta = hue + dh * (1. + q[0] * dg + q[1] * dc) + co[2] * sat;
        let rad = c * ((1. + dc) * (1. + dg) + q[2] * dg * dc + q[3] * sq(dh)).max(0.);
        let lum =
            y + dy + c * (dl * (1. + (1. + q[4]) * dc) + q[5] * dg * dc + q[6] * dh + q[7] * dg);
        let (sin, cos) = theta.sin_cos();
        Response {
            sector: a.i,
            y,
            cb,
            cr,
            chroma: c,
            low,
            dc,
            dh,
            dg,
            dl,
            dy,
            blur: near,
            blur2: far,
            blended: rgb(lum, rad * cos, rad * sin),
        }
    }

    pub(super) fn point(&self, x: Rgb, s: &Settings) -> Rgb {
        let b = Profile::new(luma(x));
        let (g, grad) = self.grade(x, s, b);
        self.finish(x, s, g, grad, &self.blend(x, g, s, b))
    }
    fn finish(&self, x: Rgb, s: &Settings, g: Rgb, grad: Rgb, r: &Response) -> Rgb {
        let p = self.fit;
        let c = r.chroma;
        let t = p.tone;
        let color = mix(r.blended, r.blended.map(clip), t[3]);
        let l = luma(color);
        let lc = if s.contrast == 0. {
            l
        } else {
            let per_channel = color.map(|v| at(s.contrast_shape, l + t[0] * (v - l)));
            let peak = at(s.contrast_shape, color[0].max(color[1]).max(color[2]));
            l + s.contrast * (t[2] * lerp(luma(per_channel), peak, t[1]) + t[5] * c)
        };
        let m = lc + at(&s.master, lc);
        let mut change = at(&s.natural, m) + t[4] * at(&s.alt, m);
        let sh = p.shoulder;
        let bend = at(&s.bend, m);
        change +=
            bend * (sh[0] + sh[1] * c + sh[2] * sq(l - 0.5)) + change * (sh[3] + sh[4] * (l - 0.5));
        change += (m - l) * (sh[5] + sh[6] * (l - 0.5));
        let mut out = from_fn(|k| {
            let v = color[k]
                + (color[k] - l) * (sh[7] * change + sh[8] * (m - l) + sh[9] * c * s.contrast);
            let mut y = v + (m - l + change + t[6] * c * change + t[7] * c * (m - l));
            if let Some(local) = p.local {
                let [a, b] = Profile::new(x[k]).sample(&local.boundary);
                y += a * (m - l + change) + b * (v - x[k]);
            }
            let q = p.knee;
            y += ((0.13 - x[k]).max(0.) * q[0] + (x[k] - 0.85).max(0.) * q[1]) * (y - x[k])
                + q[2] * (clip(y) - y);
            y += q[3] * c * (change + m - l);
            let width = (y - x[k]).abs() * q[4] + c * s.sat.abs() * q[5];
            y = 0.5 * (y + (y * y + width * width + 1e-14).sqrt());
            1. - 0.5 * ((1. - y) + (sq(1. - y) + width * width + 1e-14).sqrt())
        });
        if let Some(local) = p.local {
            let delta =
                local.residual([x, g, grad, out], r, [change, m - l, bend, at(&s.slope, m)]);
            for k in 0..3 {
                out[k] += delta[k];
            }
        }
        out.map(clip)
    }
}

impl Local {
    // Preserve all 40 feature positions and accumulate the two hidden
    // layers in input order. Light and chroma have separate activity gates.
    fn residual(
        &self,
        [x, g, grad, out]: [Rgb; 4],
        r: &Response,
        [change, shift, bend, slope]: [f64; 4],
    ) -> Rgb {
        let c = r.chroma;
        let mut features = [0.; 40];
        features[..16].copy_from_slice(&[
            r.y * 3. - 1.5,
            c * 9.,
            r.cb * 9.,
            r.cr * 9.,
            r.low,
            r.cb / (c + 0.015),
            r.cr / (c + 0.015),
            r.dc * 3.,
            r.dh * 4.,
            r.dg * 3.,
            r.dl * 3.,
            r.dy * 100.,
            change * 10.,
            shift * 10.,
            bend * 150.,
            slope * 2.,
        ]);
        let mut effort = c * (r.dc.abs() + r.dh.abs() + r.dg.abs() + r.dl.abs());
        for (k, &v) in x.iter().enumerate() {
            effort += (g[k] - v).abs();
            features[16 + k] = (g[k] - v) * 27.;
            features[19 + k] = grad[k] * 4.;
            features[22 + k] = (r.blended[k] - g[k]) * 20.;
            features[25 + k] = (clip(out[k]) - out[k]) * 16.;
            features[28 + k] = clip(1. - v / 0.16);
            features[31 + k] = clip((v - 0.80) / 0.20);
            features[34 + k] = r.blur[k] * 10.;
            features[37 + k] = r.blur2[k] * 5.;
        }
        let first = hidden(&features, &self.net0, &self.bias0);
        let second = hidden(&first, &self.net1, &self.bias1);
        let mut delta = [0.; 3];
        for (v, row) in second.iter().zip(&self.net2) {
            for k in 0..3 {
                delta[k] += v * row[k];
            }
        }
        let color = clip(16. * effort) * clip(2. * (1. + r.dg));
        let light = clip(16. * (effort + change.abs() + shift.abs()));
        rgb(delta[0] * light, delta[1] * color, delta[2] * color)
    }
}

fn hidden<const L: usize>(
    input: &[f64; L],
    weights: &[[f64; 48]; L],
    bias: &[f64; 48],
) -> [f64; 48] {
    let mut out = [0.; 48];
    for (&v, row) in input.iter().zip(weights) {
        if v == 0. {
            continue;
        }
        for k in 0..48 {
            out[k] += v * row[k];
        }
    }
    from_fn(|k| (out[k] + bias[k]).tanh())
}

// For each central trial retain the grade coordinates, graded color and
// blend. The older fit has no local residual or gradient dependency.
struct GradeInput {
    u: Rgb,
    coords: Rgb,
    mask: u64,
}
pub(crate) struct ReferencePatch {
    input: GradeInput,
    g: Rgb,
    blend: Response,
}
pub(crate) struct Variation<'a> {
    trial: &'a super::Reference,
    grade: u64,
    sectors: u32,
    tone: bool,
}

impl super::Reference {
    pub(crate) fn center(&self, x: Rgb) -> (ReferencePatch, Rgb) {
        let p = &self.model;
        let s = &self.settings;
        let b = Profile::new(luma(x));
        let input = p.grade_input(x, b);
        let (g, _) = p.apply_grade::<true>(x, s, b, &input);
        let blend = p.blend(x, g, s, b);
        let y = p.finish(x, s, g, [0.; 3], &blend);
        (ReferencePatch { input, g, blend }, y)
    }
    pub(crate) fn relative_to(&self, base: &Self, tone: bool) -> Variation<'_> {
        let s = &self.settings;
        let t = &base.settings;
        let (mut grade, mut sectors) = (0, 0);
        for i in 0..64 {
            if s.sat != t.sat || s.grade[i] != t.grade[i] || s.grade[i + 1] != t.grade[i + 1] {
                grade |= 1u64 << i
            }
        }
        for i in 0..32 {
            if s.bank[i] != t.bank[i] || s.blur[i] != t.blur[i] || s.blur2[i] != t.blur2[i] {
                sectors |= 1 << i | 1 << ((i + 31) % 32)
            }
        }
        Variation {
            trial: self,
            grade,
            sectors,
            tone,
        }
    }
}
impl Variation<'_> {
    pub(crate) fn changed(&self, x: Rgb, patch: &ReferencePatch) -> Option<Rgb> {
        let p = &self.trial.model;
        let s = &self.trial.settings;
        if patch.input.mask & self.grade != 0 {
            let b = Profile::new(luma(x));
            let (g, _) = p.apply_grade::<true>(x, s, b, &patch.input);
            return Some(p.finish(x, s, g, [0.; 3], &p.blend(x, g, s, b)));
        }
        if self.sectors & (1 << patch.blend.sector) != 0 {
            return Some(p.finish(
                x,
                s,
                patch.g,
                [0.; 3],
                &p.blend(x, patch.g, s, Profile::new(luma(x))),
            ));
        }
        self.tone
            .then(|| p.finish(x, s, patch.g, [0.; 3], &patch.blend))
    }
}
