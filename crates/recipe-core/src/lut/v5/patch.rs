use super::*;
use crate::lut::go_math::{atan2, cos, exp, sin};

/// One neutral display color with everything about it that no setting
/// changes. The changes of color grading and the Color Blender are worked
/// out at the four corners around its inner color and mixed.
pub(crate) struct Patch {
    pub(super) light: f64,
    pub(super) own: f64,
    pub(super) cb: f64,
    pub(super) cr: f64,
    pub(super) rest_light: f64,
    pub(super) rest_own: f64,
    pub(super) rest_cb: f64,
    pub(super) rest_cr: f64,
    pub(super) corners: [Corner; 4],
}

#[derive(Default)]
pub(super) struct Corner {
    pub weight: f64,
    pub light: f64,
    pub channels: Rgb,
    pub hue: Hue,
}

/// An inner color difference as the neutral rendering shows it, and its
/// place among the knots of the Color Blender.
#[derive(Clone, Copy, Default)]
pub(super) struct Hue {
    pub knot: usize,
    pub weights: [f64; 4],
    pub cos: f64,
    pub sin: f64,
    pub more: f64,
    pub strong: f64,
    pub own: f64,
}

impl Hue {
    pub fn new(u: f64, v: f64) -> Self {
        let n = &FITTED.base;
        let (angle, strong) = (atan2(v, u), (u * u + v * v).sqrt());
        let (i, w) = spline(TURNS, angle);
        let out = angle + mixed(&n.turn, i, &w);
        let (knot, weights) = spline(HUES, angle);
        Self {
            knot,
            weights,
            cos: cos(out),
            sin: sin(out),
            more: strong * exp(mixed(&n.gain, i, &w)),
            strong,
            own: strong * mixed(&n.light, i, &w),
        }
    }
}

/// The hue that the neutral rendering shows as this angle. It turns hues
/// little, so repeating this soon stands still.
fn inner_hue(angle: f64) -> f64 {
    let mut from = angle;
    for _ in 0..40 {
        let (i, w) = spline(TURNS, from);
        let next = angle - mixed(&FITTED.base.turn, i, &w);
        if next == from {
            break;
        }
        from = next;
    }
    from
}

const LEVELS: f64 = 48.; // corners of the look's table for each 1 of brightness

impl Patch {
    /// Find the inner color behind a neutral display color.
    pub(crate) fn new(x: Rgb) -> Self {
        let n = &FITTED;
        let y = luma(x);
        let (cb, cr) = ((x[2] - y) / 1.772, (x[0] - y) / 1.402);
        let angle = inner_hue(atan2(cr, cb));
        let (k, w) = spline(TURNS, angle);
        let strong = find(&n.inner.strong, (cb * cb + cr * cr).sqrt()) / 24.
            * n.inner.strongest
            * exp(-mixed(&n.base.gain, k, &w));
        let light =
            find(&n.inner.light, y) / 32. * n.inner.lightest - strong * mixed(&n.base.light, k, &w);
        let (u, v) = (strong * cos(angle), strong * sin(angle));

        let plain = Hue::new(u, v);
        let (own, cb, cr) = (plain.own, plain.more * plain.cos, plain.more * plain.sin);
        let mut p = Self {
            light,
            own,
            cb,
            cr,
            rest_light: light + own,
            rest_own: own,
            rest_cb: cb,
            rest_cr: cr,
            corners: Default::default(),
        };
        let [a, b, c, d] = n.squares;
        let area = a * d - b * c;
        let at = [light * LEVELS, a * u + b * v, c * u + d * v];
        let mut low = at.map(f64::floor);
        let part: Rgb = from_fn(|i| at[i] - low[i]);
        // From corner to corner along the sides of the cube, first the one
        // that the color is furthest on.
        let mut order = [0, 1, 2];
        order.sort_by(|&i, &j| part[j].total_cmp(&part[i]));
        let mut before = 1.;
        for (i, q) in p.corners.iter_mut().enumerate() {
            let after = if i < 3 { part[order[i]] } else { 0. };
            q.weight = before - after;
            before = after;
            q.light = low[0] / LEVELS;
            let u = (d * low[1] - b * low[2]) / area;
            let v = (a * low[2] - c * low[1]) / area;
            q.hue = Hue::new(u, v);
            let gray = q.light - n.lean[0] * u - n.lean[1] * v;
            q.channels = [
                gray + 1.402 * v,
                gray - (0.299 * 1.402 * v + 0.114 * 1.772 * u) / 0.587,
                gray + 1.772 * u,
            ];
            p.rest_light -= q.weight * (q.light + q.hue.own);
            p.rest_own -= q.weight * q.hue.own;
            p.rest_cb -= q.weight * (q.hue.more * q.hue.cos);
            p.rest_cr -= q.weight * (q.hue.more * q.hue.sin);
            if i < 3 {
                low[order[i]] += 1.
            }
        }
        p
    }
}
