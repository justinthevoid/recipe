use super::{
    patch::{Corner, Hue},
    *,
};
use crate::lut::go_math::{cos, sin};

/// Display brightness made of 257 even levels.
pub(crate) type Tone = [f64; 257];

/// A set of prepared Flexible Color settings.
pub(crate) struct Look {
    pub(super) turned: bool,
    pub(super) graded: bool,
    pub(super) saturated: bool,
    pub(super) toned: bool,
    pub(super) knots: [[f64; HUES]; 3], // turn, strength and light round the inner hues
    pub(super) grade: Grading,
    pub(super) strength: [f64; 17], // what Saturation adds to strength, by strength
    pub(super) light: f64,          // and to a color's own light
    pub(super) contrast: f64,
    pub(super) tone: Tone,
}

// The zones are highlights, midtones, shadows, as in the fitted numbers.
#[derive(Default, PartialEq)]
pub(super) struct Grading {
    light: Rgb,
    adds: [Rgb; 3],
    width: f64,
    moved: f64,
}

/// A corner after color grading.
#[derive(Default)]
pub(super) struct Graded {
    pub light: f64,
    pub hue: Hue,
}

/// A color before Saturation: its light, its own light, which Saturation
/// scales, and its two color differences.
#[derive(Clone, Copy, Default)]
pub(super) struct Blended {
    light: f64,
    own: f64,
    cb: f64,
    cr: f64,
}

fn amount(v: i64) -> (f64, usize) {
    (v.unsigned_abs() as f64 / 100., usize::from(v >= 0))
}

impl Look {
    /// Stored samples replace the tone sliders.
    pub(crate) fn new(r: &UniversalRecipe, samples: Option<&[u16; 257]>) -> Result<Self, String> {
        if let Some(samples) = samples {
            return Self::with_tone(r, &Self::stored_tone(samples)?);
        }
        let mut l = Self::colors(r)?;
        l.contrast = r.contrast as f64 / 100.;
        l.sliders(r);
        Ok(l)
    }

    /// Combine color settings with a stored tone made before.
    pub(crate) fn with_tone(r: &UniversalRecipe, tone: &Tone) -> Result<Self, String> {
        let mut l = Self::colors(r)?;
        l.toned = true;
        l.tone = *tone;
        Ok(l)
    }

    /// Read the 257 values that a camera uses for a custom curve.
    pub(crate) fn stored_tone(samples: &[u16; 257]) -> Result<Tone, String> {
        if samples.iter().any(|&w| w > 32768) {
            return Err("v5 stored curve exceeds 32768".into());
        }
        if samples.iter().all(|&w| w == 0) {
            return Err("v5 stored curve is empty".into());
        }
        Ok(samples.map(|w| (f64::from(w) / 32767.).min(1.)))
    }

    pub(crate) fn active(&self) -> bool {
        self.turned || self.graded || self.saturated || self.toned || self.contrast != 0.
    }

    fn sliders(&mut self, r: &UniversalRecipe) {
        let n = &FITTED.tone;
        self.tone = from_fn(|i| i as f64 / 256.);
        for (value, adds) in [
            (r.highlights, &n.highlights),
            (r.shadows, &n.shadows),
            (r.whites, &n.whites),
            (r.blacks, &n.blacks),
        ] {
            if value == 0 {
                continue;
            }
            self.toned = true;
            let (much, side) = amount(value);
            for (i, v) in self.tone.iter_mut().enumerate() {
                *v += much * read(&adds[side], i as f64 / 4.);
            }
        }
        self.tone = self.tone.map(clip);
    }

    fn colors(r: &UniversalRecipe) -> Result<Self, String> {
        let n = &FITTED;
        let mut l = Self {
            turned: false,
            graded: false,
            saturated: r.saturation != 0,
            toned: false,
            knots: [[0.; HUES]; 3],
            grade: Grading::default(),
            strength: [0.; 17],
            light: 0.,
            contrast: 0.,
            tone: [0.; 257],
        };
        if let Some(g) = r.color_grading {
            g.validate_for_lut()?;
            for (z, zone) in [g.highlights, g.midtone, g.shadows].iter().enumerate() {
                l.grade.light[z] = zone.brightness as f64 / 100.;
                if zone.chroma != 0 {
                    let hue = zone.hue as f64 / 180. * std::f64::consts::PI;
                    l.grade.adds[z] =
                        from_fn(|k| zone.chroma as f64 / 100. * around(&n.grades.hues[k], hue));
                }
            }
            if l.grade != Grading::default() {
                l.graded = true;
                l.grade.width =
                    n.grades.width[0] + n.grades.width[1] * (g.blending as f64 / 100. - 0.5);
                l.grade.moved = n.grades.balance * g.balance as f64 / 100.;
            }
        }
        for (c, a) in r.colors().iter().enumerate() {
            for (k, value) in [a.hue, a.saturation, a.luminance].into_iter().enumerate() {
                if value == 0 {
                    continue;
                }
                l.turned = true;
                let (much, side) = amount(value);
                let curves = &n.blender[(c * 3 + k) * 2 + side];
                for (knots, curve) in l.knots.iter_mut().zip(curves) {
                    for (knot, &v) in knots.iter_mut().zip(curve) {
                        *knot += much / 1000. * f64::from(v);
                    }
                }
            }
        }
        if l.saturated {
            let s = r.saturation;
            let at = (s + 100) as f64 / 20.;
            let i = (at as usize).min(9);
            let [low, high] = [i, i + 1].map(|i| &n.saturation.strengths[i]);
            l.strength = from_fn(|k| lerp(low[k], high[k], at - i as f64));
            let part = s as f64 / 100.;
            let p = n.saturation.light[amount(s).1];
            l.light = part * p[0] + part * part * p[1];
        }
        Ok(l)
    }

    pub(super) fn corner(&self, c: &Corner) -> Graded {
        let n = &FITTED;
        let x = c.channels;
        let x = from_fn(|k| x[k] + self.grade.at(k, x[k]));
        let y = luma(x);
        let (u, v) = ((x[2] - y) / 1.772, (x[0] - y) / 1.402);
        Graded {
            light: y + n.lean[0] * u + n.lean[1] * v,
            hue: Hue::new(u, v),
        }
    }

    pub(super) fn blend(&self, p: &Patch) -> Blended {
        if self.graded {
            return self.mix(p, &from_fn(|i| self.corner(&p.corners[i])));
        }
        if !self.turned {
            return Blended {
                light: p.light,
                own: p.own,
                cb: p.cb,
                cr: p.cr,
            };
        }
        let mut b = Blended {
            light: p.light,
            own: p.rest_own,
            cb: p.rest_cb,
            cr: p.rest_cr,
        };
        for q in &p.corners {
            b.add(self, q.weight, 0., &q.hue);
        }
        b
    }

    /// Mix corners that color grading has changed.
    pub(super) fn mix(&self, p: &Patch, corners: &[Graded; 4]) -> Blended {
        let mut b = Blended {
            light: p.rest_light,
            own: 0.,
            cb: p.rest_cb,
            cr: p.rest_cr,
        };
        for (q, g) in p.corners.iter().zip(corners) {
            b.add(self, q.weight, g.light, &g.hue);
        }
        b
    }

    pub(super) fn finish(&self, b: &Blended) -> Rgb {
        let n = &FITTED;
        let strong = (b.cb * b.cb + b.cr * b.cr).sqrt().max(1e-9);
        let mut much = read(&n.inner.strong, strong / n.inner.strongest * 24.) / strong;
        if self.saturated {
            let most = n.saturation.strongest;
            much *= 1. + read(&self.strength, strong.min(most) / most * 16.);
        }
        much = much.max(0.);
        let light = clip(read(
            &n.inner.light,
            (b.light + (1. + self.light) * b.own) / n.inner.lightest * 32.,
        ));
        let cb = (b.cb * much).clamp(-0.5, 0.5);
        let cr = (b.cr * much).clamp(-0.5, 0.5);
        let mut out = [light + 1.402 * cr, 0., light + 1.772 * cb];
        out[1] = (light - 0.299 * out[0] - 0.114 * out[2]) / 0.587;
        let mut add = 0.;
        if self.contrast != 0. {
            let (c, s) = (out.map(clip), n.contrast.shares);
            let seen = s[0] * c[0] + s[1] * c[1] + s[2] * c[2] + s[3] * c[0].max(c[1]).max(c[2]);
            add = self.contrast * read(&n.contrast.adds, clip(seen) * 32.);
        }
        if self.toned {
            let y = clip(luma(out) + add);
            add += read(&self.tone, y * 256.) - y;
        }
        out.map(|v| clip(v + add))
    }

    /// The display color that the look makes of a patch.
    pub(crate) fn at(&self, p: &Patch) -> Rgb {
        self.finish(&self.blend(p))
    }
}

impl Grading {
    /// What grading adds to one inner channel at a level.
    fn at(&self, k: usize, level: f64) -> f64 {
        let n = &FITTED.grades;
        let level = clip(level);
        let x = level + self.moved;
        let part = |v: f64| clip(v / self.width + 1.);
        let shares = [
            part(x - n.edges[3]),
            part(x - n.edges[1]).min(part(n.edges[2] - x)),
            part(n.edges[0] - x),
        ];
        let (mut light, mut color) = (0., 0.);
        for (i, s) in shares.into_iter().enumerate() {
            let side = usize::from(self.light[i] >= 0.);
            light += s * self.light[i] * read(&n.light[side], level * 16.);
            color += s * self.adds[i][k];
        }
        light + read(&n.strong, level * 16.) * color
    }
}

impl Blended {
    fn add(&mut self, l: &Look, weight: f64, light: f64, h: &Hue) {
        let Hue {
            mut cos,
            mut sin,
            mut more,
            mut own,
            ..
        } = *h;
        if l.turned {
            let at = |k: usize| mixed(&l.knots[k], h.knot, &h.weights);
            let turn = at(0);
            let (s, c) = (self::sin(turn), self::cos(turn));
            more *= (1. + at(1)).max(0.);
            own += h.strong * at(2);
            (cos, sin) = (cos * c - sin * s, sin * c + cos * s);
        }
        self.light += weight * light;
        self.own += weight * own;
        self.cb += weight * (more * cos);
        self.cr += weight * (more * sin);
    }
}
